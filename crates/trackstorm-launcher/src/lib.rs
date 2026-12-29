//! Le lanceur : un petit programme sans fenêtre qui, à chaque démarrage, choisit la version
//! installée de TrackStorm qui convient au projet, puis la démarre. Conception :
//! `docs/lanceur.md`.
//!
//! Le même programme porte plusieurs noms, à la façon de `rustup` : `trackstorm` démarre
//! l'application, `trackstorm-cli` la CLI, `trackstorm-mcp` le serveur MCP, et `trackstorm-launcher`
//! gère les versions installées.

mod update;
mod version_manager;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use trackstorm_i18n::Lang;
use trackstorm_store::{Location, PASSWORD_VARIABLE, Store};
use trackstorm_versions::{
    InstallFolder, Platform, Release, ReleaseClient, ReleaseFamily, Version, VersionChoice,
    VersionError, VersionRequest, WantedVersion, choose_version,
};

/// Version du lanceur lui-même (famille `launcher-v…`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Demande une version précise, comme `+0.3.2` en premier argument.
pub const VERSION_VARIABLE: &str = "TRACKSTORM_VERSION";
/// Le projet de la CLI quand aucune option ne le donne.
const PROJECT_VARIABLE: &str = "TRACKSTORM_PROJECT";
pub use trackstorm_versions::LAUNCHER_FOLDER_VARIABLE;
/// Code de sortie quand la version voulue n'est pas installée (CLI et serveur MCP).
const EXIT_VERSION_MISSING: u8 = 3;

/// Ce que démarre le lanceur, selon le nom sous lequel on l'appelle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    App,
    Cli,
    Mcp,
    /// `trackstorm-launcher` : gestion des versions.
    VersionManager,
}

impl Tool {
    /// Depuis le nom de l'exécutable, sans extension ni casse (Windows).
    pub fn from_executable_name(stem: &str) -> Self {
        match stem.to_ascii_lowercase().as_str() {
            "trackstorm" => Self::App,
            "trackstorm-cli" => Self::Cli,
            "trackstorm-mcp" => Self::Mcp,
            _ => Self::VersionManager,
        }
    }

    /// Nom du binaire dans le dossier d'une version.
    pub fn binary(self) -> Option<String> {
        let name = match self {
            Self::App => "trackstorm",
            Self::Cli => "trackstorm-cli",
            Self::Mcp => "trackstorm-mcp",
            Self::VersionManager => return None,
        };
        Some(format!("{name}{}", std::env::consts::EXE_SUFFIX))
    }

    /// L'application a une fenêtre pour poser ses questions ; la CLI et le serveur MCP n'ont que
    /// leur sortie d'erreur.
    fn has_window(self) -> bool {
        self == Self::App
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidVersion(pub String);

/// Sépare un `+0.3.2` de tête des arguments à transmettre. Sans lui, `env_version` (la variable
/// `TRACKSTORM_VERSION`) en tient lieu.
pub fn split_explicit_version(
    mut args: Vec<OsString>,
    env_version: Option<String>,
) -> Result<(Option<Version>, Vec<OsString>), InvalidVersion> {
    let parse = |text: &str| Version::parse(text).map_err(|_| InvalidVersion(text.to_owned()));
    let head = args
        .first()
        .and_then(|a| a.to_str())
        .and_then(|a| a.strip_prefix('+'));
    if let Some(text) = head {
        let version = parse(text)?;
        args.remove(0);
        return Ok((Some(version), args));
    }
    let version = env_version
        .filter(|v| !v.is_empty())
        .map(|v| parse(&v))
        .transpose()?;
    Ok((version, args))
}

/// Le format le plus récent parmi les projets que désignent les arguments : fichiers, ou adresses
/// PostgreSQL. `project` est celui de la variable [`PROJECT_VARIABLE`]. Les autres arguments (commande,
/// options) et les projets illisibles ne comptent pas : la version démarrée dira elle-même ce qui ne
/// va pas.
pub fn find_project_format(
    args: &[OsString],
    project: Option<&str>,
    password: Option<&str>,
) -> Option<i64> {
    let read = |arg: &str| {
        let location = Location::from_argument(arg, password).ok()?;
        Store::read_format(&location).ok()
    };
    // Tous à la fois : une base injoignable fait attendre plusieurs secondes.
    std::thread::scope(|scope| {
        let args = args.iter().filter_map(|a| a.to_str()).chain(project);
        // `--project=chemin` : seul le chemin compte.
        let args = args.map(|arg| match arg.split_once('=') {
            Some((option, value)) if option.starts_with("--") => value,
            _ => arg,
        });
        let reading: Vec<_> = args.map(|arg| scope.spawn(move || read(arg))).collect();
        let formats = reading.into_iter().filter_map(|r| r.join().ok().flatten());
        formats.max()
    })
}

/// La version publiée qui comblerait un manque : celle qu'on a nommée, ou la dernière version stable.
pub fn find_release<'a>(releases: &'a [Release], wanted: &WantedVersion) -> Option<&'a Release> {
    let is_app = |r: &Release| r.family == ReleaseFamily::App;
    match wanted {
        WantedVersion::Exact(v) => releases.iter().find(|r| is_app(r) && &r.version == v),
        // Le format des versions publiées n'est connu qu'une fois installées : la plus récente
        // écrit le plus récent.
        WantedVersion::Format(_) | WantedVersion::Any => Release::latest_stable(releases, is_app),
    }
}

/// Le manque, dit à la personne.
fn describe_missing(lang: Lang, wanted: &WantedVersion) -> String {
    match wanted {
        WantedVersion::Exact(v) => {
            lang.tr_with("launcher.missing_exact", &[("version", &v.to_string())])
        }
        WantedVersion::Format(_) => lang.tr("launcher.missing_format").to_owned(),
        WantedVersion::Any => lang.tr("launcher.missing_any").to_owned(),
    }
}

/// Ce qu'on peut taper après `install` pour combler le manque ; l'inverse de
/// [`version_manager::parse_wanted_version`].
fn to_install_argument(wanted: &WantedVersion) -> String {
    match wanted {
        WantedVersion::Exact(v) => v.to_string(),
        WantedVersion::Format(_) | WantedVersion::Any => "latest".to_owned(),
    }
}

fn describe_failed_check(lang: Lang, e: &VersionError) -> String {
    lang.tr_with("launcher.check_failed", &[("reason", &e.describe(lang))])
}

fn describe_failed_install(lang: Lang, version: &Version, e: &VersionError) -> String {
    lang.tr_with(
        "launcher.install_failed",
        &[
            ("version", &version.to_string()),
            ("reason", &e.describe(lang)),
        ],
    )
}

fn describe_failed_update(lang: Lang, e: &VersionError) -> String {
    lang.tr_with("launcher.update_failed", &[("reason", &e.describe(lang))])
}

fn describe_invalid_version(lang: Lang, text: &str) -> String {
    lang.tr_with("launcher.invalid_version", &[("version", text)])
}

/// Le lanceur tel qu'il tourne : où sont les versions, dans quelle langue parler.
struct Launcher {
    home: InstallFolder,
    lang: Lang,
    tool: Tool,
}

impl Launcher {
    fn show_error(&self, text: &str) {
        if self.tool.has_window() {
            rfd::MessageDialog::new()
                .set_title("TrackStorm")
                .set_description(text)
                .set_level(rfd::MessageLevel::Error)
                .show();
        } else {
            eprintln!("{text}");
        }
    }

    fn ask_yes_no(&self, question: &str) -> bool {
        rfd::MessageDialog::new()
            .set_title("TrackStorm")
            .set_description(question)
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            == rfd::MessageDialogResult::Yes
    }

    /// Application seulement : propose d'installer ce qui manque, et l'installe. `Ok(false)` si
    /// la personne refuse ; l'erreur est le message à lui montrer.
    fn offer_install(&self, wanted: &WantedVersion) -> Result<bool, String> {
        let lang = self.lang;
        let no_release = || lang.tr("launcher.no_release").to_owned();
        let platform = Platform::current().ok_or_else(no_release)?;
        let client = ReleaseClient::new();
        let releases = client
            .fetch_releases()
            .map_err(|e| describe_failed_check(lang, &e))?;
        let release = find_release(&releases, wanted).ok_or_else(no_release)?;
        let version = &release.version;
        let question = format!(
            "{}\n\n{}",
            describe_missing(lang, wanted),
            lang.tr_with(
                "launcher.install_question",
                &[("version", &version.to_string())]
            )
        );
        if !self.ask_yes_no(&question) {
            return Ok(false);
        }
        client
            .install(&self.home, release, platform)
            .map_err(|e| describe_failed_install(lang, version, &e))?;
        Ok(true)
    }

    /// Choisit, installe au besoin, puis démarre. Rend le code de sortie de la version démarrée.
    fn choose_and_start(&self, args: Vec<OsString>) -> ExitCode {
        let explicit = std::env::var(VERSION_VARIABLE).ok();
        let (explicit, args) = match split_explicit_version(args, explicit) {
            Ok(split) => split,
            Err(InvalidVersion(text)) => {
                self.show_error(&describe_invalid_version(self.lang, &text));
                return ExitCode::from(2);
            }
        };
        let password = std::env::var(PASSWORD_VARIABLE).ok();
        // Seule la CLI lit cette variable.
        let project = std::env::var(PROJECT_VARIABLE).ok();
        let project = project.filter(|_| self.tool == Tool::Cli);
        let request = VersionRequest {
            // Une version nommée démarre, quel que soit le projet.
            format: match explicit {
                Some(_) => None,
                None => find_project_format(&args, project.as_deref(), password.as_deref()),
            },
            explicit,
            default: self.home.settings().default,
        };
        // Une seule proposition : si la version installée ne convient toujours pas, on le dit.
        let mut can_offer = self.tool.has_window();
        loop {
            let installed_versions = match self.home.installed_versions() {
                Ok(installed_versions) => installed_versions,
                Err(e) => {
                    self.show_error(&e.describe(self.lang));
                    return ExitCode::FAILURE;
                }
            };
            let wanted = match choose_version(&installed_versions, &request) {
                VersionChoice::Use(version) => return self.start_version(&version, args),
                VersionChoice::Missing(wanted) => wanted,
            };
            if can_offer {
                can_offer = false;
                match self.offer_install(&wanted) {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(message) => self.show_error(&message),
                }
            } else {
                let hint = self.lang.tr_with(
                    "launcher.install_hint",
                    &[("version", &to_install_argument(&wanted))],
                );
                self.show_error(&format!("{}\n{hint}", describe_missing(self.lang, &wanted)));
            }
            return ExitCode::from(EXIT_VERSION_MISSING);
        }
    }

    fn start_version(&self, version: &Version, args: Vec<OsString>) -> ExitCode {
        let Some(binary) = self.tool.binary() else {
            return ExitCode::FAILURE;
        };
        let shown = version.to_string();
        let start = || -> Result<ExitCode, String> {
            let manifest = self.home.manifest(version);
            let needed = manifest.map_err(|e| e.describe(self.lang))?.min_launcher;
            // Une version plus récente que ce lanceur peut attendre de lui ce qu'il ne sait pas
            // faire.
            if !is_launcher_recent_enough(&needed) {
                return Ok(self.update_launcher_first(version, &needed, &args));
            }
            let mut command = Command::new(self.home.version_dir(version).join(binary));
            command.args(&args);
            if let Some(dir) = launcher_dir() {
                command.env(LAUNCHER_FOLDER_VARIABLE, dir);
            }
            hand_over_to(command).map_err(|e| e.to_string())
        };
        start().unwrap_or_else(|reason| {
            self.show_error(&self.lang.tr_with(
                "launcher.start_failed",
                &[("version", &shown), ("reason", &reason)],
            ));
            ExitCode::FAILURE
        })
    }

    /// `version` demande un lanceur plus récent. L'application propose de le mettre à jour, puis
    /// laisse le nouveau la démarrer ; la CLI et le serveur MCP disent quoi taper.
    fn update_launcher_first(
        &self,
        version: &Version,
        needed: &Version,
        args: &[OsString],
    ) -> ExitCode {
        let too_old = self.lang.tr_with(
            "launcher.too_old",
            &[
                ("version", &version.to_string()),
                ("needed", &needed.to_string()),
                ("current", VERSION),
            ],
        );
        if !self.tool.has_window() {
            self.show_error(&format!(
                "{too_old}\n{}",
                self.lang.tr("launcher.update_hint")
            ));
            return ExitCode::FAILURE;
        }
        let question = format!("{too_old}\n\n{}", self.lang.tr("launcher.update_question"));
        if !self.ask_yes_no(&question) {
            return ExitCode::FAILURE;
        }
        // Lu avant la mise à jour : sous Linux, ce serait ensuite le nom de l'ancien fichier.
        let own_path = std::env::current_exe();
        let updated = update::self_update().map_err(|e| describe_failed_update(self.lang, &e));
        let result = updated.and_then(|updated| match updated {
            // Rien de plus récent n'est publié.
            None => Err(too_old),
            Some(_) => {
                let mut command = Command::new(own_path.map_err(|e| e.to_string())?);
                command.arg(format!("+{version}")).args(args);
                hand_over_to(command).map_err(|e| e.to_string())
            }
        });
        result.unwrap_or_else(|message| {
            self.show_error(&message);
            ExitCode::FAILURE
        })
    }
}

/// Ce lanceur est-il au moins de la version `needed` ?
pub fn is_launcher_recent_enough(needed: &Version) -> bool {
    Version::parse(VERSION).is_ok_and(|own| own >= *needed)
}

/// Dossier du lanceur en cours d'exécution.
fn launcher_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(Path::to_path_buf)
}

/// Unix : le lanceur cède sa place à la version démarrée (même processus, mêmes flux).
#[cfg(unix)]
fn hand_over_to(mut command: Command) -> std::io::Result<ExitCode> {
    use std::os::unix::process::CommandExt;
    // `exec` ne revient qu'en cas d'échec.
    Err(command.exec())
}

/// Windows : pas de remplacement de processus ; l'enfant hérite des flux (le serveur MCP parle
/// par stdio) et son code de sortie devient le nôtre.
#[cfg(not(unix))]
fn hand_over_to(mut command: Command) -> std::io::Result<ExitCode> {
    let status = command.status()?;
    let code = status.code().unwrap_or(1);
    Ok(ExitCode::from(u8::try_from(code & 0xff).unwrap_or(1)))
}

fn detect_system_lang() -> Lang {
    sys_locale::get_locales()
        .find_map(|locale| Lang::from_locale(&locale))
        .unwrap_or(Lang::En)
}

/// Point d'entrée des deux exécutables.
pub fn main() -> ExitCode {
    let mut args = std::env::args_os();
    let exe = args.next().map(PathBuf::from);
    let stem = std::env::current_exe()
        .ok()
        .or(exe)
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let tool = Tool::from_executable_name(&stem);
    let lang = detect_system_lang();
    update::remove_old_files();
    let home = match InstallFolder::from_env() {
        Ok(home) => home,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let launcher = Launcher { home, lang, tool };
    let args: Vec<OsString> = args.collect();
    match tool {
        Tool::VersionManager => version_manager::run_command(&launcher.home, lang, args),
        _ => launcher.choose_and_start(args),
    }
}

#[cfg(test)]
mod tests;
