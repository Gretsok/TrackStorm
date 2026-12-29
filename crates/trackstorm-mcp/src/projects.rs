//! Les projets servis, et les sessions pour lesquelles ce processus répond.

use crate::view::View;
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf};
use trackstorm_core::*;
use trackstorm_i18n::Lang;
use trackstorm_store::{EventFilter, ExecuteError, Executed, Location, Store, StoreError};
use trackstorm_text::Phrases;

/// Une demande qui n'aboutit pas. L'IA lit le code, puis ce qui s'est passé et quoi faire.
#[derive(Debug)]
pub struct Failure {
    pub code: &'static str,
    pub message: String,
}

pub type Reply<T = Value> = Result<T, Failure>;

pub fn failure<T>(code: &'static str, message: impl Into<String>) -> Reply<T> {
    let message = message.into();
    Err(Failure { code, message })
}

/// Nouvelles détaillées dans une réponse, au plus.
const NEWS_LINES: usize = 10;
/// Au-delà, on dit combien il y en a sans les lire.
const NEWS_READ: i64 = 200;

struct Served {
    location: Location,
    /// Ouvert, ou pourquoi il ne l'est pas. On réessaie à chaque demande.
    store: Result<Store, String>,
    /// Sessions qui ont parlé par ce processus : il signale leur présence. La valeur est le
    /// dernier événement dont chacune a entendu parler.
    members: BTreeMap<SessionId, Seq>,
}

pub struct Projects {
    served: Vec<Served>,
    /// La personne dont c'est le poste.
    user: String,
}

fn store_error_text(error: &StoreError) -> String {
    let what_to_do = match error {
        StoreError::OutdatedSchema { .. } => {
            ". The user must back it up, then update it with \"trackstorm-cli upgrade\""
        }
        StoreError::NewerSchema { .. } => ". The user must update TrackStorm",
        error if error.is_busy() => ". Another program is writing: try again",
        _ => "",
    };
    format!("{error}{what_to_do}")
}

/// Le projet d'une demande, et qui la fait.
pub struct Desk<'a> {
    pub store: &'a mut Store,
    pub now: Millis,
    pub me: Option<SessionId>,
    pub user: &'a str,
    /// Où chercher le dépôt Git du projet.
    folders: Vec<PathBuf>,
    members: &'a mut BTreeMap<SessionId, Seq>,
}

impl Projects {
    pub fn open(locations: Vec<Location>, user: String) -> Self {
        let served = locations.into_iter().map(|location| Served {
            location,
            store: Err("not opened yet".into()),
            members: BTreeMap::new(),
        });
        let mut projects = Self {
            served: served.collect(),
            user,
        };
        for index in 0..projects.served.len() {
            projects.ensure_open(index);
        }
        projects
    }

    /// Projets inutilisables pour l'instant : où, et pourquoi.
    pub fn problems(&self) -> Vec<String> {
        let problem = |s: &Served| {
            let error = s.store.as_ref().err()?;
            Some(format!("{}: {error}", s.location.display_name()))
        };
        self.served.iter().filter_map(problem).collect()
    }

    fn ensure_open(&mut self, index: usize) {
        if self.served[index].store.is_ok() {
            return;
        }
        let opened = Store::open(&self.served[index].location).map_err(|e| store_error_text(&e));
        // Deux projets impossibles à distinguer recevraient les écritures l'un de l'autre.
        let opened = opened.and_then(|store| {
            let new = store.project();
            let others = self.served.iter().filter_map(|s| s.store.as_ref().ok());
            for other in others.map(Store::project) {
                if other.id == new.id {
                    return Err(
                        "this is a copy of another project served here. To use both, \
                                the user must restore the copy with --independent"
                            .into(),
                    );
                }
                if other.prefix == new.prefix {
                    return Err(format!(
                        "its prefix {} is already used by another project served here",
                        new.prefix
                    ));
                }
            }
            Ok(store)
        });
        self.served[index].store = opened;
    }

    /// Les projets que la demande peut viser : un seul, s'il est nommé ou s'il n'y en a qu'un.
    /// Une référence de tâche nomme son projet.
    fn locate(&mut self, project: Option<&str>, reference: Option<&str>) -> Reply<usize> {
        for index in 0..self.served.len() {
            self.ensure_open(index);
        }
        let prefix = reference.and_then(|r| Some(r.trim().rsplit_once('-')?.0));
        if let (None, None, [_]) = (project, prefix, &self.served[..]) {
            return Ok(0);
        }
        let Some(wanted) = project.or(prefix) else {
            let message = format!(
                "Several projects are served. Say which one: {}.",
                self.names()
            );
            return failure("AMBIGUOUS", message);
        };
        let wanted = fold(wanted.trim());
        let matches = |p: &Project| fold(&p.prefix) == wanted || fold(&p.name) == wanted;
        let is_wanted = |s: &Served| s.store.as_ref().is_ok_and(|s| matches(s.project()));
        if let Some(index) = self.served.iter().position(is_wanted) {
            return Ok(index);
        }
        let problems = self.problems();
        if !problems.is_empty() {
            return failure("PROJECT_UNAVAILABLE", problems.join("; "));
        }
        let message = format!(
            "No project \"{wanted}\" is served here. Served: {}.",
            self.names()
        );
        failure("NOT_FOUND", message)
    }

    fn names(&self) -> String {
        let open = self.served.iter().filter_map(|s| s.store.as_ref().ok());
        let mut names: Vec<_> = open
            .map(|s| format!("{} ({})", s.project().prefix, s.project().name))
            .collect();
        names.extend(self.problems());
        names.join(", ")
    }

    /// Fait travailler `work` sur le projet visé, puis ajoute à sa réponse ce que d'autres ont
    /// changé depuis le dernier appel de cette session.
    pub fn with(
        &mut self,
        project: Option<&str>,
        reference: Option<&str>,
        session: Option<&str>,
        work: impl FnOnce(&mut Desk) -> Reply,
    ) -> Reply {
        let index = self.locate(project, reference)?;
        self.with_index(index, session, work)
    }

    /// Le même travail sur chaque projet servi. Un projet injoignable n'empêche pas les autres.
    pub fn with_each(
        &mut self,
        session: Option<&str>,
        mut work: impl FnMut(&mut Desk) -> Reply,
    ) -> Reply {
        let mut all = Vec::new();
        for index in 0..self.served.len() {
            self.ensure_open(index);
            // Une session n'existe que dans un des projets : ailleurs, on lit sans se nommer.
            let known = session.filter(|s| {
                let store = self.served[index].store.as_ref().ok();
                store.is_some_and(|store| find_session(store.project(), s).is_some())
            });
            match self.with_index(index, known, &mut work) {
                Ok(value) => all.push(value),
                Err(error) => all.push(json!({
                    "project": self.served[index].location.display_name(),
                    "error": error.code,
                    "message": error.message,
                })),
            }
        }
        Ok(match <[Value; 1]>::try_from(all) {
            Ok([only]) => only,
            Err(all) => json!({ "projects": all }),
        })
    }

    fn with_index(
        &mut self,
        index: usize,
        session: Option<&str>,
        work: impl FnOnce(&mut Desk) -> Reply,
    ) -> Reply {
        let alone = self.served.len() == 1;
        let served = &mut self.served[index];
        let store = match &mut served.store {
            Ok(store) => store,
            Err(error) => {
                let place = served.location.display_name();
                return failure("PROJECT_UNAVAILABLE", format!("{place}: {error}."));
            }
        };
        let now = store.refresh().map_err(unavailable)?;
        let me = match session {
            Some(text) => match find_session(store.project(), text) {
                Some(id) => Some(id),
                None => {
                    let message = format!(
                        "There is no session \"{text}\" in this project. Call session_register."
                    );
                    return failure("NOT_FOUND", message);
                }
            },
            // Une seule session parle par ce processus : c'est elle.
            None if served.members.len() == 1 => served.members.keys().next().copied(),
            None => None,
        };
        // Le dossier du fichier d'abord. Celui où travaille l'IA ne dit rien s'il y a plusieurs
        // projets.
        let file = match &served.location {
            Location::Sqlite(file) => std::path::absolute(file)
                .ok()
                .and_then(|file| Some(file.parent()?.to_owned())),
            Location::Postgres { .. } => None,
        };
        let here = std::env::current_dir().ok().filter(|_| alone);
        let mut desk = Desk {
            folders: file.into_iter().chain(here).collect(),
            store,
            now,
            me,
            user: &self.user,
            members: &mut served.members,
        };
        if let Some(me) = me {
            desk.adopt(me)?;
        }
        let mut value = work(&mut desk)?;
        if let Some(news) = desk.news()? {
            value["news"] = news;
        }
        if let Some(reminder) = desk.me.and_then(|me| desk.view().reminder(me)) {
            value["reminder"] = reminder.into();
        }
        Ok(value)
    }

    /// Signale que les sessions de ce processus sont là. Une base injoignable un instant ne gêne
    /// pas : on recommence bientôt.
    pub fn keep_alive(&mut self) {
        self.each_membership(|store, members| store.touch_sessions(members, false));
    }

    /// Ce processus s'arrête : ses sessions s'en vont.
    pub fn leave(&mut self) {
        self.each_membership(Store::end_sessions);
    }

    fn each_membership(
        &mut self,
        mut action: impl FnMut(&mut Store, &[SessionId]) -> Result<(), StoreError>,
    ) {
        for served in &mut self.served {
            let members: Vec<_> = served.members.keys().copied().collect();
            if let (Ok(store), false) = (&mut served.store, members.is_empty())
                && let Err(error) = action(store, &members)
            {
                eprintln!("trackstorm-mcp: {}", store_error_text(&error));
            }
        }
    }
}

pub fn unavailable(error: StoreError) -> Failure {
    Failure {
        code: "PROJECT_UNAVAILABLE",
        message: format!("{}. Nothing was written.", store_error_text(&error)),
    }
}

/// « S17 » ou « 17 ».
pub fn find_session(project: &Project, text: &str) -> Option<SessionId> {
    let digits = text.trim().trim_start_matches(['S', 's']);
    Some(project.session_by_number(digits.parse().ok()?)?.id)
}

/// Le code d'un refus, et ce que l'IA peut faire quand la phrase ne suffit pas.
fn refusal_failure(project: &Project, refusal: &Refusal) -> Failure {
    let lang = Lang::En;
    let said = Phrases { lang, project }.refusal(refusal);
    let (code, advice) = match refusal {
        Refusal::HumanOnly(_) => (
            "FORBIDDEN",
            "Tell the user: they do it in TrackStorm or with trackstorm-cli.",
        ),
        Refusal::NotOwner { owner: Some(_) } => {
            ("FORBIDDEN", "You can add a note, or join as a contributor.")
        }
        Refusal::NotOwner { owner: None } => ("FORBIDDEN", ""),
        Refusal::UnknownTask
        | Refusal::UnknownSession
        | Refusal::UnknownQuestion(_)
        | Refusal::UnknownCriterion(_)
        | Refusal::UnknownImage(_) => ("NOT_FOUND", ""),
        Refusal::InvalidImage => ("INVALID_IMAGE", ""),
        Refusal::AlreadyClaimed { .. } => (
            "ALREADY_CLAIMED",
            "Do not do this work twice: join as a contributor on another part, or take another \
             task.",
        ),
        Refusal::ParticipationLost { .. } => (
            "PARTICIPATION_LOST",
            "Stop working on it and read it again with task_get.",
        ),
        Refusal::NotReady(_) => ("NOT_READY", ""),
        Refusal::RevisionConflict { .. } | Refusal::RevisionRequired { .. } => (
            "REVISION_CONFLICT",
            "task_get gives the text and its revision, plan_read for the plan.",
        ),
        Refusal::TooLong { .. } => ("TOO_LONG", ""),
        Refusal::ReasonRequired
        | Refusal::HandoffRequired
        | Refusal::Empty(_)
        | Refusal::TooMany { .. }
        | Refusal::Cycle(_)
        | Refusal::InvalidDate(_)
        | Refusal::InvalidPrefix
        | Refusal::InvalidRepository
        | Refusal::InvalidBranch
        | Refusal::WrongStatus(_)
        | Refusal::AgentGone
        | Refusal::QuestionClosed(_) => ("INVALID_REQUEST", ""),
    };
    let message = format!("{said} {advice}").trim_end().to_owned();
    Failure { code, message }
}

impl Desk<'_> {
    pub fn project(&self) -> &Project {
        self.store.project()
    }

    pub fn view(&self) -> View<'_> {
        View::new(self.store.project(), self.now, self.me)
    }

    /// Cette session parle par ce processus : elle est là, et active.
    fn adopt(&mut self, id: SessionId) -> Reply<()> {
        if !self.members.contains_key(&id) {
            let last_active = self.project().session(id).map_or(0, |s| s.last_active);
            // Son dernier appel est passé par un autre processus, avant un redémarrage.
            let filter = EventFilter {
                newest_first: true,
                limit: NEWS_READ,
                ..Default::default()
            };
            let recent = self.store.events(&filter).map_err(unavailable)?;
            let known = recent.iter().find(|e| e.at <= last_active);
            let oldest = recent.last().map_or(0, |e| e.seq - 1);
            self.members.insert(id, known.map_or(oldest, |e| e.seq));
        }
        self.store.touch_sessions(&[id], true).map_err(unavailable)
    }

    /// Une session vient de se déclarer : elle sait déjà tout ce qu'elle a lu.
    pub fn welcome(&mut self, id: SessionId) -> Reply<()> {
        let last_seq = self.project().last_seq;
        self.members.entry(id).or_insert(last_seq);
        self.me = Some(id);
        self.store.touch_sessions(&[id], true).map_err(unavailable)
    }

    /// Dit quel est le dépôt Git du projet, si personne ne l'a fait et qu'on le trouve. Ce n'est
    /// qu'une aide : un échec ne gêne pas.
    pub fn find_repository(&mut self) {
        if self.project().repository.is_some() {
            return;
        }
        let mut folders = self.folders.iter();
        if let Some(repository) = folders.find_map(|f| trackstorm_git::repository_of(f)) {
            let _ = self.act(&Command::LinkRepository { repository });
        }
    }

    pub fn execute(&mut self, actor: &Actor, command: &Command) -> Reply<Executed> {
        self.store
            .execute(actor, command, None)
            .map_err(|error| match error {
                ExecuteError::Refused(refusal) => refusal_failure(self.store.project(), &refusal),
                ExecuteError::Store(error) => unavailable(error),
            })
    }

    /// La commande, au nom de la session qui parle.
    pub fn act(&mut self, command: &Command) -> Reply<Executed> {
        match self.me {
            Some(me) => self.execute(&Actor::Agent(me), command),
            None => failure("INVALID_REQUEST", "Give your session, such as S17."),
        }
    }

    /// « SMTP-42 » ou « 42 ».
    pub fn task(&self, text: &str) -> Reply<TaskId> {
        let project = self.project();
        let number = match text.trim().rsplit_once('-') {
            Some((prefix, _)) if !prefix.eq_ignore_ascii_case(&project.prefix) => None,
            Some((_, number)) => Some(number),
            None => Some(text.trim()),
        };
        let task = number
            .and_then(|n| n.parse().ok())
            .and_then(|n| project.task_by_number(n));
        match task {
            Some(task) => Ok(task.id),
            None => {
                let message = format!(
                    "There is no task \"{text}\" in {} ({}). Look for it with tasks_list.",
                    project.name, project.prefix
                );
                failure("NOT_FOUND", message)
            }
        }
    }

    pub fn tasks(&self, texts: &[String]) -> Reply<Vec<TaskId>> {
        texts.iter().map(|text| self.task(text)).collect()
    }

    pub fn events(&mut self, filter: &EventFilter) -> Reply<Vec<Event>> {
        self.store.events(filter).map_err(unavailable)
    }

    /// Ce que d'autres ont fait depuis le dernier appel de cette session.
    fn news(&mut self) -> Reply<Option<Value>> {
        let last_seq = self.project().last_seq;
        let Some(me) = self.me else { return Ok(None) };
        let Some(known) = self.members.insert(me, last_seq) else {
            return Ok(None);
        };
        if known >= last_seq {
            return Ok(None);
        }
        let filter = EventFilter {
            after: Some(known),
            limit: NEWS_READ,
            ..Default::default()
        };
        let mut events = self.events(&filter)?;
        events.retain(|e| e.by != Author::Agent(me));
        if events.is_empty() {
            return Ok(None);
        }
        let project = self.project();
        let worked_on = |id: TaskId| {
            let who = Author::Agent(me);
            let task = project.task(id);
            task.is_some_and(|t| t.participations.iter().any(|p| p.who == who))
        };
        let (mine, others): (Vec<_>, Vec<_>) =
            events.iter().partition(|e| e.task.is_some_and(worked_on));
        let view = self.view();
        let first_shown = mine.len().saturating_sub(NEWS_LINES);
        let lines: Vec<_> = mine[first_shown..]
            .iter()
            .map(|e| match e.body {
                // Écrit pour cet agent : il doit tout lire.
                EventBody::Message { .. } => view.event(e, usize::MAX),
                _ => view.event(e, 300),
            })
            .collect();
        let hidden = others.len() + first_shown;
        let news = crate::view::Fields::default()
            .add("on_your_tasks", lines)
            .add("other_changes", (hidden > 0).then_some(hidden))
            .add("read_more", format!("events_list with after={known}"));
        Ok(Some(news.json()))
    }
}
