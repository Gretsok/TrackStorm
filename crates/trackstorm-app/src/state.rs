//! Ce que la fenêtre montre, et ce que les écrans demandent. Un écran ne modifie jamais un projet :
//! il pousse une [`Action`], traitée une fois l'image dessinée.

use crate::{
    effects::{Effects, Seen},
    github::Watched,
    journal::Crash,
    pictures::Pictures,
    plan::Editing,
    rows::{BandKind, Lane, Moment, Row, View},
    settings::{SavedLocation, Settings},
    snapshot::Snapshot,
    theme::Palette,
    versions::Versions,
    when::Zone,
    worker::{Problem, Slot},
};
use egui::Rect;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};
use trackstorm_core::{Author, Command, Expected, Millis, Presence, Seq, Status, TaskId};
use trackstorm_i18n::Lang;
use trackstorm_sound::{Cue, Sound};
use trackstorm_versions::Version;

/// Un projet du menu.
pub struct ProjectState {
    pub slot: Slot,
    /// Nom connu avant l'ouverture.
    pub name: String,
    pub location: SavedLocation,
    pub view: View,
    pub snapshot: Option<Arc<Snapshot>>,
    pub problem: Option<Problem>,
    /// Une base partagée attend son mot de passe.
    pub needs_password: bool,
    /// Écart entre l'heure de la base et celle du poste.
    pub clock_shift: Millis,
    pub seen: Seen,
    /// Calculé une fois par changement, lu à chaque image.
    pub summary: Summary,
    pub sheet: SheetCache,
    pub github: Watched,
}

/// Ce que le menu montre d'un projet.
#[derive(Clone, Debug, Default)]
pub struct Summary {
    /// Tâches principales encore ouvertes.
    pub open: usize,
    /// Part des tâches principales terminées.
    pub done: f32,
    pub inbox: Vec<Waiting>,
    pub agents: Vec<AgentLine>,
}

/// Une tâche qui attend la personne.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waiting {
    pub task: TaskId,
    pub expected: Expected,
    pub since: Millis,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentLine {
    pub who: Author,
    pub presence: Presence,
    /// Ce qu'il fait en ce moment.
    pub task: Option<TaskId>,
}

/// Les lignes de la feuille, gardées tant que rien ne change.
#[derive(Default)]
pub struct SheetCache {
    pub key: Option<(usize, View, String, Millis)>,
    pub rows: Rc<Vec<Row>>,
    /// Haut de chaque ligne, et le bas de la dernière.
    pub tops: Rc<Vec<f32>>,
    /// Heure d'arrivée des lignes nouvelles : elles apparaissent en fondu.
    pub born: Rc<HashMap<String, f64>>,
}

impl Summary {
    pub fn new(snapshot: &Snapshot, me: &str, now: Millis) -> Self {
        let project = &snapshot.project;
        let (mut open, mut done) = (0, 0);
        for task in project.all_tasks().filter(|t| t.parent.is_none()) {
            open += usize::from(task.status.is_open());
            done += usize::from(task.status == Status::Done);
        }
        let inbox = project.inbox(me, now);
        let waiting = inbox.iter().map(|i| Waiting {
            task: i.task.id,
            expected: i.expected,
            since: i.since,
        });
        let mut work: BTreeMap<&Author, TaskId> = BTreeMap::new();
        for task in project.all_tasks() {
            if let (Status::InProgress, Some(owner)) = (task.status, task.owner()) {
                work.entry(&owner.who).or_insert(task.id);
            }
        }
        // Celui qui aide travaille aussi. Sa propre tâche passe devant.
        let mut help: BTreeMap<&Author, TaskId> = BTreeMap::new();
        for task in project.all_tasks() {
            if matches!(task.status, Status::Todo | Status::InProgress) {
                for helper in task.active_participations() {
                    help.entry(&helper.who).or_insert(task.id);
                }
            }
        }
        let mut agents: Vec<_> = project
            .sessions
            .values()
            .map(|s| {
                let who = Author::Agent(s.id);
                let presence = s.presence(now);
                let helped = || help.get(&who).filter(|_| presence != Presence::Gone);
                let task = work.get(&who).or_else(helped).copied();
                let line = AgentLine {
                    who,
                    presence,
                    task,
                };
                (line, s.last_active)
            })
            // Un agent parti ne compte plus, sauf s'il laisse une tâche en plan.
            .filter(|(a, _)| a.presence != Presence::Gone || a.task.is_some())
            .collect();
        agents.sort_by_key(|(a, active)| {
            (a.presence != Presence::Active, std::cmp::Reverse(*active))
        });
        Self {
            open,
            done: done as f32 / (open + done).max(1) as f32,
            inbox: waiting.collect(),
            agents: agents.into_iter().map(|(a, _)| a).collect(),
        }
    }
}

impl ProjectState {
    pub fn name(&self) -> &str {
        self.snapshot
            .as_ref()
            .map_or(&self.name, |s| &s.project.name)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Inbox,
    Project(Slot),
    /// Aucun projet, ou on en ajoute un.
    Home,
}

/// Un texte à donner avant un geste.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Prompt {
    /// Une réponse qui n'était pas proposée.
    Answer(i64),
    SendBack,
    /// Clore sans soumission : dire ce qui a été fait.
    Finish,
    Cancel,
    Reopen,
    Release,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MenuKind {
    Phase(TaskId),
    /// Une carte lâchée sur une colonne où plusieurs gestes mènent.
    Move(TaskId, Lane),
    Owner(Vec<TaskId>),
    Priority(Vec<TaskId>),
    Due(Vec<TaskId>),
    Group(Vec<TaskId>),
    Tags(TaskId),
    Branch(TaskId),
    /// Autres gestes sur une tâche.
    Task(TaskId),
    GroupBy,
    Columns,
    Filter,
    Settings,
    Project(Slot),
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpenMenu {
    pub kind: MenuKind,
    pub slot: Slot,
    pub anchor: Rect,
    /// Image où il s'est ouvert : le clic qui l'ouvre ne doit pas le refermer.
    pub since: u64,
    /// Mois montré par le calendrier.
    pub month: Option<jiff::civil::Date>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Zoom {
    pub slot: Slot,
    pub number: i64,
    pub from: Rect,
    pub caption: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// Relier une IA à ce projet.
    ConnectAi(Slot),
    RenameProject(Slot),
    /// Le dépôt Git du projet.
    Repository(Slot),
    /// Donner à ce poste accès à GitHub.
    ConnectGitHub(Slot),
    /// Le lancement précédent a planté.
    Crash,
    /// Les versions de TrackStorm.
    Versions,
}

/// Ce que la personne est en train de faire. Rien de tout cela n'est enregistré.
#[derive(Default)]
pub struct Screen {
    pub open: Option<(Slot, TaskId)>,
    pub picked: BTreeSet<TaskId>,
    /// Dernière tâche choisie : Majuscule étend le choix depuis elle.
    pub last_picked: Option<TaskId>,
    pub renaming: Option<TaskId>,
    /// Le titre se réécrit dans la fiche, pas dans la feuille.
    pub renaming_in_card: bool,
    pub prompt: Option<(TaskId, Prompt)>,
    /// Consigne de reprise montrée pour cette tâche.
    pub relay: Option<TaskId>,
    /// Points à vérifier dépliés. `None` : selon ce que la tâche attend.
    pub unfolded: Option<bool>,
    pub only_shots: bool,
    pub editing_description: Option<TaskId>,
    pub editing_plan: Option<Editing>,
    /// Version du plan qu'on relit, à la place du plan actuel.
    pub old_plan: Option<(Slot, Seq)>,
    pub feed_limit: usize,
    /// Le dépôt proposé vient du dossier du projet.
    pub repository_found: bool,
    /// La personne vient de demander si GitHub répond.
    pub github_checked: bool,
    /// Textes en cours, par champ : jamais perdus par une nouvelle qui arrive.
    pub drafts: HashMap<String, String>,
    pub menu: Option<OpenMenu>,
    pub zoom: Option<Zoom>,
    /// La capture retourne à sa vignette depuis cette heure.
    pub zoom_closing: Option<f64>,
    pub dialog: Option<Dialog>,
    /// Ce que dit [`Dialog::Crash`].
    pub crash: Option<Crash>,
    /// Champ à prendre à la prochaine image.
    pub focus: Option<egui::Id>,
    /// Ligne à montrer dans la feuille : la tâche vient d'être créée ou ouverte d'ailleurs.
    pub reveal: Option<TaskId>,
    pub held: Option<Held>,
    /// Texte copié à l'instant, pour dire « Copié ».
    pub copied: Option<(String, f64)>,
}

impl Screen {
    pub fn draft(&mut self, key: &str) -> &mut String {
        self.drafts.entry(key.to_owned()).or_default()
    }
}

/// Une carte du Kanban tenue à la souris.
#[derive(Clone, Copy, Debug)]
pub struct Held {
    pub task: TaskId,
    /// Où on la tient, depuis son coin.
    pub grip: egui::Vec2,
    /// Dernière place connue de la souris : elle peut sortir de la fenêtre.
    pub at: egui::Pos2,
}

pub enum Action {
    Go(Place),
    Open(Slot, TaskId),
    CloseCard,
    /// Des commandes sur un projet ; le brouillon `draft` est vidé quand elles ont réussi.
    Do {
        slot: Slot,
        commands: Vec<Command>,
        sound: Option<Sound>,
        draft: Option<String>,
    },
    View(Slot, Box<dyn FnOnce(&mut View)>),
    Settings(Box<dyn FnOnce(&mut Settings)>),
    /// Essaie un son, même coupé.
    Listen(Sound),
    Copy(String),
    NewTask {
        slot: Slot,
        band: BandKind,
        title: String,
    },
    CreateProject(String),
    PickProject,
    OpenLocation(PathBuf),
    /// Base partagée : adresse et mot de passe.
    Connect {
        address: String,
        password: String,
    },
    GivePassword(Slot, String),
    Retry(Slot),
    Upgrade(Slot),
    Backup(Slot),
    RemoveProject(Slot),
    /// Cherche le dépôt Git de ce dossier.
    FindRepository(Slot, PathBuf),
    CheckGitHub(Slot),
    DismissNotice(u64),
    /// Montre le dossier des journaux de l'application.
    ShowJournals,
    /// Montre le journal du lancement qui a planté.
    ShowCrashJournal,
    ShowVersions,
    FetchVersions,
    InstallVersion(Version),
    RemoveVersion(Version),
    /// `None` : toujours la plus récente.
    OpenByDefault(Option<Version>),
    CheckVersionsDaily(bool),
    DismissOffer,
}

impl Action {
    /// Pour le journal de l'application : le geste, sans rien de ce qu'il contient.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Go(_) => "Go",
            Self::Open(..) => "Open",
            Self::CloseCard => "CloseCard",
            Self::Do { .. } => "Do",
            Self::View(..) => "View",
            Self::Settings(_) => "Settings",
            Self::Listen(_) => "Listen",
            Self::Copy(_) => "Copy",
            Self::NewTask { .. } => "NewTask",
            Self::CreateProject(_) => "CreateProject",
            Self::PickProject => "PickProject",
            Self::OpenLocation(_) => "OpenLocation",
            Self::Connect { .. } => "Connect",
            Self::GivePassword(..) => "GivePassword",
            Self::Retry(_) => "Retry",
            Self::Upgrade(_) => "Upgrade",
            Self::Backup(_) => "Backup",
            Self::RemoveProject(_) => "RemoveProject",
            Self::FindRepository(..) => "FindRepository",
            Self::CheckGitHub(_) => "CheckGitHub",
            Self::DismissNotice(_) => "DismissNotice",
            Self::ShowJournals => "ShowJournals",
            Self::ShowCrashJournal => "ShowCrashJournal",
            Self::ShowVersions => "ShowVersions",
            Self::FetchVersions => "FetchVersions",
            Self::InstallVersion(_) => "InstallVersion",
            Self::RemoveVersion(_) => "RemoveVersion",
            Self::OpenByDefault(_) => "OpenByDefault",
            Self::CheckVersionsDaily(_) => "CheckVersionsDaily",
            Self::DismissOffer => "DismissOffer",
        }
    }
}

/// Ce que tout écran peut lire et demander.
pub struct Cx<'a> {
    pub lang: Lang,
    pub p: &'static Palette,
    pub me: &'a str,
    pub zone: Zone,
    /// Heure du poste.
    pub now: Millis,
    pub settings: &'a Settings,
    /// Programme des IA, quand ce n'est pas celui livré à côté : les tests fixent le leur.
    pub server: Option<String>,
    pub version: &'static str,
    pub versions: &'a Versions,
    pub screen: &'a mut Screen,
    pub effects: &'a Effects,
    pub pictures: &'a mut Pictures,
    pub actions: Vec<Action>,
    pub sounds: Vec<Sound>,
}

impl Cx<'_> {
    pub fn play(&mut self, cue: Cue) {
        self.sounds.push(Sound::new(cue));
    }

    pub fn push(&mut self, action: Action) {
        self.actions.push(action);
    }

    pub fn moment(&self, project: &ProjectState) -> Moment {
        self.zone.moment(self.now + project.clock_shift)
    }

    pub fn run(&mut self, slot: Slot, command: Command, cue: Cue) {
        self.actions.push(Action::Do {
            slot,
            commands: vec![command],
            sound: Some(Sound::new(cue)),
            draft: None,
        });
    }

    pub fn change_view(&mut self, slot: Slot, change: impl FnOnce(&mut View) + 'static) {
        self.actions.push(Action::View(slot, Box::new(change)));
    }

    pub fn change_settings(&mut self, change: impl FnOnce(&mut Settings) + 'static) {
        self.actions.push(Action::Settings(Box::new(change)));
    }

    pub fn open_menu(&mut self, ctx: &egui::Context, slot: Slot, kind: MenuKind, anchor: Rect) {
        self.play(Cue::Press);
        self.screen.menu = Some(OpenMenu {
            kind,
            slot,
            anchor,
            since: ctx.cumulative_frame_nr(),
            month: None,
        });
    }

    pub fn tr(&self, key: &'static str) -> &'static str {
        self.lang.tr(key)
    }

    pub fn tr_with(&self, key: &'static str, args: &[(&str, &str)]) -> String {
        self.lang.tr_with(key, args)
    }
}
