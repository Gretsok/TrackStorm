//! `trackstorm-launcher` : lister, installer, retirer les versions, choisir celle par défaut,
//! mettre le lanceur à jour.

use crate::{
    VERSION, describe_failed_check, describe_failed_install, describe_failed_update,
    describe_invalid_version, find_release, update,
};
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;
use trackstorm_i18n::Lang;
use trackstorm_versions::{
    ArchiveKind, CHECKSUMS, InstallFolder, Manifest, Origin, Platform, ReleaseClient,
    ReleaseFamily, SIGNATURE, Version, VersionError, WantedVersion, expected_sha256,
    matches_sha256, origin,
};

/// Option d'`install-file` : installer quand même ce que rien ne permet de vérifier.
const UNVERIFIED: &str = "--unverified";

/// Ce que désigne `install` : `latest`, ou une version exacte.
pub fn parse_wanted_version(text: &str) -> Option<WantedVersion> {
    if text == "latest" {
        return Some(WantedVersion::Any);
    }
    Version::parse(text).ok().map(WantedVersion::Exact)
}

/// Exécute la commande ; les échecs sont écrits sur la sortie d'erreur, dans la langue `lang`.
pub fn run_command(home: &InstallFolder, lang: Lang, args: Vec<OsString>) -> ExitCode {
    let args: Vec<String> = args
        .into_iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match words.as_slice() {
        [] | ["help" | "--help" | "-h"] => {
            println!("{}", lang.tr("launcher.usage"));
            Ok(())
        }
        ["--version" | "version"] => {
            println!("trackstorm-launcher {VERSION}");
            Ok(())
        }
        ["list"] => list_installed(home, lang),
        ["available"] => list_available(lang),
        ["install", spec] => install_published(home, lang, spec),
        ["install-file", path] => install_archive_file(home, lang, Path::new(path), false),
        ["install-file", UNVERIFIED, path] | ["install-file", path, UNVERIFIED] => {
            install_archive_file(home, lang, Path::new(path), true)
        }
        ["uninstall", version] => uninstall(home, lang, version),
        ["default", version] => set_default(home, lang, version),
        ["self-update"] => self_update(lang),
        _ => Err(lang.tr("launcher.usage").to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn list_installed(home: &InstallFolder, lang: Lang) -> Result<(), String> {
    let installed = home.installed_versions().map_err(|e| e.describe(lang))?;
    if installed.is_empty() {
        println!("{}", lang.tr("launcher.installed_none"));
    }
    let default = home.settings().default;
    for i in installed {
        let marker = match default.as_ref() == Some(&i.version) {
            true => lang.tr("launcher.default_marker"),
            false => "",
        };
        println!(
            "{}",
            lang.tr_with(
                "launcher.installed_line",
                &[
                    ("version", &i.version.to_string()),
                    ("format", &i.format.to_string()),
                    ("default", marker),
                ],
            )
        );
    }
    Ok(())
}

fn list_available(lang: Lang) -> Result<(), String> {
    let releases = ReleaseClient::new()
        .fetch_releases()
        .map_err(|e| describe_failed_check(lang, &e))?;
    let mut releases = releases
        .iter()
        .filter(|r| r.family == ReleaseFamily::App)
        .peekable();
    if releases.peek().is_none() {
        println!("{}", lang.tr("launcher.no_release"));
    }
    for r in releases {
        let kind = match r.is_stable() {
            true => "",
            false => lang.tr("launcher.prerelease_marker"),
        };
        println!("{}{kind}", r.version);
    }
    Ok(())
}

fn parse_version(lang: Lang, text: &str) -> Result<Version, String> {
    Version::parse(text).map_err(|_| describe_invalid_version(lang, text))
}

fn print_installed(lang: Lang, manifest: &Manifest) {
    let version = manifest.version.to_string();
    println!(
        "{}",
        lang.tr_with("launcher.installed_ok", &[("version", &version)])
    );
}

fn install_published(home: &InstallFolder, lang: Lang, text: &str) -> Result<(), String> {
    let no_release = || lang.tr("launcher.no_release").to_owned();
    let wanted = parse_wanted_version(text).ok_or_else(|| describe_invalid_version(lang, text))?;
    let platform = Platform::current().ok_or_else(no_release)?;
    let client = ReleaseClient::new();
    let releases = client
        .fetch_releases()
        .map_err(|e| describe_failed_check(lang, &e))?;
    let release = find_release(&releases, &wanted).ok_or_else(no_release)?;
    let manifest = client
        .install(home, release, platform)
        .map_err(|e| describe_failed_install(lang, &release.version, &e))?;
    print_installed(lang, &manifest);
    Ok(())
}

/// Le genre d'archive, d'après son nom.
pub fn archive_kind_from_name(path: &Path) -> Option<ArchiveKind> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    if name.ends_with(".zip") {
        Some(ArchiveKind::Zip)
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        Some(ArchiveKind::TarGz)
    } else {
        None
    }
}

/// Contrôle une archive par les fichiers posés à côté d'elle. Rend la version qu'elle doit
/// contenir, si elle est connue ; une archive que rien ne permet de vérifier n'est acceptée que
/// si `unverified` le demande, une archive **fausse** jamais.
fn check_file(path: &Path, bytes: &[u8], unverified: bool) -> Result<Option<Version>, FileError> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let beside = |name: &str| std::fs::read_to_string(path.with_file_name(name)).ok();
    let unchecked = || match unverified {
        true => Ok(None),
        false => Err(FileError::Unverified),
    };
    let Some(sums) = beside(CHECKSUMS) else {
        return unchecked();
    };
    let Some(expected) = expected_sha256(&sums, name) else {
        return unchecked();
    };
    if !matches_sha256(bytes, &expected) {
        return Err(FileError::Wrong(VersionError::Checksum));
    }
    let signature = beside(SIGNATURE);
    match origin(&sums, signature.as_deref()) {
        Ok(Origin::Known(ReleaseFamily::App, version)) => Ok(Some(version)),
        Ok(Origin::Known(ReleaseFamily::Launcher, _)) => {
            Err(FileError::Wrong(VersionError::Signature))
        }
        Ok(Origin::Unknown) => Ok(None),
        Err(_) if signature.is_none() => unchecked(),
        Err(e) => Err(FileError::Wrong(e)),
    }
}

#[derive(Debug)]
enum FileError {
    /// Rien ne permet de vérifier l'archive.
    Unverified,
    /// L'archive n'est pas celle qui a été publiée.
    Wrong(VersionError),
}

/// Installe une archive téléchargée à la main (sans réseau), contrôlée par [`check_file`].
fn install_archive_file(
    home: &InstallFolder,
    lang: Lang,
    path: &Path,
    unverified: bool,
) -> Result<(), String> {
    let shown = path.display().to_string();
    let kind = archive_kind_from_name(path)
        .ok_or_else(|| lang.tr_with("launcher.not_an_archive", &[("path", &shown)]))?;
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let failed = |e: VersionError| {
        lang.tr_with(
            "launcher.install_file_failed",
            &[("path", &shown), ("reason", &e.describe(lang))],
        )
    };
    let expected = check_file(path, &bytes, unverified).map_err(|e| match e {
        FileError::Unverified => lang.tr_with("launcher.unverified", &[("path", &shown)]),
        FileError::Wrong(e) => failed(e),
    })?;
    let manifest = home
        .install_archive(&bytes, kind, expected.as_ref())
        .map_err(failed)?;
    print_installed(lang, &manifest);
    Ok(())
}

/// La version que désigne `text`, à condition qu'elle soit installée.
fn find_installed(home: &InstallFolder, lang: Lang, text: &str) -> Result<Version, String> {
    let version = parse_version(lang, text)?;
    let installed = home.installed_versions().map_err(|e| e.describe(lang))?;
    match installed.iter().any(|i| i.version == version) {
        true => Ok(version),
        false => Err(lang.tr_with("launcher.not_installed", &[("version", text)])),
    }
}

fn uninstall(home: &InstallFolder, lang: Lang, text: &str) -> Result<(), String> {
    let version = find_installed(home, lang, text)?;
    home.uninstall(&version).map_err(|e| {
        let reason = e.describe(lang);
        lang.tr_with(
            "versions.remove_failed",
            &[("version", text), ("reason", &reason)],
        )
    })?;
    let mut settings = home.settings();
    if settings.default.as_ref() == Some(&version) {
        settings.default = None;
        home.save_settings(&settings)
            .map_err(|e| e.describe(lang))?;
    }
    println!(
        "{}",
        lang.tr_with("launcher.uninstalled", &[("version", text)])
    );
    Ok(())
}

fn set_default(home: &InstallFolder, lang: Lang, text: &str) -> Result<(), String> {
    let mut settings = home.settings();
    if text == "none" {
        settings.default = None;
    } else {
        settings.default = Some(find_installed(home, lang, text)?);
    }
    home.save_settings(&settings)
        .map_err(|e| e.describe(lang))?;
    let message = match &settings.default {
        Some(v) => lang.tr_with("launcher.default_set", &[("version", &v.to_string())]),
        None => lang.tr("launcher.default_cleared").to_owned(),
    };
    println!("{message}");
    Ok(())
}

fn self_update(lang: Lang) -> Result<(), String> {
    let message = match update::self_update().map_err(|e| describe_failed_update(lang, &e))? {
        Some(version) => lang.tr_with("launcher.updated", &[("version", &version.to_string())]),
        None => lang.tr_with("launcher.up_to_date", &[("version", VERSION)]),
    };
    println!("{message}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_that_is_not_there_is_said_so() {
        let dir = tempfile::tempdir().unwrap();
        let home = InstallFolder::new(dir.path());
        let absent = Err("TrackStorm 0.2.0 is not installed.".to_owned());
        assert_eq!(uninstall(&home, Lang::En, "0.2.0"), absent);
        assert_eq!(set_default(&home, Lang::En, "0.2.0"), absent);
        assert_eq!(home.settings().default, None);
    }

    #[test]
    fn a_local_archive_needs_its_checksums_or_an_explicit_yes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("TrackStorm-linux-x86_64.tar.gz");
        let check = |yes| check_file(&path, b"abc", yes);
        assert!(matches!(check(false), Err(FileError::Unverified)));
        assert!(matches!(check(true), Ok(None)));

        // Des sommes qui ne parlent pas de cette archive ne la vérifient pas.
        let sums = dir.path().join(CHECKSUMS);
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        std::fs::write(&sums, format!("{abc}  autre.zip\n")).unwrap();
        assert!(matches!(check(false), Err(FileError::Unverified)));

        // Une archive fausse est refusée, même avec l'option.
        let wrong = "0".repeat(64);
        std::fs::write(&sums, format!("{wrong}  TrackStorm-linux-x86_64.tar.gz\n")).unwrap();
        for yes in [false, true] {
            assert!(matches!(
                check(yes),
                Err(FileError::Wrong(VersionError::Checksum))
            ));
        }
    }
}
