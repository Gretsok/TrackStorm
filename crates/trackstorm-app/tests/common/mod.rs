//! L'application complète dans un harnais, sur de vraies bases SQLite temporaires.
#![allow(dead_code, reason = "each test file uses its own part")]

pub mod demo;
mod gpu;

use egui::accesskit::Role;
use egui_kittest::{
    Harness, Node, SnapshotOptions,
    kittest::{NodeT, Queryable},
};
use jiff::tz::Offset;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use trackstorm_app::{
    app::{Services, TrackStorm},
    files::Files,
    github::Git,
    journal::Crash,
    settings::{SavedLocation, SavedProject, Settings, SoundChoice, ThemeChoice},
    versions::VersionSource,
    when::Zone,
    worker::Timing,
};
use trackstorm_core::{Actor, Command, Event, Millis, Project};
use trackstorm_git::Access;
use trackstorm_i18n::Lang;
use trackstorm_sound::{Cue, Sound, SoundOutput};
use trackstorm_store::{EventFilter, Location, Store};
use trackstorm_versions::{
    InstalledVersion, LauncherSettings, Release, ReleaseFamily, Version, VersionError,
};

/// Lundi 28 décembre 2026, 21 h 44 min 20 s en temps universel : loin d'un changement de minute.
pub const NOW: Millis = 1_798_494_260_000;

/// Dialogues de fichiers simulés : rendent le chemin préparé par le test.
#[derive(Clone, Default)]
pub struct FakeFiles(
    pub Arc<Mutex<Option<PathBuf>>>,
    /// Ce que le système aurait ouvert.
    pub Arc<Mutex<Vec<PathBuf>>>,
);

impl Files for FakeFiles {
    fn pick(&mut self, _: &str, _: &eframe::Frame) -> Option<PathBuf> {
        self.0.lock().unwrap().take()
    }
    fn save(&mut self, _: &str, _: &str, _: &eframe::Frame) -> Option<PathBuf> {
        self.0.lock().unwrap().take()
    }
    fn open(&mut self, path: &Path) -> std::io::Result<()> {
        self.1.lock().unwrap().push(path.to_owned());
        Ok(())
    }
}

/// Retient ce qui aurait été entendu : jamais de vrai son pendant les tests.
#[derive(Clone, Default)]
pub struct Recorder(Arc<Mutex<Vec<Sound>>>);

impl SoundOutput for Recorder {
    fn play(&self, sound: Sound) {
        self.0.lock().unwrap().push(sound);
    }
    fn set_volume(&self, _: u8) {}
}

/// Un GitHub à la main du test : sa réponse, et ce qu'on lui a demandé.
#[derive(Clone)]
pub struct FakeGitHub {
    pub access: Arc<Mutex<Result<(), Access>>>,
    pub asked: Arc<Mutex<Vec<Vec<String>>>>,
    /// Le dépôt où se trouve le dossier du projet.
    pub folder: Arc<Mutex<Option<String>>>,
}

impl FakeGitHub {
    fn service(&self) -> Git {
        let (github, folder) = (self.clone(), self.folder.clone());
        Git {
            branches: Box::new(move |_, names| {
                github.asked.lock().unwrap().push(names.to_vec());
                let access = *github.access.lock().unwrap();
                access.map(|()| demo::branches(names))
            }),
            repository_of: Box::new(move |_| folder.lock().unwrap().clone()),
            every: Duration::from_secs(3_600),
        }
    }
}

/// Un lanceur imité : jamais de réseau ni de vraie installation pendant les tests.
#[derive(Default)]
pub struct FakeLauncher {
    pub installed: Mutex<Vec<InstalledVersion>>,
    pub settings: Mutex<LauncherSettings>,
    pub published: Vec<Release>,
    /// Les installations échouent.
    pub broken: bool,
    /// Tenu par le test, les installations attendent.
    pub gate: Mutex<()>,
}

pub fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

impl FakeLauncher {
    pub fn new(installed: &[&str], published: &[&str]) -> Self {
        let installed = installed.iter().map(|text| InstalledVersion {
            version: version(text),
            format: 2,
        });
        let published = published.iter().map(|text| Release {
            family: ReleaseFamily::App,
            version: version(text),
            prerelease: text.contains('-'),
            page: format!("https://github.com/Gretsok/TrackStorm/releases/tag/v{text}"),
            assets: Vec::new(),
        });
        Self {
            installed: Mutex::new(installed.collect()),
            published: published.collect(),
            ..Self::default()
        }
    }
}

impl VersionSource for FakeLauncher {
    fn installed(&self) -> Result<Vec<InstalledVersion>, VersionError> {
        Ok(self.installed.lock().unwrap().clone())
    }
    fn settings(&self) -> LauncherSettings {
        self.settings.lock().unwrap().clone()
    }
    fn save_settings(&self, settings: &LauncherSettings) -> Result<(), VersionError> {
        *self.settings.lock().unwrap() = settings.clone();
        Ok(())
    }
    fn published(&self) -> Result<Vec<Release>, VersionError> {
        Ok(self.published.clone())
    }
    fn install(&self, release: &Release) -> Result<(), VersionError> {
        let _open = self.gate.lock().unwrap();
        if self.broken {
            return Err(VersionError::Checksum);
        }
        let mut installed = self.installed.lock().unwrap();
        installed.push(InstalledVersion {
            version: release.version.clone(),
            format: 2,
        });
        installed.sort_by(|a, b| a.version.cmp(&b.version));
        Ok(())
    }
    fn remove(&self, version: &Version) -> Result<(), VersionError> {
        let mut installed = self.installed.lock().unwrap();
        installed.retain(|i| i.version != *version);
        Ok(())
    }
}

pub struct Options {
    pub lang: Lang,
    pub theme: ThemeChoice,
    pub size: [f32; 2],
    pub settings: Settings,
    /// Le projet d'exemple ; sinon l'accueil.
    pub demo: bool,
    /// Tâches ajoutées au projet d'exemple, pour mesurer.
    pub extra: usize,
    /// Longueur du journal à atteindre, en y ajoutant des notes.
    pub journal: i64,
    /// Pixels par point.
    pub scale: f32,
    /// Entre deux relectures du projet.
    pub look_every: Duration,
    /// Ce que le lancement précédent a laissé.
    pub crash: Option<Crash>,
    /// Le projet d'exemple a un dépôt sur GitHub, et voici si ce poste y a accès.
    pub git: Option<Result<(), Access>>,
    /// Le lanceur qui a démarré l'application.
    pub launcher: Option<Arc<FakeLauncher>>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            lang: Lang::Fr,
            theme: ThemeChoice::Light,
            size: [1320.0, 820.0],
            settings: Settings {
                reduced_motion: true,
                ..Settings::default()
            },
            demo: true,
            extra: 0,
            journal: 0,
            scale: 1.0,
            look_every: Duration::from_millis(20),
            crash: None,
            git: None,
            launcher: None,
        }
    }
}

pub struct App {
    pub harness: Harness<'static, TrackStorm>,
    pub dir: tempfile::TempDir,
    pub files: FakeFiles,
    pub sounds: Recorder,
    pub github: FakeGitHub,
    shift: Millis,
}

fn machine_time() -> Millis {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    Millis::try_from(now.as_millis()).unwrap()
}

impl App {
    pub fn new(options: Options) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let settings_path = dir.path().join("settings.toml");
        let path = dir.path().join("Boulangerie.trackstorm");
        let mut settings = Settings {
            lang: Some(options.lang),
            theme: options.theme,
            user: Some("Ana".into()),
            sound: SoundChoice::All,
            ..options.settings
        };
        if options.demo {
            let english = options.lang != Lang::Fr;
            demo::create(&path, NOW, english, options.git.is_some());
            if options.extra > 0 {
                demo::fill(&path, NOW, options.extra, options.journal);
            }
            settings.projects.insert(
                0,
                SavedProject {
                    name: "Boulangerie".into(),
                    location: SavedLocation::File { path },
                    view: settings
                        .projects
                        .first()
                        .map(|p| p.view.clone())
                        .unwrap_or_default(),
                },
            );
            settings.projects.truncate(1);
        }
        settings.save(&settings_path).unwrap();
        let shift = NOW - machine_time();
        let files = FakeFiles::default();
        let sounds = Recorder::default();
        let github = FakeGitHub {
            access: Arc::new(Mutex::new(options.git.unwrap_or(Ok(())))),
            asked: Arc::default(),
            folder: Arc::default(),
        };
        let services = Services {
            settings_path: Some(settings_path),
            clock: Box::new(move || machine_time() + shift),
            zone: Zone::Fixed(Offset::constant(1)),
            sound: Box::new(sounds.clone()),
            files: Box::new(files.clone()),
            timing: Timing {
                attentive: options.look_every,
                idle: options.look_every,
                retry: Duration::from_millis(50),
                clock_shift: shift,
            },
            user: "Ana".into(),
            server: Some("trackstorm-mcp".into()),
            version: "0.1.0",
            versions: options.launcher.map(|l| l as Arc<dyn VersionSource>),
            journals: Some(dir.path().join("journaux")),
            crash: options.crash,
            git: github.service(),
        };
        let theme = match options.theme {
            ThemeChoice::Dark => egui::Theme::Dark,
            _ => egui::Theme::Light,
        };
        let harness = Harness::builder()
            .with_size(options.size)
            .with_pixels_per_point(options.scale)
            .with_step_dt(0.01)
            .with_max_steps(600)
            .with_theme(theme)
            .renderer(gpu::renderer())
            .build_eframe(move |cc| TrackStorm::new(&cc.egui_ctx, services, None));
        let mut app = Self {
            harness,
            dir,
            files,
            sounds,
            github,
            shift,
        };
        if options.demo {
            app.until("Projet ouvert", |app| {
                app.harness.query_all_by_role(Role::CheckBox).count() > 5
            });
        }
        app.settle();
        app
    }

    pub fn path(&self) -> PathBuf {
        self.dir.path().join("Boulangerie.trackstorm")
    }

    pub fn ctx(&self) -> egui::Context {
        self.harness.ctx.clone()
    }

    /// Une image à la fois, le temps que la base réponde.
    #[track_caller]
    pub fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "toujours pas : {what}"
            );
            std::thread::sleep(Duration::from_millis(3));
            self.harness.step();
        }
    }

    /// Laisse finir les mouvements, les lectures et les écritures en cours.
    pub fn settle(&mut self) {
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(4));
            self.harness.step();
        }
        self.harness.run();
        while self.harness.state().is_waiting() {
            std::thread::sleep(Duration::from_millis(3));
            self.harness.step();
        }
        self.harness.run();
    }

    /// Tout élément dont le nom est exactement celui-ci.
    #[track_caller]
    pub fn node<'a>(&'a self, name: &'a str) -> Node<'a> {
        let mut nodes = self
            .harness
            .query_all_by(move |n| n.label().as_deref() == Some(name) && n.role() != Role::Label);
        nodes
            .next()
            .unwrap_or_else(|| panic!("introuvable : {name}\n{}", self.names()))
    }

    pub fn has(&self, text: &str) -> bool {
        let mut nodes = self.harness.query_all_by(|n| {
            n.label().is_some_and(|l| l.contains(text))
                || n.value().is_some_and(|v| v.contains(text))
        });
        nodes.next().is_some()
    }

    /// Ce qu'un lecteur d'écran trouve dans la fenêtre.
    pub fn names(&self) -> String {
        let nodes = self.harness.query_all_by(|_| true);
        let lines = nodes.filter_map(|n| {
            let n = n.accesskit_node();
            Some(format!("{:?} « {} »", n.role(), n.label()?))
        });
        lines.collect::<Vec<_>>().join("\n")
    }

    #[track_caller]
    pub fn click(&mut self, name: &str) {
        self.node(name).click();
        self.settle();
    }

    /// Clique à cet endroit, quoi qu'il s'y trouve.
    pub fn click_at(&mut self, at: egui::Pos2) {
        self.harness.hover_at(at);
        self.harness.drag_at(at);
        self.harness.drop_at(at);
        self.settle();
    }

    /// Laisse passer ce temps à l'écran.
    pub fn pass(&mut self, seconds: f64) {
        let end = self.ctx().input(|i| i.time) + seconds;
        while self.ctx().input(|i| i.time) < end {
            self.harness.step();
        }
    }

    /// Les adresses ouvertes par ce bouton.
    #[track_caller]
    pub fn opened_by_a_click_on(&mut self, name: &str) -> Vec<String> {
        self.node(name).click();
        self.harness.step();
        let commands = &self.harness.output().platform_output.commands;
        let opened = commands.iter().filter_map(|c| match c {
            egui::OutputCommand::OpenUrl(open) => Some(open.url.clone()),
            _ => None,
        });
        opened.collect()
    }

    /// Fait défiler jusqu'à cet élément.
    #[track_caller]
    pub fn reach(&mut self, name: &str) {
        self.node(name).scroll_to_me();
        self.settle();
    }

    #[track_caller]
    /// Prend à la souris ce qui est en `from`, le mène en `to` sans le lâcher.
    pub fn carry(&mut self, from: egui::Pos2, to: egui::Pos2) {
        self.harness.drag_at(from);
        self.harness.step();
        for part in 1..=4 {
            let at = from + (to - from) * (part as f32 / 4.0);
            self.harness.hover_at(at);
            self.harness.step();
        }
        self.settle();
    }

    pub fn write(&mut self, name: &str, text: &str) {
        self.node(name).focus();
        self.harness.step();
        self.node(name).type_text(text);
        self.settle();
    }

    pub fn press(&mut self, key: egui::Key) {
        self.harness.key_press(key);
        self.settle();
    }

    pub fn take_cues(&mut self) -> Vec<Cue> {
        std::mem::take(&mut *self.sounds.0.lock().unwrap())
            .into_iter()
            .map(|s| s.cue)
            .collect()
    }

    /// Un autre programme, sur le même projet et à la même heure.
    pub fn store(&self) -> Store {
        self.store_at(&self.path())
    }

    pub fn store_at(&self, path: &Path) -> Store {
        let mut store = Store::open(&Location::Sqlite(path.to_owned())).unwrap();
        store.shift_clock(self.shift);
        store.refresh().unwrap();
        store
    }

    /// Ce qui est vraiment sur le disque.
    pub fn stored(&self) -> Project {
        self.store().project().clone()
    }

    pub fn last_event(&self) -> Event {
        let filter = EventFilter {
            limit: i64::MAX,
            ..EventFilter::default()
        };
        self.store().events(&filter).unwrap().pop().unwrap()
    }

    /// L'agent qui porte ce nom fait quelque chose de son côté.
    pub fn agent(&self, label: &str, command: &Command) {
        let mut store = self.store();
        let sessions = &store.project().sessions;
        let session = sessions.values().find(|s| s.label == label).unwrap().id;
        store
            .execute(&Actor::Agent(session), command, None)
            .unwrap();
    }

    #[track_caller]
    pub fn snapshot(&mut self, name: &str) {
        self.settle();
        // Le pointeur au milieu d'un écran y laisserait un survol.
        self.harness.event(egui::Event::PointerGone);
        self.settle();
        // Le bord adouci d'une lettre varie un peu d'une carte graphique à l'autre ; un mot ou une
        // couleur qui change touche bien plus de pixels.
        let options = SnapshotOptions::new().threshold(1.5).max_failed_pixels(16);
        self.harness.snapshot_options(name, &options);
    }
}
