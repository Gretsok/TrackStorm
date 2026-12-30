//! Fichiers qui ne sont pas des projets, abîmés, hostiles ou d'une autre version.

use crate::fixture::*;
use trackstorm_core::*;
use trackstorm_store::{Location, Store, StoreError};

fn tamper(place: &Place, sql: &str) {
    let db = rusqlite::Connection::open(&place.url).unwrap();
    db.execute_batch(sql).unwrap();
}

#[test]
fn only_a_project_is_opened_and_nothing_is_overwritten() {
    let place = sqlite();
    assert!(matches!(
        Store::open(&place.location),
        Err(StoreError::NotAProject)
    ));
    assert!(!std::path::Path::new(&place.url).exists());
    std::fs::write(&place.url, "Mes notes, pas un projet. ".repeat(100)).unwrap();
    assert!(matches!(
        Store::open(&place.location),
        Err(StoreError::NotAProject)
    ));
    let error = Store::create(&place.location, "X", "X", "", "Léa").unwrap_err();
    assert!(format!("{error:?}").contains("AlreadyExists"));
    let content = std::fs::read_to_string(&place.url).unwrap();
    assert!(content.starts_with("Mes notes"));
}

#[test]
fn a_database_of_another_program_is_not_a_project() {
    let place = sqlite();
    tamper(&place, "CREATE TABLE schema_version (version INTEGER)");
    assert!(matches!(
        Store::open(&place.location),
        Err(StoreError::NotAProject)
    ));
}

#[test]
fn a_newer_format_is_refused_even_while_open() {
    let place = sqlite();
    let mut store = create(&place);
    tamper(&place, "UPDATE schema_version SET version = 99");
    assert!(matches!(
        store.refresh(),
        Err(StoreError::NewerSchema { found: 99 })
    ));
    let result = store.execute(&lea(), &Command::CreateTasks(vec![new_task("X")]), None);
    assert!(format!("{result:?}").contains("NewerSchema"));
    drop(store);
    assert!(matches!(
        Store::open(&place.location),
        Err(StoreError::NewerSchema { .. })
    ));
}

/// Le lanceur choisit d'après lui la version à démarrer, avant que personne n'ouvre le projet.
#[test]
fn the_format_is_read_whatever_it_is_and_nothing_else_changes() {
    let place = sqlite();
    drop(create(&place));
    assert_eq!(
        Store::read_format(&place.location).unwrap(),
        trackstorm_store::FORMAT
    );
    tamper(&place, "UPDATE schema_version SET version = 99");
    let before = std::fs::read(&place.url).unwrap();
    assert_eq!(Store::read_format(&place.location).unwrap(), 99);
    assert_eq!(std::fs::read(&place.url).unwrap(), before);

    let old = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/format-1.trackstorm"
    );
    assert_eq!(
        Store::read_format(&Location::Sqlite(old.into())).unwrap(),
        1
    );

    let place = sqlite();
    std::fs::write(&place.url, "Mes notes").unwrap();
    assert!(Store::read_format(&place.location).is_err());
    std::fs::remove_file(&place.url).unwrap();
    assert!(Store::read_format(&place.location).is_err());
    assert!(!std::path::Path::new(&place.url).exists());
}

#[test]
fn hostile_schemas_and_contents_are_refused() {
    for sql in [
        "CREATE TRIGGER t AFTER INSERT ON events BEGIN DELETE FROM events; END",
        "CREATE TABLE extra (x TEXT)",
        "UPDATE tasks SET status = 'done'",
        "UPDATE tasks SET parent_id = id",
        "UPDATE project SET next_task = 1",
        "UPDATE tasks SET created_by = 'robot'",
        "UPDATE tasks SET resume_point = '{}'",
        "UPDATE tasks SET title = x'00'",
    ] {
        let place = sqlite();
        let mut store = create(&place);
        create_task(&mut store, &lea(), new_task("Relais"));
        drop(store);
        tamper(&place, sql);
        let opened = Store::open(&place.location);
        assert!(matches!(opened, Err(StoreError::Corrupt(_))), "{sql}");
    }
}

#[test]
fn a_read_only_project_cannot_be_written() {
    for place in places() {
        create(&place);
        let mut store = Store::open_read_only(&place.location).unwrap();
        let result = store.execute(&lea(), &Command::CreateTasks(vec![new_task("X")]), None);
        assert!(format!("{result:?}").contains("ReadOnly"));
        store.refresh().unwrap();
    }
}

#[test]
fn a_store_can_live_in_another_thread() {
    fn assert_send<T: Send>() {}
    assert_send::<Store>();
    assert_send::<Location>();
}

/// Un vrai projet d'un ancien format, écrit par la version qui le créait.
fn old_project(format: i64) -> Place {
    let place = sqlite();
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data");
    std::fs::copy(format!("{data}/format-{format}.trackstorm"), &place.url).unwrap();
    place
}

#[test]
fn a_project_of_the_first_format_is_updated_without_loss() {
    let place = old_project(1);
    assert!(matches!(
        Store::open(&place.location),
        Err(StoreError::OutdatedSchema { found: 1 })
    ));
    let copy = place.url.clone() + ".copie";
    Store::backup(&place.location, copy.as_ref()).unwrap();

    Store::upgrade_format(&place.location).unwrap();
    let mut store = Store::open(&place.location).unwrap();
    let project = store.project();
    let task = project.task_by_number(1).unwrap();
    assert_eq!(task.title, "Conserver la file");
    assert_eq!((task.group.as_str(), task.progress()), ("", (0, 2)));
    assert_eq!(project.next_image, 1);
    let decision = task.last_decision.as_ref().unwrap();
    assert_eq!(decision.text, "Un fichier par message");
    let task = task.id;
    run(&mut store, &lea(), report(task, "L'écran", b"image"));
    assert!(store.image(1).unwrap().is_some());

    // La sauvegarde, elle, est restée à l'ancien format.
    let copy = Location::Sqlite(copy.into());
    assert!(matches!(
        Store::open(&copy),
        Err(StoreError::OutdatedSchema { found: 1 })
    ));
}

#[test]
fn a_project_of_the_second_format_gains_a_plan_and_branches() {
    let place = old_project(2);
    assert!(matches!(
        Store::open(&place.location),
        Err(StoreError::OutdatedSchema { found: 2 })
    ));
    Store::upgrade_format(&place.location).unwrap();
    let mut store = Store::open(&place.location).unwrap();
    let project = store.project();
    let task = project.task_by_number(1).unwrap();
    assert_eq!((project.plan.as_ref(), &project.repository), (None, &None));
    assert_eq!(
        (task.branch.as_str(), task.group.as_str()),
        ("", "Stockage")
    );
    let report = task.last_report.as_ref().unwrap();
    assert_eq!(report.text, "La file est écrite sur le disque");
    let task = task.id;
    assert!(store.image(1).unwrap().is_some());

    let repository = "exemple/relais".to_owned();
    run(&mut store, &lea(), Command::LinkRepository { repository });
    run(&mut store, &lea(), claim(task));
    let branch = &store.project().task(task).unwrap().branch;
    assert_eq!(branch, "smtp-1-conserver-la-file");
}

/// Un projet neuf, ou rendu par une sauvegarde, change de mode à sa première ouverture. Un autre
/// programme qui y écrit à cet instant fait attendre, pas échouer.
#[test]
fn a_new_project_waits_for_whoever_is_writing() {
    let place = sqlite();
    drop(create(&place));
    tamper(&place, "PRAGMA journal_mode = DELETE");
    let other = rusqlite::Connection::open(&place.url).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    let writer = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        other.execute_batch("COMMIT").unwrap();
    });
    Store::open(&place.location).unwrap();
    writer.join().unwrap();
}
