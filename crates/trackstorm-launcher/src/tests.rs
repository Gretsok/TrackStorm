use super::*;
use crate::update::{remove_old_files_in, replace_files};
use crate::version_manager::parse_wanted_version;
use std::fs;

fn v(s: &str) -> Version {
    Version::parse(s).unwrap()
}

fn os(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

#[test]
fn the_name_says_what_to_start() {
    assert_eq!(Tool::from_executable_name("trackstorm"), Tool::App);
    assert_eq!(Tool::from_executable_name("TrackStorm"), Tool::App);
    assert_eq!(Tool::from_executable_name("trackstorm-cli"), Tool::Cli);
    assert_eq!(Tool::from_executable_name("TRACKSTORM-MCP"), Tool::Mcp);
    assert_eq!(
        Tool::from_executable_name("trackstorm-launcher"),
        Tool::VersionManager
    );
    assert_eq!(
        Tool::from_executable_name("trackstorm-launcher-gui"),
        Tool::VersionManager
    );
    assert_eq!(Tool::VersionManager.binary(), None);
    let cli = Tool::Cli.binary().unwrap();
    assert!(cli.starts_with("trackstorm-cli"));
}

#[test]
fn a_leading_plus_names_the_version() {
    let (version, rest) = split_explicit_version(os(&["+0.3.2", "p.trackstorm"]), None).unwrap();
    assert_eq!(version, Some(v("0.3.2")));
    assert_eq!(rest, os(&["p.trackstorm"]));
    // La variable n'est lue qu'en l'absence de `+…`.
    let (version, rest) =
        split_explicit_version(os(&["p.trackstorm"]), Some("0.5.0".into())).unwrap();
    assert_eq!(version, Some(v("0.5.0")));
    assert_eq!(rest, os(&["p.trackstorm"]));
    let (version, _) = split_explicit_version(os(&["+1.0.0"]), Some("0.5.0".into())).unwrap();
    assert_eq!(version, Some(v("1.0.0")));
    assert_eq!(
        split_explicit_version(os(&[]), Some(String::new()))
            .unwrap()
            .0,
        None
    );
    assert_eq!(
        split_explicit_version(os(&["+0.3"]), None),
        Err(InvalidVersion("0.3".into()))
    );
    assert!(split_explicit_version(os(&[]), Some("abc".into())).is_err());
}

#[test]
fn the_most_recent_project_among_the_arguments_decides() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p.trackstorm");
    let location = Location::Sqlite(path.clone());
    drop(Store::create(&location, "Projet", "PRO", "", "Léa").unwrap());
    let old = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../trackstorm-store/tests/data/format-1.trackstorm"
    );
    // Un fichier qui n'est pas un projet est ignoré.
    let other = dir.path().join("sortie.md");
    fs::write(&other, "x").unwrap();
    let mut args = os(&["export", "--user", "Léa", old]);
    args.push(other.into_os_string());
    assert_eq!(find_project_format(&args, None, None), Some(1));
    args.push(path.into_os_string());
    let newest = Some(trackstorm_store::FORMAT);
    assert_eq!(find_project_format(&args, None, None), newest);
    args.reverse();
    assert_eq!(find_project_format(&args, None, None), newest);
}

/// Les deux autres façons de donner son projet à la CLI.
#[test]
fn a_project_glued_to_its_option_or_in_the_variable_counts_too() {
    let old = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../trackstorm-store/tests/data/format-1.trackstorm"
    );
    let args = os(&[&format!("--project={old}"), "status"]);
    assert_eq!(find_project_format(&args, None, None), Some(1));
    let args = os(&["status"]);
    assert_eq!(find_project_format(&args, None, None), None);
    assert_eq!(find_project_format(&args, Some(old), None), Some(1));
}

#[test]
fn an_unreadable_project_is_left_to_the_started_version() {
    let args = os(&["--help", "absent.trackstorm", "postgres://u@[::1]:1/d"]);
    assert_eq!(find_project_format(&args, None, None), None);
}

fn release(family: ReleaseFamily, version: &str) -> Release {
    Release {
        family,
        version: v(version),
        prerelease: !v(version).pre.is_empty(),
        page: String::new(),
        assets: Vec::new(),
    }
}

#[test]
fn picks_the_release_that_fills_the_gap() {
    let releases = vec![
        release(ReleaseFamily::Launcher, "9.0.0"),
        release(ReleaseFamily::App, "0.4.0-beta.1"),
        release(ReleaseFamily::App, "0.3.4"),
        release(ReleaseFamily::App, "0.3.3"),
        release(ReleaseFamily::App, "0.2.0"),
    ];
    let pick = |need| find_release(&releases, &need).map(|r| r.version.to_string());
    assert_eq!(
        pick(WantedVersion::Exact(v("0.3.3"))).as_deref(),
        Some("0.3.3")
    );
    assert_eq!(
        pick(WantedVersion::Exact(v("0.4.0-beta.1"))).as_deref(),
        Some("0.4.0-beta.1")
    );
    assert_eq!(
        pick(WantedVersion::Exact(v("9.0.0"))),
        None,
        "le lanceur n'est pas l'application"
    );
    assert_eq!(pick(WantedVersion::Any).as_deref(), Some("0.3.4"));
    assert_eq!(pick(WantedVersion::Format(9)).as_deref(), Some("0.3.4"));
}

#[test]
fn install_accepts_latest_or_a_version() {
    assert_eq!(parse_wanted_version("latest"), Some(WantedVersion::Any));
    assert_eq!(
        parse_wanted_version("0.3.2"),
        Some(WantedVersion::Exact(v("0.3.2")))
    );
    assert_eq!(parse_wanted_version("0.3"), None);
    assert_eq!(parse_wanted_version("dernière"), None);
}

#[test]
fn replacing_files_keeps_the_old_ones_aside() {
    let dir = tempfile::tempdir().unwrap();
    let new = dir.path().join("nouveau");
    let here = dir.path().join("ici");
    fs::create_dir_all(&new).unwrap();
    fs::create_dir_all(&here).unwrap();
    fs::write(new.join("trackstorm"), "2").unwrap();
    fs::write(new.join("trackstorm-cli"), "2").unwrap();
    fs::write(here.join("trackstorm"), "1").unwrap();
    replace_files(&new, &here).unwrap();
    assert_eq!(fs::read_to_string(here.join("trackstorm")).unwrap(), "2");
    assert_eq!(
        fs::read_to_string(here.join("trackstorm-cli")).unwrap(),
        "2"
    );
    assert_eq!(
        fs::read_to_string(here.join("trackstorm.old")).unwrap(),
        "1"
    );
    fs::write(here.join("autre.old"), "x").unwrap();
    remove_old_files_in(&here);
    assert!(!here.join("trackstorm.old").exists());
    assert!(here.join("autre.old").exists(), "seulement les nôtres");
}

#[test]
fn archives_are_known_by_their_name() {
    use crate::version_manager::archive_kind_from_name;
    use std::path::Path;
    use trackstorm_versions::ArchiveKind;
    assert_eq!(
        archive_kind_from_name(Path::new("a/TrackStorm-windows-x86_64.zip")),
        Some(ArchiveKind::Zip)
    );
    assert_eq!(
        archive_kind_from_name(Path::new("TrackStorm-linux-x86_64.TAR.GZ")),
        Some(ArchiveKind::TarGz)
    );
    assert_eq!(archive_kind_from_name(Path::new("notes.txt")), None);
}

#[test]
fn a_version_may_ask_for_a_newer_launcher() {
    assert!(is_launcher_recent_enough(&v("0.0.1")));
    assert!(is_launcher_recent_enough(&Version::parse(VERSION).unwrap()));
    assert!(!is_launcher_recent_enough(&v("999.0.0")));
}
