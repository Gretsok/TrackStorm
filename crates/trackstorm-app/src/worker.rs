//! Le fil des projets : garde les bases ouvertes, lit et écrit à la place de l'interface, qui ne
//! l'attend jamais. Un seul fil pour tous les projets ; l'un d'eux injoignable n'empêche pas les
//! autres de vivre.

use crate::{pictures::Key, snapshot::Snapshot};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
    },
    time::{Duration, Instant},
};
use trackstorm_core::{Actor, Command, Event, Millis, Refusal, RequestId, Seq, TaskId};
use trackstorm_store::{EventFilter, ExecuteError, Location, Store, StoreError};

pub use crate::snapshot::Slot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Open {
        slot: Slot,
        location: Location,
    },
    Create {
        slot: Slot,
        location: Location,
        name: String,
        prefix: String,
        author: String,
    },
    /// Met un projet d'un ancien format à jour, après en avoir gardé une copie à côté.
    Upgrade {
        slot: Slot,
        copy: Option<PathBuf>,
    },
    /// Rouvre tout de suite, sans attendre le prochain essai.
    Retry(Slot),
    Close(Slot),
    /// Des commandes à la suite ; un refus arrête la suite.
    Execute {
        slot: Slot,
        ticket: u64,
        by: Actor,
        commands: Vec<Command>,
    },
    LoadImage(Key),
    Backup {
        slot: Slot,
        to: PathBuf,
    },
    /// La fenêtre est devant : on relit plus souvent.
    Attentive(bool),
}

/// Pourquoi un projet ne s'affiche pas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Le fichier, ou la base, n'est pas là.
    Missing,
    NotAProject,
    /// Fait avec une version plus récente de TrackStorm.
    TooNew,
    /// Fait avec une version plus ancienne : à mettre à jour, avec l'accord de la personne.
    TooOld,
    AlreadyExists,
    Other(String),
}

impl From<&StoreError> for Problem {
    fn from(error: &StoreError) -> Self {
        match error {
            StoreError::AlreadyExists => Self::AlreadyExists,
            StoreError::NotAProject => Self::NotAProject,
            StoreError::NewerSchema { .. } => Self::TooNew,
            StoreError::OutdatedSchema { .. } => Self::TooOld,
            other => Self::Other(other.to_string()),
        }
    }
}

#[derive(Clone, Debug)]
pub enum News {
    /// L'état complet, et les événements arrivés depuis le précédent.
    State {
        slot: Slot,
        snapshot: Arc<Snapshot>,
        new_events: Vec<Arc<Event>>,
        /// Heure de la base : la présence des agents se compare à elle.
        now: Millis,
        first: bool,
    },
    Failed {
        slot: Slot,
        problem: Problem,
    },
    Done {
        slot: Slot,
        ticket: u64,
        created: Vec<TaskId>,
    },
    Refused {
        slot: Slot,
        ticket: u64,
        refusal: Refusal,
    },
    /// L'écriture n'a pas abouti : disque plein, réseau coupé…
    NotWritten {
        slot: Slot,
        ticket: u64,
        detail: String,
    },
    Image {
        key: Key,
        /// `None` : absente, retirée ou abîmée.
        picture: Option<Arc<egui::ColorImage>>,
    },
    BackedUp {
        to: PathBuf,
        error: Option<String>,
    },
}

/// Rythme des relectures.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    pub attentive: Duration,
    pub idle: Duration,
    /// Entre deux essais sur un projet injoignable.
    pub retry: Duration,
    /// Décalage de l'horloge, pour des captures toujours datées pareil.
    #[doc(hidden)]
    pub clock_shift: Millis,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            attentive: Duration::from_millis(1_000),
            idle: Duration::from_secs(5),
            retry: Duration::from_secs(15),
            clock_shift: 0,
        }
    }
}

pub struct Worker {
    requests: Option<Sender<Request>>,
    news: Receiver<News>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Worker {
    /// `wake` prévient l'interface qu'une nouvelle est arrivée.
    pub fn start(timing: Timing, wake: impl Fn() + Send + 'static) -> Self {
        let (requests, inbox) = mpsc::channel();
        let (outbox, news) = mpsc::channel();
        let run = move || {
            let wake: Rc<dyn Fn()> = Rc::new(wake);
            let _ending = Ending(wake.clone());
            let mut state = State {
                projects: BTreeMap::new(),
                outbox,
                wake,
                timing,
            };
            state.run(&inbox);
        };
        let thread = std::thread::Builder::new()
            .name("trackstorm-projects".into())
            .spawn(run)
            .ok();
        Self {
            requests: Some(requests),
            news,
            thread,
        }
    }

    pub fn ask(&self, request: Request) {
        // Le fil ne s'arrête qu'avec la fenêtre.
        if let Some(requests) = &self.requests {
            let _ = requests.send(request);
        }
    }

    /// [`TryRecvError::Disconnected`] : le fil s'est arrêté, plus rien ne sera lu ni écrit.
    pub fn try_next(&self) -> Result<News, TryRecvError> {
        self.news.try_recv()
    }

    /// Finit ce qui a été demandé : une réponse envoyée juste avant de fermer doit être écrite.
    pub fn stop(&mut self) {
        self.requests = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Réveille l'interface quand le fil s'arrête, même s'il a planté : elle doit pouvoir le dire. Créé
/// avant l'état, il disparaît après lui : la file des nouvelles est déjà fermée.
struct Ending(Rc<dyn Fn()>);

impl Drop for Ending {
    fn drop(&mut self) {
        (self.0)();
    }
}

struct Opened {
    store: Store,
    snapshot: Arc<Snapshot>,
}

struct Entry {
    location: Location,
    opened: Option<Opened>,
    /// Dernier problème dit : on ne le répète pas.
    problem: Option<Problem>,
    retry_at: Option<Instant>,
    was_open: bool,
}

struct State {
    projects: BTreeMap<Slot, Entry>,
    outbox: Sender<News>,
    wake: Rc<dyn Fn()>,
    timing: Timing,
}

impl State {
    fn run(&mut self, inbox: &Receiver<Request>) {
        let mut attentive = true;
        let mut next_look = Instant::now() + self.timing.attentive;
        loop {
            let wait = next_look.saturating_duration_since(Instant::now());
            match inbox.recv_timeout(wait) {
                Ok(Request::Attentive(now)) => {
                    // De retour devant : on relit tout de suite.
                    if now && !attentive {
                        next_look = Instant::now();
                    }
                    attentive = now;
                }
                Ok(request) => self.handle(request),
                Err(RecvTimeoutError::Timeout) => {
                    let slots: Vec<_> = self.projects.keys().copied().collect();
                    slots.into_iter().for_each(|slot| self.look(slot));
                    next_look = Instant::now()
                        + if attentive {
                            self.timing.attentive
                        } else {
                            self.timing.idle
                        };
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn tell(&self, news: News) {
        if self.outbox.send(news).is_ok() {
            (self.wake)();
        }
    }

    fn handle(&mut self, request: Request) {
        match request {
            Request::Open { slot, location } => {
                self.projects.insert(slot, Entry::new(location));
                self.open(slot);
            }
            Request::Create {
                slot,
                location,
                name,
                prefix,
                author,
            } => {
                self.projects.insert(slot, Entry::new(location.clone()));
                match Store::create(&location, &name, &prefix, "", &author) {
                    // Rouvert comme les autres : un seul chemin à maintenir.
                    Ok(_) => self.open(slot),
                    Err(ExecuteError::Store(error)) => self.fail(slot, (&error).into()),
                    Err(ExecuteError::Refused(refusal)) => self.tell(News::Refused {
                        slot,
                        ticket: 0,
                        refusal,
                    }),
                }
            }
            Request::Upgrade { slot, copy } => {
                let Some(entry) = self.projects.get_mut(&slot) else {
                    return;
                };
                entry.problem = None;
                let upgraded = copy
                    .map_or(Ok(()), |to| Store::backup(&entry.location, &to))
                    .and_then(|()| Store::upgrade_format(&entry.location));
                match upgraded {
                    Ok(()) => self.open(slot),
                    Err(error) => self.fail(slot, (&error).into()),
                }
            }
            Request::Retry(slot) => {
                if let Some(entry) = self.projects.get_mut(&slot) {
                    entry.problem = None;
                }
                self.open(slot);
            }
            Request::Close(slot) => {
                self.projects.remove(&slot);
            }
            Request::Execute {
                slot,
                ticket,
                by,
                commands,
            } => self.execute(slot, ticket, &by, &commands),
            Request::LoadImage(key) => {
                let (slot, number, detail) = key;
                let store = self.store(slot);
                let stored = store.and_then(|s| s.image(number).ok().flatten());
                let picture = stored.and_then(|s| decode(&s.data, detail.max_side()));
                let picture = picture.map(Arc::new);
                self.tell(News::Image { key, picture });
            }
            Request::Backup { slot, to } => {
                let Some(entry) = self.projects.get(&slot) else {
                    return;
                };
                let error = Store::backup(&entry.location, &to).err();
                let error = error.map(|e| e.to_string());
                self.tell(News::BackedUp { to, error });
            }
            Request::Attentive(_) => {}
        }
    }

    fn store(&mut self, slot: Slot) -> Option<&mut Store> {
        let opened = self.projects.get_mut(&slot)?.opened.as_mut()?;
        Some(&mut opened.store)
    }

    fn open(&mut self, slot: Slot) {
        let Some(entry) = self.projects.get_mut(&slot) else {
            return;
        };
        let shift = self.timing.clock_shift;
        let missing = matches!(&entry.location, Location::Sqlite(path) if !path.exists());
        if missing {
            return self.fail(slot, Problem::Missing);
        }
        let read = || {
            let mut store = Store::open(&entry.location)?;
            store.shift_clock(shift);
            let now = store.refresh()?;
            let events = store.events(&since(0))?;
            let snapshot = Arc::new(Snapshot::new(store.project().clone(), events));
            Ok((now, Opened { store, snapshot }))
        };
        match read() {
            Ok((now, opened)) => {
                let snapshot = opened.snapshot.clone();
                entry.opened = Some(opened);
                entry.was_open = true;
                entry.problem = None;
                self.tell(News::State {
                    slot,
                    snapshot,
                    new_events: Vec::new(),
                    now,
                    first: true,
                });
            }
            Err(error) => {
                let error: StoreError = error;
                self.fail(slot, (&error).into());
            }
        }
    }

    fn fail(&mut self, slot: Slot, problem: Problem) {
        let retry = self.timing.retry;
        if let Some(entry) = self.projects.get_mut(&slot) {
            entry.opened = None;
            // Un fichier encore en cours d'écriture, ou mis à jour par un autre programme, finit par
            // s'ouvrir. On n'insiste pas auprès d'une base qui a peut-être refusé le mot de passe,
            // et on n'ouvre pas un fichier trouvé à la place de celui qu'on voulait créer.
            let known = entry.was_open || matches!(entry.location, Location::Sqlite(_));
            let may_recover = known && problem != Problem::AlreadyExists;
            entry.retry_at = may_recover.then(|| Instant::now() + retry);
            if entry.problem.as_ref() == Some(&problem) {
                return;
            }
            entry.problem = Some(problem.clone());
        }
        self.tell(News::Failed { slot, problem });
    }

    /// Voit ce que d'autres ont écrit ; ne dit rien si rien n'a bougé.
    fn look(&mut self, slot: Slot) {
        let Some(entry) = self.projects.get_mut(&slot) else {
            return;
        };
        if entry.opened.is_none() {
            if entry.retry_at.is_some_and(|at| Instant::now() >= at) {
                self.open(slot);
            }
            return;
        }
        if let Err(error) = self.publish(slot) {
            self.fail(slot, (&error).into());
        }
    }

    /// Relit le projet et annonce ce qui a changé.
    fn publish(&mut self, slot: Slot) -> Result<(), StoreError> {
        let Some(opened) = self.projects.get_mut(&slot).and_then(|e| e.opened.as_mut()) else {
            return Ok(());
        };
        let now = opened.store.refresh()?;
        let (old, fresh) = (&opened.snapshot.project, opened.store.project());
        if old.last_seq == fresh.last_seq && old.sessions == fresh.sessions {
            return Ok(());
        }
        // Un texte ou une capture retirés changent des événements déjà lus.
        let mut events = opened.store.events(&since(old.last_seq))?;
        let rewritten = events.iter().any(|e| {
            use trackstorm_core::EventBody::{ImageRemoved, Redacted};
            matches!(e.body, ImageRemoved { .. } | Redacted { .. })
        });
        let project = opened.store.project().clone();
        let known = opened.snapshot.events.len();
        if rewritten {
            events = opened.store.events(&since(0))?;
            opened.snapshot = Arc::new(Snapshot::new(project, events));
        } else {
            let mut snapshot = (*opened.snapshot).clone();
            snapshot.project = project;
            snapshot.extend(events);
            opened.snapshot = Arc::new(snapshot);
        }
        let snapshot = opened.snapshot.clone();
        let new_events = snapshot.events.get(known..).unwrap_or(&[]).to_vec();
        self.tell(News::State {
            slot,
            snapshot,
            new_events,
            now,
            first: false,
        });
        Ok(())
    }

    fn execute(&mut self, slot: Slot, ticket: u64, by: &Actor, commands: &[Command]) {
        let mut created = Vec::new();
        let mut outcome = None;
        let Some(store) = self.store(slot) else {
            return;
        };
        for command in commands {
            match store.execute(by, command, Some(RequestId::new())) {
                Ok(done) => created.extend(done.created_tasks()),
                // Une tâche terminée parmi celles choisies ne retient pas les autres.
                Err(ExecuteError::Refused(refusal)) => {
                    outcome.get_or_insert(News::Refused {
                        slot,
                        ticket,
                        refusal,
                    });
                }
                Err(ExecuteError::Store(error)) => {
                    let detail = error.to_string();
                    outcome = Some(News::NotWritten {
                        slot,
                        ticket,
                        detail,
                    });
                    break;
                }
            }
        }
        // L'état d'abord : quand « fait » arrive, la tâche créée est déjà à l'écran.
        let published = self.publish(slot);
        self.tell(outcome.unwrap_or(News::Done {
            slot,
            ticket,
            created,
        }));
        if let Err(error) = published {
            self.fail(slot, (&error).into());
        }
    }
}

impl Entry {
    fn new(location: Location) -> Self {
        Self {
            location,
            opened: None,
            problem: None,
            retry_at: None,
            was_open: false,
        }
    }
}

fn since(after: Seq) -> EventFilter {
    EventFilter {
        after: Some(after),
        limit: i64::MAX,
        ..EventFilter::default()
    }
}

/// Les octets viennent d'un projet partagé : une image abîmée ne doit rien casser.
fn decode(bytes: &[u8], max_side: u32) -> Option<egui::ColorImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4_096);
    limits.max_image_height = Some(4_096);
    reader.limits(limits);
    let mut picture = reader.decode().ok()?;
    if picture.width().max(picture.height()) > max_side {
        picture = picture.thumbnail(max_side, max_side);
    }
    let picture = picture.to_rgba8();
    let size = [picture.width() as usize, picture.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        picture.as_raw(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use trackstorm_core::NewTask;

    fn quick() -> Timing {
        Timing {
            attentive: Duration::from_millis(10),
            idle: Duration::from_millis(10),
            retry: Duration::from_millis(20),
            clock_shift: 0,
        }
    }

    fn wait<T>(worker: &Worker, mut wanted: impl FnMut(News) -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            if let Some(found) = worker.try_next().ok().and_then(&mut wanted) {
                return found;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "rien n'arrive");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn state(news: News) -> Option<(Arc<Snapshot>, usize)> {
        match news {
            News::State {
                snapshot,
                new_events,
                ..
            } => Some((snapshot, new_events.len())),
            _ => None,
        }
    }

    fn ana() -> Actor {
        Actor::Human("Ana".into())
    }

    fn add(title: &str) -> Command {
        Command::CreateTasks(vec![NewTask {
            title: title.into(),
            ..NewTask::default()
        }])
    }

    fn project(dir: &tempfile::TempDir) -> Location {
        let location = Location::Sqlite(dir.path().join("essai.trackstorm"));
        Store::create(&location, "Essai", "E", "", "Ana").unwrap();
        location
    }

    #[test]
    fn what_others_write_shows_up_by_itself() {
        let dir = tempfile::tempdir().unwrap();
        let location = project(&dir);
        let worker = Worker::start(quick(), || {});
        worker.ask(Request::Open {
            slot: 1,
            location: location.clone(),
        });
        let (first, new) = wait(&worker, state);
        assert_eq!((first.project.tasks.len(), new), (0, 0));
        let mut other = Store::open(&location).unwrap();
        other
            .execute(&ana(), &add("Écrite ailleurs"), None)
            .unwrap();
        let (then, new) = wait(&worker, state);
        assert_eq!((then.project.tasks.len(), new), (1, 1));
        std::thread::sleep(Duration::from_millis(60));
        assert!(worker.try_next().is_err(), "au repos, rien à dire");
    }

    #[test]
    fn a_command_comes_back_with_its_result() {
        let dir = tempfile::tempdir().unwrap();
        let worker = Worker::start(quick(), || {});
        let location = project(&dir);
        worker.ask(Request::Open { slot: 1, location });
        wait(&worker, state);
        let ask = |ticket, title: &str| {
            worker.ask(Request::Execute {
                slot: 1,
                ticket,
                by: ana(),
                commands: vec![add(title)],
            });
        };
        ask(7, "Une tâche");
        let (snapshot, _) = wait(&worker, state);
        let created = wait(&worker, |n| match n {
            News::Done {
                ticket: 7, created, ..
            } => Some(created),
            _ => None,
        });
        assert!(snapshot.project.task(created[0]).is_some());
        ask(8, " ");
        wait(&worker, |n| {
            matches!(n, News::Refused { ticket: 8, .. }).then_some(())
        });
    }

    #[test]
    fn closing_the_window_still_writes_what_was_asked() {
        let dir = tempfile::tempdir().unwrap();
        let location = project(&dir);
        let worker = Worker::start(quick(), || {});
        worker.ask(Request::Open {
            slot: 1,
            location: location.clone(),
        });
        worker.ask(Request::Execute {
            slot: 1,
            ticket: 1,
            by: ana(),
            commands: vec![add("Juste avant de fermer")],
        });
        drop(worker);
        assert_eq!(Store::open(&location).unwrap().project().tasks.len(), 1);
    }

    /// Une image abîmée, une base inattendue : si le fil plante, la fenêtre doit l'apprendre tout de
    /// suite, sans attendre un geste.
    #[test]
    fn a_thread_that_crashes_wakes_the_window_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let location = project(&dir);
        let (told, wakes) = mpsc::channel();
        let first = std::cell::Cell::new(true);
        let worker = Worker::start(quick(), move || {
            let _ = told.send(());
            assert!(!first.replace(false), "le fil plante exprès");
        });
        worker.ask(Request::Open { slot: 1, location });
        let long = Duration::from_secs(20);
        wakes.recv_timeout(long).unwrap();
        wakes.recv_timeout(long).expect("le réveil de la fin");
        assert!(worker.try_next().is_ok(), "ce qui était déjà dit reste");
        assert_eq!(worker.try_next().unwrap_err(), TryRecvError::Disconnected);
    }

    #[test]
    fn a_missing_project_is_said_once_then_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("essai.trackstorm");
        let location = Location::Sqlite(path);
        let worker = Worker::start(quick(), || {});
        worker.ask(Request::Open {
            slot: 1,
            location: location.clone(),
        });
        let problem = wait(&worker, |n| match n {
            News::Failed { problem, .. } => Some(problem),
            _ => None,
        });
        assert_eq!(problem, Problem::Missing);
        std::thread::sleep(Duration::from_millis(80));
        assert!(worker.try_next().is_err());
        project(&dir);
        wait(&worker, state);
    }

    /// Un autre programme est en train de créer le projet : on tombe sur un fichier encore vide.
    #[test]
    fn a_half_written_project_opens_once_it_is_ready() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("essai.trackstorm");
        std::fs::write(&path, b"").unwrap();
        let worker = Worker::start(quick(), || {});
        let location = Location::Sqlite(path.clone());
        worker.ask(Request::Open { slot: 1, location });
        wait(&worker, |n| matches!(n, News::Failed { .. }).then_some(()));
        std::fs::remove_file(&path).unwrap();
        project(&dir);
        wait(&worker, state);
    }

    #[test]
    fn a_foreign_file_is_refused_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.trackstorm");
        std::fs::write(&path, b"pas un projet").unwrap();
        let worker = Worker::start(quick(), || {});
        let location = Location::Sqlite(path.clone());
        worker.ask(Request::Open { slot: 1, location });
        wait(&worker, |n| matches!(n, News::Failed { .. }).then_some(()));
        assert_eq!(std::fs::read(&path).unwrap(), b"pas un projet");
    }
}
