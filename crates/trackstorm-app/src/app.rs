//! La fenêtre : reçoit les nouvelles du fil des projets, dessine, puis traite ce que les écrans ont
//! demandé. Seul endroit où l'état change.

use crate::{
    board, card, dialogs,
    effects::{Arrivals, Effects, Seen},
    feed,
    files::{self, Files},
    git::REPOSITORY_DRAFT,
    github::{self, Git, GitHub, Watched},
    header, home, inbox,
    journal::{Crash, variant_name},
    menus, motion,
    notices::Notices,
    pictures::Pictures,
    plan,
    rows::{BandKind, Tab, View},
    settings::{SavedLocation, SavedProject, Settings, SoundChoice},
    sheet, sidebar,
    state::{Action, Cx, Dialog, Place, ProjectState, Screen, SheetCache, Summary},
    theme::{self, Palette},
    versions::{Outcome, VersionSource, Versions},
    when::Zone,
    widgets,
    worker::{News, Problem, Request, Slot, Timing, Worker},
    zoom,
};
use egui::{Context, Id, Key, Modifiers, Rect, Ui, ViewportCommand, pos2, vec2};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, mpsc::TryRecvError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use trackstorm_core::{Actor, Command, EventBody, Millis, NewTask, Project, TaskId};
use trackstorm_sound::{Cue, Sound, SoundOutput, Speaker};
use trackstorm_store::Location;
use trackstorm_text::Phrases;

/// Entre deux relectures de l'heure : « il y a 2 min », un agent devenu silencieux.
const TICK: Duration = Duration::from_secs(20);
/// Un résumé se recalcule au moins à ce rythme, même sans nouvelle.
const SUMMARY_EVERY: Millis = 10_000;
const GAP: f32 = 8.0;

/// Ce que la fenêtre demande à la machine. Les tests en donnent une version à eux.
pub struct Services {
    pub settings_path: Option<PathBuf>,
    pub clock: Box<dyn Fn() -> Millis>,
    pub zone: Zone,
    pub sound: Box<dyn SoundOutput>,
    pub files: Box<dyn Files>,
    pub timing: Timing,
    /// Nom de la personne d'après le système.
    pub user: String,
    pub server: Option<String>,
    /// Numéro affiché dans les réglages. Fixe dans les tests : sinon chaque version changerait les
    /// captures de référence.
    pub version: &'static str,
    /// Les versions installées par le lanceur ; `None` si l'application a démarré sans lui.
    pub versions: Option<Arc<dyn VersionSource>>,
    /// Dossier des journaux de l'application ; `None` s'ils ne peuvent pas s'écrire.
    pub journals: Option<PathBuf>,
    /// Le lancement précédent a planté.
    pub crash: Option<Crash>,
    pub git: Git,
}

impl Default for Services {
    fn default() -> Self {
        let names = ["TRACKSTORM_USER", "USERNAME", "USER"];
        let mut values = names.iter().filter_map(|name| std::env::var(name).ok());
        Self {
            settings_path: crate::settings::default_path(),
            clock: Box::new(|| {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default();
                Millis::try_from(now.as_millis()).unwrap_or(Millis::MAX)
            }),
            zone: Zone::Local,
            sound: Box::new(Speaker::new(0)),
            files: Box::new(files::NativeFiles),
            timing: Timing::default(),
            user: values
                .find(|v| !v.trim().is_empty())
                .unwrap_or_else(|| "?".into()),
            server: None,
            version: env!("CARGO_PKG_VERSION"),
            versions: None,
            journals: None,
            crash: None,
            git: Git::default(),
        }
    }
}

/// Des commandes parties, dont on attend la réponse.
struct Pending {
    sound: Option<Sound>,
    draft: Option<String>,
}

pub struct TrackStorm {
    services: Services,
    settings: Settings,
    /// Ce que contient le fichier des réglages.
    saved: Settings,
    worker: Worker,
    github: GitHub,
    projects: Vec<ProjectState>,
    place: Place,
    screen: Screen,
    effects: Effects,
    pictures: Pictures,
    notices: Notices,
    versions: Versions,
    pending: HashMap<u64, Pending>,
    next_slot: Slot,
    next_ticket: u64,
    summarised_at: Millis,
    attentive: bool,
    /// Fiche en train de se refermer : on la voit encore partir.
    leaving: Option<(Slot, TaskId)>,
    /// Le fil des projets a planté : plus rien ne s'enregistre.
    stopped: bool,
    /// Dernier geste mis au journal.
    noted: &'static str,
}

impl TrackStorm {
    pub fn new(ctx: &Context, mut services: Services, open: Option<&Path>) -> Self {
        let settings = services
            .settings_path
            .as_deref()
            .map(Settings::load)
            .unwrap_or_default();
        theme::install(ctx);
        let wake = ctx.clone();
        let worker = Worker::start(services.timing, move || wake.request_repaint());
        let wake = ctx.clone();
        let git = std::mem::take(&mut services.git);
        let github = GitHub::start(git, move || wake.request_repaint());
        let wake = ctx.clone();
        let source = services.versions.take();
        let versions = Versions::new(source, services.version, move || wake.request_repaint());
        let crash = services.crash.take();
        let screen = Screen {
            dialog: crash.as_ref().map(|_| Dialog::Crash),
            crash,
            ..Screen::default()
        };
        let mut app = Self {
            saved: settings.clone(),
            settings,
            worker,
            github,
            projects: Vec::new(),
            place: Place::Home,
            screen,
            effects: Effects::default(),
            pictures: Pictures::default(),
            notices: Notices::default(),
            versions,
            pending: HashMap::new(),
            next_slot: 1,
            next_ticket: 1,
            summarised_at: 0,
            attentive: true,
            leaving: None,
            stopped: false,
            noted: "",
            services,
        };
        app.apply_settings(ctx);
        for saved in app.settings.projects.clone() {
            app.add(saved);
        }
        let current = app
            .projects
            .get(app.settings.current)
            .or(app.projects.first());
        if let Some(project) = current {
            app.place = Place::Project(project.slot);
        }
        if let Some(path) = open {
            app.open_file(path.to_owned());
        }
        app
    }

    /// Une demande n'a pas encore sa réponse.
    pub fn is_waiting(&self) -> bool {
        let github = || self.projects.iter().any(|p| p.github.is_waiting());
        !self.pending.is_empty()
            || self.pictures.is_waiting()
            || self.versions.is_working()
            || github()
    }

    fn me(&self) -> String {
        self.settings
            .user
            .clone()
            .unwrap_or_else(|| self.services.user.clone())
    }

    fn apply_settings(&self, ctx: &Context) {
        ctx.set_theme(self.settings.theme.preference());
        motion::set_animations_enabled(ctx, !self.settings.reduced_motion);
        self.services.sound.set_volume(self.settings.volume);
    }

    // --- Projets ---

    /// Ajoute un projet au menu, et l'ouvre si rien ne manque.
    fn add(&mut self, saved: SavedProject) -> Slot {
        let slot = self.next_slot;
        self.next_slot += 1;
        let needs_password = matches!(saved.location, SavedLocation::Shared { .. });
        if !needs_password {
            let location = saved.location.with_password("");
            self.worker.ask(Request::Open { slot, location });
        }
        self.projects.push(ProjectState {
            slot,
            name: saved.name,
            location: saved.location,
            view: saved.view,
            snapshot: None,
            problem: None,
            needs_password,
            clock_shift: 0,
            seen: Seen::default(),
            summary: Summary::default(),
            sheet: SheetCache::default(),
            github: Watched::default(),
        });
        slot
    }

    /// Un projet déjà au menu n'y entre pas deux fois.
    fn add_or_show(&mut self, name: String, location: SavedLocation) -> (Slot, bool) {
        let known = self.projects.iter().find(|p| p.location == location);
        if let Some(project) = known {
            return (project.slot, false);
        }
        let saved = SavedProject {
            name,
            location,
            view: View::default(),
        };
        (self.add(saved), true)
    }

    fn open_file(&mut self, path: PathBuf) {
        let path = std::path::absolute(&path).unwrap_or(path);
        let name = files::stem(&path);
        let location = SavedLocation::File { path };
        self.warn_if_synchronised(&location);
        let (slot, _) = self.add_or_show(name, location);
        self.go(Place::Project(slot));
    }

    /// OneDrive et les autres recopient le fichier pendant qu'on l'écrit, et peuvent l'abîmer.
    fn warn_if_synchronised(&mut self, location: &SavedLocation) {
        let location = location.with_password("");
        if let Some(service) = location.synchronised_folder() {
            let lang = self.settings.lang();
            let text = lang.tr_with("app.synchronised", &[("service", service)]);
            self.notices.warn(text);
        }
    }

    /// Une copie d'un projet déjà ouvert ne s'ouvre pas à côté : les deux s'écarteraient sans que
    /// personne le voie. On montre l'autre, et on dit où il est.
    fn is_a_copy(&mut self, slot: Slot, project: &Project) -> bool {
        let same = |p: &&ProjectState| {
            let opened = p.snapshot.as_ref();
            p.slot != slot && opened.is_some_and(|s| s.project.id == project.id)
        };
        let Some(original) = self.projects.iter().find(same) else {
            return false;
        };
        let place = original.location.address();
        let args = [("project", original.name()), ("place", &*place)];
        let text = self.settings.lang().tr_with("app.same_project", &args);
        let original = original.slot;
        self.notices.warn(text);
        if self.place == Place::Project(slot) {
            self.go(Place::Project(original));
        }
        self.forget(slot);
        true
    }

    fn project(&self, slot: Slot) -> Option<&ProjectState> {
        self.projects.iter().find(|p| p.slot == slot)
    }

    fn project_mut(&mut self, slot: Slot) -> Option<&mut ProjectState> {
        self.projects.iter_mut().find(|p| p.slot == slot)
    }

    // --- Nouvelles ---

    fn receive(&mut self, ctx: &Context) {
        let lang = self.settings.lang();
        let time = motion::now(ctx);
        loop {
            let news = match self.worker.try_next() {
                Ok(news) => news,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => return self.projects_stopped(),
            };
            match news {
                News::State {
                    slot,
                    snapshot,
                    new_events,
                    now,
                    first,
                } => {
                    if self.is_a_copy(slot, &snapshot.project) {
                        continue;
                    }
                    let here = (self.services.clock)();
                    let me = self.me();
                    let Some(project) = self.projects.iter_mut().find(|p| p.slot == slot) else {
                        continue;
                    };
                    let removed = new_events.iter().any(|e| {
                        matches!(
                            e.body,
                            EventBody::ImageRemoved { .. } | EventBody::Redacted { .. }
                        )
                    });
                    if removed {
                        self.pictures.forget(slot);
                    }
                    project.clock_shift = now - here;
                    project.problem = None;
                    project.needs_password = false;
                    project.name.clone_from(&snapshot.project.name);
                    project.summary = Summary::new(&snapshot, &me, now);
                    let seen = Seen::of(&snapshot, now);
                    let old = std::mem::replace(&mut project.seen, seen);
                    project.snapshot = Some(snapshot);
                    if !first {
                        let arrivals = self.effects.arrivals(time, slot, &me, &old, &project.seen);
                        self.announce(ctx, arrivals);
                    }
                }
                News::Failed { slot, problem } => {
                    log::warn!("projet injoignable : {}", variant_name(&problem));
                    if let Some(project) = self.project_mut(slot) {
                        let shared = matches!(project.location, SavedLocation::Shared { .. });
                        // Le mot de passe était peut-être faux : on le redemande.
                        project.needs_password = shared
                            && project.snapshot.is_none()
                            && matches!(problem, Problem::Other(_));
                        project.problem = Some(problem);
                        project.snapshot = None;
                        project.sheet = SheetCache::default();
                        self.pictures.forget(slot);
                    }
                }
                News::Done {
                    slot,
                    ticket,
                    created,
                } => {
                    if let Some(id) = created.last()
                        && self.place == Place::Project(slot)
                    {
                        self.screen.reveal = Some(*id);
                    }
                    if let Some(pending) = self.pending.remove(&ticket) {
                        self.done(pending);
                    }
                }
                News::Refused {
                    slot,
                    ticket,
                    refusal,
                } => {
                    self.pending.remove(&ticket);
                    let snapshot = self.project(slot).and_then(|p| p.snapshot.as_ref());
                    let text = match snapshot {
                        Some(snapshot) => {
                            let project = &snapshot.project;
                            Phrases { lang, project }.refusal(&refusal)
                        }
                        // Le projet n'a pas pu naître : aucun état à citer.
                        None => {
                            self.forget(slot);
                            lang.tr("app.not_created").to_owned()
                        }
                    };
                    self.refuse(text, time);
                }
                News::NotWritten { ticket, detail, .. } => {
                    log::warn!("une écriture n'a pas abouti");
                    self.pending.remove(&ticket);
                    let text = lang.tr_with("app.not_written", &[("detail", &detail)]);
                    self.refuse(text, time);
                }
                News::Image { key, picture } => self.pictures.arrived(ctx, key, picture),
                News::BackedUp { to, error } => {
                    let name = to.display().to_string();
                    match error {
                        None => {
                            let text = lang.tr_with("app.backed_up", &[("path", &name)]);
                            self.notices.add(text, false, time);
                            self.play(Sound::new(Cue::Create));
                        }
                        Some(detail) => {
                            let text = lang.tr_with("app.not_backed_up", &[("detail", &detail)]);
                            self.refuse(text, time);
                        }
                    }
                }
            }
        }
    }

    /// Où en sont les branches du projet affiché. Fenêtre derrière, on ne demande rien.
    fn follow_branches(&mut self) {
        while let Some(news) = self.github.try_next() {
            match news {
                github::News::Branches {
                    slot,
                    repository,
                    found,
                } => {
                    if let Err(access) = &found {
                        log::info!("GitHub : {}", variant_name(access));
                    }
                    if let Some(project) = self.project_mut(slot) {
                        project.github.receive(&repository, found);
                    }
                }
                github::News::Repository { slot, found } => {
                    // La fenêtre a pu se fermer, ou s'ouvrir pour un autre projet.
                    let here = self.screen.dialog == Some(Dialog::Repository(slot));
                    let draft = self.screen.draft(REPOSITORY_DRAFT);
                    if let Some(found) = found.filter(|_| here && draft.is_empty()) {
                        *draft = found;
                        self.screen.repository_found = true;
                    }
                }
            }
        }
        let slot = match self.place {
            Place::Project(slot) => Some(slot),
            _ => self.screen.open.map(|(slot, _)| slot),
        };
        let shown = |p: &&mut ProjectState| Some(p.slot) == slot;
        if self.attentive
            && let Some(project) = self.projects.iter_mut().find(shown)
            && let Some(snapshot) = &project.snapshot
        {
            let every = self.github.every();
            let request = project.github.next_request(project.slot, snapshot, every);
            if let Some(request) = request {
                self.github.ask(request);
            }
        }
    }

    /// Sans le fil des projets, un geste ne laisserait aucune trace : le dire, et ne plus en prendre.
    fn projects_stopped(&mut self) {
        if self.stopped {
            return;
        }
        self.stopped = true;
        log::error!("le fil des projets s'est arrêté");
        self.pending.clear();
        self.say_stopped();
    }

    fn say_stopped(&mut self) {
        self.play(Sound::new(Cue::Refuse));
        let text = self.settings.lang().tr("crash.stopped").to_owned();
        self.notices.warn(text);
    }

    /// Pour les tests : comme si le fil des projets avait planté.
    #[doc(hidden)]
    pub fn stop_projects(&mut self) {
        self.worker.stop();
    }

    fn done(&mut self, pending: Pending) {
        if let Some(sound) = pending.sound {
            self.play(sound);
        }
        let Some(draft) = pending.draft else {
            return;
        };
        self.screen.drafts.remove(&draft);
        if draft.starts_with("ask:") {
            self.screen.prompt = None;
        } else if draft.starts_with("description:") {
            self.screen.editing_description = None;
        } else if draft.starts_with("plan:") {
            self.screen.editing_plan = None;
            self.screen.old_plan = None;
        }
    }

    fn refuse(&mut self, text: String, time: f64) {
        self.play(Sound::new(Cue::Refuse));
        self.notices.add(text, true, time);
    }

    /// Un son de mes propres gestes.
    fn play(&self, sound: Sound) {
        if self.settings.sound == SoundChoice::All {
            self.services.sound.play(sound);
        }
    }

    /// Ce qui arrive des autres : un son, et la barre des tâches si on regarde ailleurs.
    fn announce(&self, ctx: &Context, arrivals: Arrivals) {
        let for_me = arrivals.call || arrivals.stopped;
        let heard = match self.settings.sound {
            SoundChoice::All => true,
            SoundChoice::ForMe => for_me,
            SoundChoice::Off => false,
        };
        if let (true, Some(sound)) = (heard, arrivals.sound()) {
            self.services.sound.play(sound);
        }
        if for_me && !self.attentive {
            let attention = egui::UserAttentionType::Informational;
            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(attention));
        }
    }

    /// Un agent devient silencieux sans rien écrire : seul le temps qui passe le dit.
    fn refresh_summaries(&mut self, ctx: &Context) {
        let here = (self.services.clock)();
        if here - self.summarised_at < SUMMARY_EVERY {
            return;
        }
        self.summarised_at = here;
        let me = self.me();
        let mut all = Arrivals::default();
        for project in &mut self.projects {
            let Some(snapshot) = &project.snapshot else {
                continue;
            };
            let now = here + project.clock_shift;
            project.summary = Summary::new(snapshot, &me, now);
            let seen = Seen::of(snapshot, now);
            let time = motion::now(ctx);
            let arrivals = self
                .effects
                .arrivals(time, project.slot, &me, &project.seen, &seen);
            all.call |= arrivals.call;
            all.stopped |= arrivals.stopped;
            project.seen = seen;
        }
        self.announce(ctx, all);
    }

    // --- Gestes ---

    /// Tirer une colonne ou le volume demande la même chose à chaque image : la noter une fois.
    fn note(&mut self, action: &Action) {
        let name = action.name();
        let repeats = matches!(
            action,
            Action::View(..) | Action::Settings(_) | Action::Listen(_)
        );
        if !repeats || name != self.noted {
            log::info!("action {name}");
        }
        self.noted = name;
    }

    fn handle(&mut self, ctx: &Context, frame: &eframe::Frame, action: Action) {
        self.note(&action);
        let lang = self.settings.lang();
        let time = motion::now(ctx);
        match action {
            Action::Go(place) => {
                if self.place != place {
                    self.play(Sound::new(Cue::Press));
                }
                self.go(place);
            }
            Action::Open(slot, task) => self.open_task(slot, task),
            Action::CloseCard => {
                if self.screen.open.is_some() {
                    self.play(Sound::new(Cue::Close));
                }
                self.close_card();
            }
            Action::Do {
                slot,
                commands,
                sound,
                draft,
            } => self.execute(slot, commands, sound, draft),
            Action::View(slot, change) => {
                if let Some(project) = self.project_mut(slot) {
                    change(&mut project.view);
                }
            }
            Action::Settings(change) => {
                change(&mut self.settings);
                self.apply_settings(ctx);
                self.summarised_at = 0;
            }
            Action::Listen(sound) => self.services.sound.play(sound),
            Action::Copy(text) => {
                ctx.copy_text(text.clone());
                self.screen.copied = Some((text, time));
                self.notices
                    .add(lang.tr("app.copied").to_owned(), false, time);
                ctx.request_repaint_after(Duration::from_secs(2));
            }
            Action::NewTask { slot, band, title } => {
                let group = match band {
                    BandKind::Group(name) => name,
                    _ => String::new(),
                };
                let task = NewTask {
                    title,
                    group,
                    ..NewTask::default()
                };
                let commands = vec![Command::CreateTasks(vec![task])];
                self.execute(slot, commands, Some(Sound::new(Cue::Create)), None);
            }
            Action::CreateProject(name) => self.create(frame, name),
            Action::PickProject => {
                let path = self.services.files.pick(lang.tr("app.open_project"), frame);
                if let Some(path) = path {
                    self.play(Sound::new(Cue::Open));
                    self.open_file(path);
                }
            }
            Action::OpenLocation(path) => self.open_file(path),
            Action::Connect { address, password } => {
                let password = (!password.is_empty()).then_some(password);
                match Location::from_argument(&address, password.as_deref()) {
                    Ok(location @ Location::Postgres(_)) => {
                        self.screen.drafts.remove("shared-address");
                        self.screen.drafts.remove("shared-password");
                        self.join(location);
                    }
                    _ => self.refuse(lang.tr("app.bad_address").to_owned(), time),
                }
            }
            Action::GivePassword(slot, password) => {
                self.screen.drafts.remove(&format!("password:{slot}"));
                if let Some(project) = self.project_mut(slot) {
                    let location = project.location.with_password(&password);
                    project.needs_password = false;
                    project.problem = None;
                    self.worker.ask(Request::Open { slot, location });
                }
            }
            Action::Retry(slot) => {
                if let Some(project) = self.project_mut(slot) {
                    project.problem = None;
                    self.worker.ask(Request::Retry(slot));
                }
            }
            Action::Upgrade(slot) => {
                let Some(project) = self.project_mut(slot) else {
                    return;
                };
                project.problem = None;
                let copy = match &project.location {
                    SavedLocation::File { path } => {
                        files::upgrade_copy(path, lang.tr("app.upgrade_copy"))
                    }
                    // Une base partagée a ses propres sauvegardes.
                    SavedLocation::Shared { .. } => None,
                };
                self.worker.ask(Request::Upgrade { slot, copy });
            }
            Action::Backup(slot) => {
                let Some(project) = self.project(slot) else {
                    return;
                };
                let day = when_day(self.services.zone, (self.services.clock)());
                let name = format!("{} {day}", project.name());
                let title = lang.tr("app.backup");
                if let Some(to) = self.services.files.save(title, &name, frame) {
                    self.worker.ask(Request::Backup { slot, to });
                }
            }
            Action::RemoveProject(slot) => {
                self.play(Sound::new(Cue::Close));
                self.forget(slot);
                let text = lang.tr("app.removed_from_list").to_owned();
                self.notices.add(text, false, time);
            }
            Action::FindRepository(slot, folder) => {
                let request = github::Request::Repository { slot, folder };
                self.github.ask(request);
            }
            Action::CheckGitHub(slot) => {
                if let Some(project) = self.project_mut(slot) {
                    project.github.ask_again();
                }
            }
            Action::DismissNotice(id) => self.notices.dismiss(id),
            Action::ShowJournals => {
                let folder = self.services.journals.clone();
                self.show_outside(folder);
            }
            Action::ShowCrashJournal => {
                let journal = self.screen.crash.as_ref().map(|c| c.journal.clone());
                self.show_outside(journal);
            }
            Action::ShowVersions => {
                self.play(Sound::new(Cue::Open));
                self.screen.dialog = Some(Dialog::Versions);
                self.versions.fetch();
            }
            Action::FetchVersions => self.versions.fetch(),
            Action::InstallVersion(version) => self.versions.install(&version),
            Action::RemoveVersion(version) => self.versions.remove(&version),
            Action::OpenByDefault(version) => {
                let problem = self.versions.set_default(version);
                self.tell_versions(problem, time);
            }
            Action::CheckVersionsDaily(on) => {
                let problem = self.versions.check_daily(on);
                self.tell_versions(problem, time);
            }
            Action::DismissOffer => self.versions.dismiss_offer(),
        }
    }

    /// Ce qu'une installation, un retrait ou une recherche a donné.
    fn tell_versions(&mut self, outcomes: impl IntoIterator<Item = Outcome>, time: f64) {
        for outcome in outcomes {
            let text = outcome.text(self.settings.lang());
            if outcome.is_error() {
                self.play(Sound::new(Cue::Refuse));
                self.notices.warn(text);
            } else if matches!(outcome, Outcome::Installed { .. }) {
                // Le téléchargement a pu être long : on regardait peut-être ailleurs.
                self.play(Sound::new(Cue::Create));
                self.notices.keep(text);
            } else {
                self.play(Sound::new(Cue::Close));
                self.notices.add(text, false, time);
            }
        }
    }

    /// Un fichier ou un dossier, hors de TrackStorm.
    fn show_outside(&mut self, path: Option<PathBuf>) {
        if let Some(path) = path
            && let Err(error) = self.services.files.open(&path)
        {
            log::warn!("ouverture refusée par le système : {error}");
        }
    }

    fn go(&mut self, place: Place) {
        if self.place == place {
            return;
        }
        self.end_visit();
        self.place = place;
        self.screen.picked.clear();
        self.screen.last_picked = None;
        self.screen.renaming = None;
        self.screen.feed_limit = 0;
        self.screen.old_plan = None;
        let stays = match (place, self.screen.open) {
            (Place::Project(slot), Some((of, _))) => slot == of,
            _ => false,
        };
        if !stays {
            self.close_card();
        }
    }

    /// Ce qui est à l'écran est vu : la prochaine fois, l'activité reprendra de là.
    fn end_visit(&mut self) {
        if let Place::Project(slot) = self.place
            && let Some(project) = self.project_mut(slot)
            && let Some(last) = project.snapshot.as_ref().and_then(|s| s.events.last())
        {
            project.view.visited = last.seq;
        }
    }

    /// Pour les captures : comme si la dernière visite s'était arrêtée à cet événement.
    #[doc(hidden)]
    pub fn mark_visited(&mut self, seq: trackstorm_core::Seq) {
        for project in &mut self.projects {
            project.view.visited = seq;
        }
    }

    fn close_card(&mut self) {
        self.leaving = self.screen.open.take();
        self.screen.prompt = None;
        self.screen.relay = None;
        self.screen.renaming = None;
    }

    fn open_task(&mut self, slot: Slot, task: TaskId) {
        // Depuis « Ce qui t'attend », la fiche s'ouvre à côté de la liste.
        if self.place != Place::Inbox && self.place != Place::Project(slot) {
            self.go(Place::Project(slot));
        }
        if self.screen.open == Some((slot, task)) {
            return;
        }
        self.play(Sound::new(Cue::Open));
        let other = |id: Option<TaskId>| id.is_some_and(|id| id != task);
        let screen = &mut self.screen;
        screen.open = Some((slot, task));
        screen.unfolded = None;
        screen.only_shots = false;
        screen.feed_limit = 0;
        screen.reveal = Some(task);
        // Le menu a pu préparer un geste pour cette tâche-ci : lui seul reste.
        if other(screen.prompt.map(|p| p.0)) {
            screen.prompt = None;
        }
        if other(screen.relay) {
            screen.relay = None;
        }
        if other(screen.renaming) {
            screen.renaming = None;
        }
        screen.editing_description = None;
    }

    fn execute(
        &mut self,
        slot: Slot,
        commands: Vec<Command>,
        sound: Option<Sound>,
        draft: Option<String>,
    ) {
        for command in &commands {
            log::info!("commande {}", variant_name(command));
        }
        if self.stopped {
            return self.say_stopped();
        }
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        self.pending.insert(ticket, Pending { sound, draft });
        self.worker.ask(Request::Execute {
            slot,
            ticket,
            by: Actor::Human(self.me()),
            commands,
        });
    }

    fn create(&mut self, frame: &eframe::Frame, name: String) {
        let title = self.settings.lang().tr("app.create_where");
        let Some(path) = self.services.files.save(title, &name, frame) else {
            return;
        };
        self.screen.drafts.remove("new-project");
        let slot = self.next_slot;
        self.next_slot += 1;
        let location = SavedLocation::File { path };
        self.warn_if_synchronised(&location);
        self.worker.ask(Request::Create {
            slot,
            location: location.with_password(""),
            prefix: files::prefix_of(&name),
            name: name.clone(),
            author: self.me(),
        });
        self.projects.push(ProjectState {
            slot,
            name,
            location,
            view: View::default(),
            snapshot: None,
            problem: None,
            needs_password: false,
            clock_shift: 0,
            seen: Seen::default(),
            summary: Summary::default(),
            sheet: SheetCache::default(),
            github: Watched::default(),
        });
        self.play(Sound::new(Cue::Create));
        self.go(Place::Project(slot));
    }

    fn join(&mut self, location: Location) {
        let name = match &location {
            Location::Postgres(config) => config.database.clone(),
            Location::Sqlite(path) => files::stem(path),
        };
        let (slot, _) = self.add_or_show(name, (&location).into());
        if let Some(project) = self.project_mut(slot) {
            project.needs_password = false;
            project.problem = None;
        }
        self.worker.ask(Request::Open { slot, location });
        self.go(Place::Project(slot));
    }

    fn forget(&mut self, slot: Slot) {
        self.worker.ask(Request::Close(slot));
        self.projects.retain(|p| p.slot != slot);
        self.pictures.forget(slot);
        if self.screen.open.is_some_and(|(s, _)| s == slot) {
            self.close_card();
        }
        if self.place == Place::Project(slot) {
            let next = self.projects.first().map(|p| Place::Project(p.slot));
            self.go(next.unwrap_or(Place::Home));
        }
    }

    // --- Réglages ---

    /// Écrit les réglages quand ils ont changé, et pas pendant qu'on tire une colonne.
    fn save(&mut self, ctx: &Context) {
        let (dragging, size) = ctx.input(|i| {
            let viewport = i.viewport();
            let restored = viewport.maximized != Some(true) && viewport.minimized != Some(true);
            let size = viewport.inner_rect.filter(|_| restored).map(|r| r.size());
            (i.pointer.any_down(), size)
        });
        if dragging {
            return;
        }
        if let Some(size) = size.filter(|s| s.x > 0.0 && s.y > 0.0) {
            self.settings.window = Some([size.x, size.y]);
        }
        self.write_settings();
    }

    fn write_settings(&mut self) {
        let saved = |p: &ProjectState| SavedProject {
            name: p.name().to_owned(),
            location: p.location.clone(),
            view: p.view.clone(),
        };
        self.settings.projects = self.projects.iter().map(saved).collect();
        if let Place::Project(slot) = self.place {
            let current = self.projects.iter().position(|p| p.slot == slot);
            self.settings.current = current.unwrap_or(0);
        }
        if self.settings == self.saved {
            return;
        }
        self.saved = self.settings.clone();
        // Des réglages perdus ne valent pas un message : ils se refont en deux clics.
        if let Some(path) = &self.services.settings_path {
            let _ = self.settings.save(path);
        }
    }

    fn shortcuts(&mut self, ctx: &Context, actions: &mut Vec<Action>) {
        let typing = ctx.egui_wants_keyboard_input();
        let busy = self.screen.menu.is_some()
            || self.screen.zoom.is_some()
            || self.screen.dialog.is_some();
        let Place::Project(slot) = self.place else {
            return;
        };
        if busy {
            return;
        }
        for (key, tab) in [
            (Key::Num1, Tab::Sheet),
            (Key::Num2, Tab::Board),
            (Key::Num3, Tab::Feed),
            (Key::Num4, Tab::Plan),
        ] {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, key)) {
                actions.push(Action::View(slot, Box::new(move |view| view.tab = tab)));
            }
        }
        if !typing && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.screen.picked.is_empty() {
                actions.push(Action::CloseCard);
            } else {
                self.screen.picked.clear();
            }
        }
    }

    // --- Dessin ---

    fn draw(&mut self, ui: &mut Ui, actions: &mut Vec<Action>) {
        let ctx = ui.ctx().clone();
        let p = Palette::of(&ctx);
        let window = ui.max_rect();
        ui.painter().rect_filled(window, 0.0, p.ground);
        let time = motion::now(&ctx);
        let now = (self.services.clock)();
        let me = self.me();
        let muted = self.settings.sound == SoundChoice::Off;
        let mut cx = Cx {
            lang: self.settings.lang(),
            p,
            me: &me,
            zone: self.services.zone,
            now,
            settings: &self.settings,
            server: self.services.server.clone(),
            version: self.services.version,
            versions: &self.versions,
            screen: &mut self.screen,
            effects: &self.effects,
            pictures: &mut self.pictures,
            actions: Vec::new(),
            sounds: Vec::new(),
        };
        if let Place::Project(slot) = self.place
            && let Some(project) = self.projects.iter_mut().find(|p| p.slot == slot)
        {
            let moment = cx.moment(project);
            sheet::refresh(project, &moment, time);
        }
        if let Some(id) = cx.screen.focus.take() {
            ctx.memory_mut(|m| m.request_focus(id));
        }

        let inside = window.shrink(GAP);
        let side = Rect::from_min_max(
            inside.min,
            pos2(inside.left() + sidebar::WIDTH, inside.bottom()),
        );
        widgets::within(ui, side, "side", |ui| {
            sidebar::show(ui, &mut cx, &self.projects, self.place, muted);
        });

        // La fiche pousse la feuille, ou passe dessus quand la place manque.
        let open = cx.screen.open;
        let t = motion::toggle_progress(&ctx, Id::unique("card-open"), open.is_some(), 0.3);
        let over = window.width() < 1040.0;
        let width = (window.width() * 0.34).clamp(360.0, 500.0);
        let pushed = if over { 0.0 } else { (width + GAP) * t };
        let left = side.right() + GAP;
        let main = Rect::from_min_max(
            pos2(left, inside.top()),
            pos2(inside.right() - pushed, inside.bottom()),
        );
        surface(ui, p, main);
        widgets::within(ui, main, "main", |ui| {
            Self::main(ui, &mut cx, &self.projects, self.place, main);
        });
        round_off(ui, p, main, false);
        let shown = open.or(self.leaving.filter(|_| t > 0.0));
        if let Some((slot, task)) = shown
            && let Some(project) = self.projects.iter().find(|p| p.slot == slot)
        {
            let x = inside.right() - width + (width + 24.0) * (1.0 - t);
            let rect = Rect::from_min_max(pos2(x, inside.top()), pos2(x + width, inside.bottom()));
            if over && t > 0.0 {
                ui.painter().add(p.float().as_shape(rect, 12));
            }
            surface(ui, p, rect);
            // Posée au-dessus de la feuille, elle ne laisse pas passer les clics.
            ui.interact(
                rect,
                Id::unique("card-ground"),
                egui::Sense::click_and_drag(),
            );
            widgets::within(ui, rect, "card", |ui| {
                if open.is_none() {
                    ui.disable();
                }
                card::show(ui, &mut cx, project, task);
            });
            round_off(ui, p, rect, over);
        }

        menus::show(ui, &mut cx, &self.projects);
        dialogs::show(ui, &mut cx, &self.projects, window);
        zoom::show(ui, &mut cx, window);
        self.notices.show(ui, &mut cx, main);

        // Le son vient du côté du geste.
        let x = ctx
            .pointer_latest_pos()
            .map_or(0.5, |pos| pos.x / window.width().max(1.0));
        let pan = ((x - 0.5) * 0.7).clamp(-0.35, 0.35);
        actions.append(&mut cx.actions);
        let sounds = std::mem::take(&mut cx.sounds);
        if self.settings.sound == SoundChoice::All {
            for sound in sounds {
                self.services.sound.play(sound.with_pan(pan));
            }
        }
    }

    fn main(ui: &mut Ui, cx: &mut Cx<'_>, projects: &[ProjectState], place: Place, rect: Rect) {
        let on_a_board = projects
            .iter()
            .any(|p| place == Place::Project(p.slot) && p.view.tab == Tab::Board);
        if !on_a_board {
            // Quitter le Kanban en tenant une carte y renonce : au retour, elle tomberait là où
            // passe la souris.
            cx.screen.held = None;
        }
        let project = match place {
            Place::Inbox => return inbox::show(ui, cx, projects),
            Place::Home => return home::show(ui, cx, projects.is_empty()),
            Place::Project(slot) => projects.iter().find(|p| p.slot == slot),
        };
        let Some(project) = project else {
            return;
        };
        if project.snapshot.is_none() {
            return home::unavailable(ui, cx, project);
        }
        let top = header::show(ui, cx, project, rect);
        let below = rect.with_min_y(rect.top() + top);
        let line = egui::Stroke::new(1.0, cx.p.line);
        if project.view.tab != Tab::Sheet {
            ui.painter().hline(below.x_range(), below.top(), line);
        }
        let below = below.with_min_y(below.top() + 1.0);
        let name = match project.view.tab {
            Tab::Sheet => "tab-sheet",
            Tab::Board => "tab-board",
            Tab::Feed => "tab-feed",
            Tab::Plan => "tab-plan",
        };
        widgets::within(ui, below, name, |ui| {
            // Une vue entre en se posant ; ses boutons répondent déjà.
            let id = Id::unique(name).with(project.slot);
            let t = motion::appearance_progress(ui.ctx(), id, 0.2);
            ui.set_opacity(motion::ease_out(t));
            let rise = 7.0 * (1.0 - motion::settle(t));
            let transform = egui::emath::TSTransform::from_translation(vec2(0.0, rise));
            motion::paint_transformed(ui, transform, |ui| match project.view.tab {
                Tab::Sheet => sheet::show(ui, cx, project),
                Tab::Board => board::show(ui, cx, project),
                Tab::Feed => feed::show(ui, cx, project),
                Tab::Plan => plan::show(ui, cx, project),
            });
        });
    }
}

fn when_day(zone: Zone, now: Millis) -> String {
    crate::when::iso(zone.day(now))
}

fn surface(ui: &Ui, p: &Palette, rect: Rect) {
    ui.painter().add(p.rest().as_shape(rect, 12));
    ui.painter().rect_filled(rect, 12, p.card);
}

/// Un contenu qui défile n'a que des coins droits : on les recouvre du fond, puis on refait le bord.
fn round_off(ui: &Ui, p: &Palette, rect: Rect, floating: bool) {
    const R: f32 = 12.0;
    let painter = ui.painter();
    for (corner, to_center) in [
        (rect.left_bottom(), vec2(1.0, -1.0)),
        (rect.right_bottom(), vec2(-1.0, -1.0)),
    ] {
        // Posée sur la feuille, la fiche n'a pas le fond derrière ses coins.
        if floating {
            break;
        }
        let center = corner + to_center * R;
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(corner, p.ground);
        const STEPS: u32 = 10;
        for i in 0..=STEPS {
            let a = std::f32::consts::FRAC_PI_2 * i as f32 / STEPS as f32;
            let away = vec2(-to_center.x * a.cos(), -to_center.y * a.sin());
            mesh.colored_vertex(center + away * R, p.ground);
            if i > 0 {
                mesh.add_triangle(0, i, i + 1);
            }
        }
        painter.add(mesh);
    }
    painter.rect_stroke(rect, R, p.rim(), egui::StrokeKind::Outside);
}

impl eframe::App for TrackStorm {
    fn on_exit(&mut self) {
        self.end_visit();
        self.write_settings();
    }

    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let focused = ctx.input(|i| i.viewport().focused != Some(false));
        if focused != self.attentive {
            self.attentive = focused;
            self.worker.ask(Request::Attentive(focused));
        }
        self.receive(ctx);
        self.follow_branches();
        self.refresh_summaries(ctx);
        let time = motion::now(ctx);
        self.versions.look((self.services.clock)());
        let outcomes = self.versions.receive();
        self.tell_versions(outcomes, time);
        self.effects.forget_finished(time);
        self.notices.forget_old(time);
        ctx.request_repaint_after(TICK);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let mut actions = Vec::new();
        self.shortcuts(&ctx, &mut actions);
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        let paths = dropped.iter().map(|f| f.path().to_owned());
        actions.extend(paths.map(Action::OpenLocation));
        self.draw(ui, &mut actions);
        for key in std::mem::take(&mut self.pictures.wanted) {
            self.worker.ask(Request::LoadImage(key));
        }
        if !actions.is_empty() {
            ctx.request_repaint();
        }
        for action in actions {
            self.handle(&ctx, frame, action);
        }
        self.save(&ctx);
    }
}
