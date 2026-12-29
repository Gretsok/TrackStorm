//! Les versions de TrackStorm vues de l'application : celles que le lanceur a installées, celles qui
//! sont publiées. Ce qui lit le réseau ou installe se fait dans un fil à part ; les écrans ne font
//! que lire l'état.

use crate::journal::variant_name;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};
use trackstorm_core::Millis;
use trackstorm_i18n::Lang;
use trackstorm_versions::{
    InstallFolder, InstalledVersion, LAUNCHER_FOLDER_VARIABLE, LauncherSettings, Platform, Release,
    ReleaseClient, ReleaseFamily, Version, VersionChoice, VersionError, VersionRequest,
    choose_version, find_update,
};

/// Une recherche des versions publiées par jour, au plus.
const DAY: Millis = 24 * 60 * 60 * 1000;
/// La fenêtre reste ouverte des jours : on regarde de temps en temps si la recherche est due.
const LOOK_EVERY: Millis = 60 * 60 * 1000;

/// Dossier du lanceur qui a démarré cette version. Une version démarrée à la main n'en a pas.
fn launcher_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os(LAUNCHER_FOLDER_VARIABLE)?);
    dir.is_dir().then_some(dir)
}

/// Le programme à donner aux IA : celui du lanceur reste juste quand la version change.
pub fn launcher_server() -> Option<String> {
    let name = format!("trackstorm-mcp{}", std::env::consts::EXE_SUFFIX);
    let path = launcher_dir()?.join(name);
    path.is_file().then(|| path.display().to_string())
}

/// Ce que l'application fait des versions : celles du lanceur, ou une imitation dans les tests.
pub trait VersionSource: Send + Sync {
    fn installed(&self) -> Result<Vec<InstalledVersion>, VersionError>;
    fn settings(&self) -> LauncherSettings;
    fn save_settings(&self, settings: &LauncherSettings) -> Result<(), VersionError>;
    /// Les versions publiées pour ce système, de la plus récente à la plus ancienne.
    fn published(&self) -> Result<Vec<Release>, VersionError>;
    /// Télécharge, vérifie et installe.
    fn install(&self, release: &Release) -> Result<(), VersionError>;
    fn remove(&self, version: &Version) -> Result<(), VersionError>;
}

/// Les versions installées par le lanceur, et celles publiées sur GitHub.
pub struct LauncherVersions(InstallFolder);

impl LauncherVersions {
    /// Seulement si un lanceur a démarré l'application : sans lui, rien n'ouvrirait ces versions.
    pub fn from_env() -> Option<Self> {
        launcher_dir()?;
        InstallFolder::from_env().ok().map(Self)
    }
}

impl VersionSource for LauncherVersions {
    fn installed(&self) -> Result<Vec<InstalledVersion>, VersionError> {
        self.0.installed_versions()
    }
    fn settings(&self) -> LauncherSettings {
        self.0.settings()
    }
    fn save_settings(&self, settings: &LauncherSettings) -> Result<(), VersionError> {
        self.0.save_settings(settings)
    }
    fn published(&self) -> Result<Vec<Release>, VersionError> {
        let platform = Platform::current();
        let mut releases = ReleaseClient::new().fetch_releases()?;
        releases.retain(|r| {
            r.family == ReleaseFamily::App && platform.is_some_and(|p| r.archive(p).is_some())
        });
        Ok(releases)
    }
    fn install(&self, release: &Release) -> Result<(), VersionError> {
        let platform =
            Platform::current().ok_or_else(|| VersionError::NoArchive(release.version.clone()))?;
        ReleaseClient::new().install(&self.0, release, platform)?;
        Ok(())
    }
    fn remove(&self, version: &Version) -> Result<(), VersionError> {
        self.0.uninstall(version)
    }
}

/// Ce que rapporte un fil.
enum Reply {
    Installed(Vec<InstalledVersion>, LauncherSettings),
    /// Recherche du jour, ou demandée par la personne.
    Published {
        result: Result<Vec<Release>, VersionError>,
        daily: bool,
    },
    Changed(Change, Result<(), VersionError>),
    /// Le fil a fini, quoi qu'il ait dit.
    Finished,
}

/// Une installation ou un retrait.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Install(Version),
    Remove(Version),
}

/// Ce qui s'est passé, à dire à la personne.
#[derive(Debug)]
pub enum Outcome {
    /// `next` : c'est elle qui s'ouvrira la prochaine fois.
    Installed {
        version: Version,
        next: bool,
    },
    Removed(Version),
    NotInstalled(Version, VersionError),
    NotRemoved(Version, VersionError),
    /// Les versions publiées n'ont pas pu être lues.
    NotFetched(VersionError),
    NotSaved(VersionError),
}

impl Outcome {
    pub fn text(&self, lang: Lang) -> String {
        let of = |key, version: &Version| lang.tr_with(key, &[("version", &version.to_string())]);
        let failed = |key, version: &Version, error: &VersionError| {
            let args = [
                ("version", &*version.to_string()),
                ("reason", &*error.describe(lang)),
            ];
            lang.tr_with(key, &args)
        };
        match self {
            Self::Installed { version, next } if *next => of("versions.installed_next", version),
            Self::Installed { version, .. } => of("versions.installed_beside", version),
            Self::Removed(version) => of("versions.removed", version),
            Self::NotInstalled(version, e) => failed("launcher.install_failed", version, e),
            Self::NotRemoved(version, e) => failed("versions.remove_failed", version, e),
            Self::NotFetched(e) => {
                lang.tr_with("launcher.check_failed", &[("reason", &e.describe(lang))])
            }
            Self::NotSaved(e) => lang.tr_with("versions.failed", &[("reason", &e.describe(lang))]),
        }
    }

    pub fn is_error(&self) -> bool {
        !matches!(self, Self::Installed { .. } | Self::Removed(_))
    }
}

/// L'état des versions, tenu à jour par des fils.
pub struct Versions {
    source: Option<Arc<dyn VersionSource>>,
    running: Version,
    wake: Arc<dyn Fn() + Send + Sync>,
    tx: Sender<Reply>,
    rx: Receiver<Reply>,
    threads: usize,
    next_look: Millis,
    installed: Vec<InstalledVersion>,
    settings: LauncherSettings,
    published: Option<Vec<Release>>,
    fetching: bool,
    offer: Option<Release>,
    change: Option<Change>,
}

impl Versions {
    /// `running` : la version de cette application.
    pub fn new(
        source: Option<Arc<dyn VersionSource>>,
        running: &str,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let (tx, rx) = channel();
        Self {
            source,
            running: Version::parse(running).unwrap_or(Version::new(0, 0, 0)),
            wake: Arc::new(wake),
            tx,
            rx,
            threads: 0,
            next_look: 0,
            installed: Vec::new(),
            settings: LauncherSettings::default(),
            published: None,
            fetching: false,
            offer: None,
            change: None,
        }
    }

    /// Un lanceur a démarré l'application : il y a des versions à gérer.
    pub fn is_available(&self) -> bool {
        self.source.is_some()
    }

    /// Un fil n'a pas encore tout rapporté.
    pub fn is_working(&self) -> bool {
        self.threads > 0
    }

    pub fn is_running(&self, version: &Version) -> bool {
        self.running == *version
    }

    /// Les versions installées, de la plus récente à la plus ancienne.
    pub fn installed(&self) -> impl Iterator<Item = &Version> {
        self.installed.iter().rev().map(|i| &i.version)
    }

    /// La version qui s'ouvrira la prochaine fois.
    pub fn next(&self) -> Option<Version> {
        let request = VersionRequest {
            default: self.settings.default.clone(),
            ..VersionRequest::default()
        };
        match choose_version(&self.installed, &request) {
            VersionChoice::Use(version) => Some(version),
            VersionChoice::Missing(_) => None,
        }
    }

    /// Celle qu'on a choisie d'ouvrir ; sinon, toujours la plus récente.
    pub fn default(&self) -> Option<&Version> {
        self.settings.default.as_ref()
    }

    pub fn checks_daily(&self) -> bool {
        self.settings.check_updates
    }

    /// Les versions publiées pas encore installées, une fois lues.
    pub fn installable(&self) -> Option<Vec<&Release>> {
        let published = self.published.as_ref()?;
        let missing = |r: &&Release| !self.installed.iter().any(|i| i.version == r.version);
        Some(published.iter().filter(missing).collect())
    }

    pub fn is_fetching(&self) -> bool {
        self.fetching
    }

    /// Une nouvelle version, proposée jusqu'à ce qu'on l'installe ou l'écarte.
    pub fn offer(&self) -> Option<&Release> {
        self.offer.as_ref()
    }

    pub fn dismiss_offer(&mut self) {
        self.offer = None;
    }

    /// L'installation ou le retrait en cours.
    pub fn change(&self) -> Option<&Change> {
        self.change.as_ref()
    }

    fn spawn(
        &mut self,
        work: impl FnOnce(&dyn VersionSource, &dyn Fn(Reply)) + Send + 'static,
    ) -> bool {
        /// Dit que le fil a fini même s'il panique : sinon « Installation… » resterait pour toujours.
        struct Ending(Sender<Reply>, Arc<dyn Fn() + Send + Sync>);
        impl Drop for Ending {
            fn drop(&mut self) {
                // L'application a pu se fermer entre-temps.
                let _ = self.0.send(Reply::Finished);
                (self.1)();
            }
        }
        let Some(source) = self.source.clone() else {
            return false;
        };
        let ending = Ending(self.tx.clone(), Arc::clone(&self.wake));
        let run = move || {
            work(source.as_ref(), &|reply| {
                let _ = ending.0.send(reply);
                (ending.1)();
            });
        };
        let thread = thread::Builder::new().name("versions".into());
        // Un fil refusé rend `ending`, qui dit aussitôt « fini ».
        self.threads += 1;
        thread.spawn(run).is_ok()
    }

    /// De temps en temps : relit les versions installées et, une fois par jour, cherche une nouvelle
    /// version. Une recherche qui échoue ne dérange personne : elle sera refaite.
    pub fn look(&mut self, now: Millis) {
        if self.source.is_none() || now < self.next_look {
            return;
        }
        self.next_look = now + LOOK_EVERY;
        self.spawn(move |source, tell| {
            let settings = source.settings();
            let since = settings.last_check_ms.map(|last| now - last);
            // Une horloge reculée ne repousse pas la recherche.
            let due = since.is_none_or(|since| !(0..DAY).contains(&since));
            let wanted = settings.check_updates && due;
            tell(read_installed(source));
            if !wanted {
                return;
            }
            let result = source.published();
            if result.is_ok() {
                // Relus : la personne a pu les changer pendant la recherche.
                let mut settings = source.settings();
                settings.last_check_ms = Some(now);
                let _ = source.save_settings(&settings);
            }
            tell(Reply::Published {
                result,
                daily: true,
            });
        });
    }

    /// Les versions publiées, pour la fenêtre des versions.
    pub fn fetch(&mut self) {
        if self.fetching {
            return;
        }
        self.fetching = self.spawn(|source, tell| {
            tell(read_installed(source));
            tell(Reply::Published {
                result: source.published(),
                daily: false,
            });
        });
    }

    pub fn install(&mut self, version: &Version) {
        let published = self.published.iter().flatten().chain(&self.offer);
        let release = published.into_iter().find(|r| r.version == *version);
        let Some(release) = release.cloned().filter(|_| self.change.is_none()) else {
            return;
        };
        self.make(Change::Install(version.clone()), move |source| {
            source.install(&release)
        });
    }

    pub fn remove(&mut self, version: &Version) {
        if self.change.is_some() || self.is_running(version) {
            return;
        }
        let removed = version.clone();
        self.make(Change::Remove(version.clone()), move |source| {
            source.remove(&removed)?;
            // La plus récente installée prend la place de celle qu'on avait choisie.
            let mut settings = source.settings();
            if settings.default.take_if(|d| *d == removed).is_some() {
                source.save_settings(&settings)?;
            }
            Ok(())
        });
    }

    fn make(
        &mut self,
        change: Change,
        work: impl FnOnce(&dyn VersionSource) -> Result<(), VersionError> + Send + 'static,
    ) {
        let made = change.clone();
        let started = self.spawn(move |source, tell| {
            let result = work(source);
            tell(read_installed(source));
            tell(Reply::Changed(made, result));
        });
        self.change = started.then_some(change);
    }

    /// Change les réglages partagés avec le lanceur. Écrits tout de suite : c'est un petit fichier,
    /// et deux clics de suite doivent s'écrire dans l'ordre.
    fn change_settings(&mut self, change: impl FnOnce(&mut LauncherSettings)) -> Option<Outcome> {
        let source = self.source.as_ref()?;
        let mut settings = source.settings();
        change(&mut settings);
        let saved = source.save_settings(&settings);
        self.settings = settings;
        saved.err().map(Outcome::NotSaved)
    }

    pub fn check_daily(&mut self, on: bool) -> Option<Outcome> {
        self.change_settings(|s| s.check_updates = on)
    }

    /// La version à ouvrir ; `None` : toujours la plus récente.
    pub fn set_default(&mut self, version: Option<Version>) -> Option<Outcome> {
        if version.is_some() {
            // Installée, la nouvelle ne s'ouvrirait pas : ne pas la proposer.
            self.offer = None;
        }
        self.change_settings(|s| s.default = version)
    }

    /// Met l'état à jour avec ce que les fils ont rapporté, et rend ce qu'il faut dire.
    pub fn receive(&mut self) -> Vec<Outcome> {
        let mut outcomes = Vec::new();
        while let Ok(reply) = self.rx.try_recv() {
            match reply {
                Reply::Installed(installed, settings) => {
                    self.installed = installed;
                    self.settings = settings;
                }
                Reply::Published { result, daily } => {
                    self.fetching &= daily;
                    match result {
                        Ok(published) => {
                            if daily {
                                self.offer = self.find_offer(&published);
                            }
                            self.published = Some(published);
                        }
                        Err(error) => {
                            let detail = variant_name(&error);
                            log::warn!("versions publiées illisibles : {detail}");
                            if !daily {
                                outcomes.push(Outcome::NotFetched(error));
                            }
                        }
                    }
                }
                Reply::Changed(change, result) => {
                    self.change = None;
                    if let Err(error) = &result {
                        log::warn!("{} de version : {error}", variant_name(&change));
                    }
                    outcomes.push(self.outcome(change, result));
                }
                Reply::Finished => {
                    self.threads -= 1;
                    if self.threads == 0 {
                        // Un fil mort en route n'a rien dit.
                        self.change = None;
                        self.fetching = false;
                    }
                }
            }
        }
        outcomes
    }

    fn outcome(&mut self, change: Change, result: Result<(), VersionError>) -> Outcome {
        match (change, result) {
            (Change::Install(version), Ok(())) => {
                self.offer.take_if(|o| o.version <= version);
                let next = self.next().as_ref() == Some(&version);
                Outcome::Installed { version, next }
            }
            (Change::Install(version), Err(e)) => Outcome::NotInstalled(version, e),
            (Change::Remove(version), Ok(())) => Outcome::Removed(version),
            (Change::Remove(version), Err(e)) => Outcome::NotRemoved(version, e),
        }
    }

    /// Rien à qui a choisi sa version : la nouvelle ne s'ouvrirait pas.
    fn find_offer(&self, published: &[Release]) -> Option<Release> {
        if self.settings.default.is_some() {
            return None;
        }
        let mut known: Vec<_> = self.installed().cloned().collect();
        known.push(self.running.clone());
        find_update(&known, published).cloned()
    }
}

fn read_installed(source: &dyn VersionSource) -> Reply {
    let installed = source.installed().unwrap_or_default();
    Reply::Installed(installed, source.settings())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::Mutex,
        time::{Duration, Instant},
    };

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    fn release(version: &str) -> Release {
        Release {
            family: ReleaseFamily::App,
            version: v(version),
            prerelease: false,
            page: String::new(),
            assets: Vec::new(),
        }
    }

    struct Fake {
        installed: Mutex<Vec<InstalledVersion>>,
        settings: Mutex<LauncherSettings>,
        published: Vec<Release>,
        checks: Mutex<usize>,
        /// Tout échoue, ou le fil plante.
        broken: bool,
        panics: bool,
    }

    fn fake(installed: &[&str], published: &[&str]) -> Fake {
        let installed = installed.iter().map(|version| InstalledVersion {
            version: v(version),
            format: 2,
        });
        Fake {
            installed: Mutex::new(installed.collect()),
            settings: Mutex::default(),
            published: published.iter().map(|version| release(version)).collect(),
            checks: Mutex::default(),
            broken: false,
            panics: false,
        }
    }

    impl Fake {
        fn attempt(&self) -> Result<(), VersionError> {
            assert!(!self.panics, "plantage voulu par le test");
            match self.broken {
                true => Err(VersionError::Checksum),
                false => Ok(()),
            }
        }
    }

    impl VersionSource for Fake {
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
            *self.checks.lock().unwrap() += 1;
            self.attempt()?;
            Ok(self.published.clone())
        }
        fn install(&self, release: &Release) -> Result<(), VersionError> {
            self.attempt()?;
            let mut installed = self.installed.lock().unwrap();
            installed.push(InstalledVersion {
                version: release.version.clone(),
                format: 2,
            });
            installed.sort_by(|a, b| a.version.cmp(&b.version));
            Ok(())
        }
        fn remove(&self, version: &Version) -> Result<(), VersionError> {
            self.attempt()?;
            let mut installed = self.installed.lock().unwrap();
            installed.retain(|i| i.version != *version);
            Ok(())
        }
    }

    fn versions(fake: &Arc<Fake>, running: &str) -> Versions {
        Versions::new(Some(fake.clone()), running, || {})
    }

    /// Attend la fin des fils et rend ce qu'il y a à dire.
    fn wait(versions: &mut Versions) -> Vec<Outcome> {
        let start = Instant::now();
        let mut outcomes = Vec::new();
        while versions.is_working() {
            assert!(start.elapsed() < Duration::from_secs(10));
            outcomes.append(&mut versions.receive());
            thread::sleep(Duration::from_millis(1));
        }
        outcomes
    }

    fn offered(versions: &Versions) -> Option<String> {
        versions.offer().map(|r| r.version.to_string())
    }

    #[test]
    fn a_new_version_is_looked_for_once_a_day() {
        let fake = Arc::new(fake(&["0.2.0"], &["0.3.0", "0.2.0"]));
        let mut first = versions(&fake, "0.2.0");
        first.look(10 * DAY);
        wait(&mut first);
        assert_eq!(offered(&first).as_deref(), Some("0.3.0"));

        // Rouverte le même jour, elle ne cherche plus ; restée ouverte, elle cherche le lendemain.
        let mut again = versions(&fake, "0.2.0");
        again.look(10 * DAY + 1);
        wait(&mut again);
        assert_eq!((offered(&again), *fake.checks.lock().unwrap()), (None, 1));
        again.look(10 * DAY + 2);
        assert!(!again.is_working(), "pas à chaque image");
        again.look(11 * DAY);
        wait(&mut again);
        assert_eq!(offered(&again).as_deref(), Some("0.3.0"));
        assert_eq!(*fake.checks.lock().unwrap(), 2);
    }

    #[test]
    fn nothing_is_looked_for_without_consent_or_launcher() {
        let fake = Arc::new(fake(&["0.2.0"], &["0.3.0"]));
        fake.settings.lock().unwrap().check_updates = false;
        let mut off = versions(&fake, "0.2.0");
        off.look(DAY);
        wait(&mut off);
        assert_eq!((offered(&off), *fake.checks.lock().unwrap()), (None, 0));

        let mut alone = Versions::new(None, "0.2.0", || {});
        alone.look(DAY);
        alone.fetch();
        assert!(!alone.is_available() && !alone.is_working() && !alone.is_fetching());
    }

    #[test]
    fn a_failed_daily_search_is_silent_and_done_again() {
        let mut broken = fake(&["0.2.0"], &["0.3.0"]);
        broken.broken = true;
        let fake = Arc::new(broken);
        let mut versions = versions(&fake, "0.2.0");
        versions.look(DAY);
        assert!(wait(&mut versions).is_empty());
        assert_eq!(fake.settings().last_check_ms, None);
        versions.look(DAY + LOOK_EVERY);
        wait(&mut versions);
        assert_eq!(*fake.checks.lock().unwrap(), 2);
        // Demandée par la personne, elle dit pourquoi.
        versions.fetch();
        let outcomes = wait(&mut versions);
        assert!(matches!(outcomes[..], [Outcome::NotFetched(_)]));
        assert!(!versions.is_fetching());
    }

    #[test]
    fn the_offer_goes_away_once_installed() {
        let fake = Arc::new(fake(&["0.2.0"], &["0.3.0"]));
        let mut versions = versions(&fake, "0.2.0");
        versions.look(DAY);
        wait(&mut versions);
        versions.install(&v("0.3.0"));
        assert_eq!(versions.change(), Some(&Change::Install(v("0.3.0"))));
        let outcomes = wait(&mut versions);
        assert!(matches!(
            outcomes[..],
            [Outcome::Installed { next: true, .. }]
        ));
        assert_eq!((versions.change(), offered(&versions)), (None, None));
        assert_eq!(versions.next(), Some(v("0.3.0")));
        assert_eq!(versions.installable().unwrap().len(), 0);
    }

    #[test]
    fn who_chose_a_version_keeps_it_and_is_offered_nothing() {
        let fake = Arc::new(fake(&["0.2.0", "0.3.0"], &["0.4.0"]));
        let mut versions = versions(&fake, "0.3.0");
        versions.look(DAY);
        wait(&mut versions);
        assert!(versions.set_default(Some(v("0.2.0"))).is_none());
        assert_eq!(offered(&versions), None);
        assert_eq!(fake.settings().last_check_ms, Some(DAY), "rien n'est perdu");
        versions.look(3 * DAY);
        wait(&mut versions);
        assert_eq!(offered(&versions), None);

        versions.install(&v("0.4.0"));
        let outcomes = wait(&mut versions);
        assert!(matches!(
            outcomes[..],
            [Outcome::Installed { next: false, .. }]
        ));
        assert_eq!(versions.next(), Some(v("0.2.0")));

        // Celle qu'on avait choisie disparaît : la plus récente prend sa place.
        versions.remove(&v("0.2.0"));
        let outcomes = wait(&mut versions);
        assert!(matches!(outcomes[..], [Outcome::Removed(_)]));
        assert_eq!(versions.default(), None);
        assert_eq!(versions.next(), Some(v("0.4.0")));
    }

    #[test]
    fn the_running_version_cannot_be_removed() {
        let fake = Arc::new(fake(&["0.2.0"], &[]));
        let mut versions = versions(&fake, "0.2.0");
        versions.remove(&v("0.2.0"));
        assert!(!versions.is_working());
    }

    #[test]
    fn a_failed_or_crashed_installation_does_not_stay_in_progress() {
        for panics in [false, true] {
            let fake = Arc::new(fake(&["0.2.0"], &["0.3.0"]));
            let mut ready = versions(&fake, "0.2.0");
            ready.look(DAY);
            wait(&mut ready);
            let mut broken = self::fake(&["0.2.0"], &["0.3.0"]);
            (broken.broken, broken.panics) = (true, panics);
            ready.source = Some(Arc::new(broken));
            ready.install(&v("0.3.0"));
            let outcomes = wait(&mut ready);
            assert_eq!(outcomes.len(), usize::from(!panics));
            assert_eq!(ready.change(), None);
            assert_eq!(
                offered(&ready).as_deref(),
                Some("0.3.0"),
                "on peut réessayer"
            );
        }
    }

    #[test]
    fn every_outcome_is_told_in_every_language() {
        let outcomes = [
            Outcome::Installed {
                version: v("0.3.0"),
                next: true,
            },
            Outcome::Installed {
                version: v("0.3.0"),
                next: false,
            },
            Outcome::Removed(v("0.3.0")),
            Outcome::NotInstalled(v("0.3.0"), VersionError::Checksum),
            Outcome::NotRemoved(v("0.3.0"), VersionError::Checksum),
            Outcome::NotFetched(VersionError::Checksum),
            Outcome::NotSaved(VersionError::Checksum),
        ];
        for lang in Lang::ALL {
            for outcome in &outcomes {
                let text = outcome.text(lang);
                assert!(!text.contains(['{', '_']), "{lang:?} : {text}");
                assert_eq!(text.contains("SHA-256"), outcome.is_error(), "{text}");
            }
        }
    }
}
