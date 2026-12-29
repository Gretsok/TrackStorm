//! Plusieurs vrais processus sur le même projet : le même programme de test se relance lui-même
//! avec un rôle.

use crate::fixture::*;
use std::process::{Child, Command as Process, Stdio};
use std::time::Duration;
use trackstorm_core::*;
use trackstorm_store::{EventFilter, ExecuteError, Location, Store};

const ROLE: &str = "TRACKSTORM_TEST_ROLE";
const PLACE: &str = "TRACKSTORM_TEST_PLACE";

fn spawn(role: &str, place: &Place) -> Child {
    Process::new(std::env::current_exe().unwrap())
        .args(["processes::child", "--exact", "--ignored", "--nocapture"])
        .env(ROLE, role)
        .env(PLACE, &place.url)
        .stdout(Stdio::null())
        .spawn()
        .unwrap()
}

fn spawn_all(count: usize, role: &str, place: &Place) {
    let children: Vec<_> = (0..count).map(|_| spawn(role, place)).collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
}

/// Le corps des processus lancés par les autres tests.
#[test]
#[ignore = "lancé par les autres tests"]
fn child() {
    let Ok(role) = std::env::var(ROLE) else {
        return;
    };
    let url = std::env::var(PLACE).unwrap();
    let mut store = Store::open(&Location::from_argument(&url, None).unwrap()).unwrap();
    let a = register(&mut store, "Processus");
    let task = store.project().task_by_number(1).unwrap().id;
    match role.as_str() {
        "claim" => match store.execute(&a, &claim(task), None) {
            Ok(_) | Err(ExecuteError::Refused(Refusal::AlreadyClaimed { .. })) => {}
            other => panic!("{other:?}"),
        },
        "notes" => {
            for i in 0..25 {
                run(&mut store, &a, note(task, &format!("Note {i} de {a:?}")));
            }
        }
        "endless" => loop {
            let batch = (0..5).map(|i| NewTask {
                parent: Some(Target::Task(task)),
                requires: (i > 0).then_some(Target::InBatch(0)).into_iter().collect(),
                ..new_task("Pendant la coupure")
            });
            run(&mut store, &a, Command::CreateTasks(batch.collect()));
        },
        other => panic!("unknown role {other}"),
    }
}

#[test]
fn only_one_of_many_processes_gets_the_task() {
    for place in places() {
        let mut store = create(&place);
        let task = create_task(&mut store, &lea(), new_task("Convoitée"));
        spawn_all(8, "claim", &place);
        store.refresh().unwrap();
        assert_eq!(store.project().sessions.len(), 8);
        let task = store.project().task(task).unwrap();
        assert_eq!(task.participations.len(), 1);
        assert_eq!(task.status, Status::InProgress);
    }
}

#[test]
fn simultaneous_notes_all_arrive_once_in_a_stable_order() {
    for place in places() {
        let mut store = create(&place);
        create_task(&mut store, &lea(), new_task("Partagée"));
        spawn_all(4, "notes", &place);
        store.refresh().unwrap();
        let filter = EventFilter {
            limit: 1_000,
            ..Default::default()
        };
        let events = store.events(&filter).unwrap();
        let numbers: Vec<_> = events.iter().map(|e| e.seq).collect();
        assert_eq!(numbers, (1..=store.project().last_seq).collect::<Vec<_>>());
        let mut notes = Vec::new();
        for event in &events {
            if let EventBody::Progress { text, .. } = &event.body {
                notes.push(text.clone());
            }
        }
        assert_eq!(notes.len(), 100);
        notes.sort();
        notes.dedup();
        assert_eq!(notes.len(), 100);
    }
}

#[test]
fn the_log_stops_where_the_known_state_stops() {
    for place in places() {
        let mut reader = create(&place);
        create_task(&mut reader, &lea(), new_task("Connue"));
        let mut writer = Store::open(&place.location).unwrap();
        create_task(&mut writer, &lea(), new_task("Écrite entre deux lectures"));

        // Sans cela, l'appelant prendrait l'événement tout de suite, puis encore en relisant.
        let all = EventFilter {
            limit: 100,
            ..Default::default()
        };
        let known = reader.project().last_seq;
        assert_eq!(reader.events(&all).unwrap().last().unwrap().seq, known);
        reader.refresh().unwrap();
        let after = EventFilter {
            after: Some(known),
            ..all
        };
        assert_eq!(reader.events(&after).unwrap().len(), 1);
    }
}

#[test]
fn a_killed_process_leaves_no_half_written_change() {
    for place in places() {
        let mut store = create(&place);
        create_task(&mut store, &lea(), new_task("Objectif"));
        for round in 0..8 {
            let mut child = spawn("endless", &place);
            std::thread::sleep(Duration::from_millis(250 + 37 * round));
            child.kill().unwrap();
            child.wait().unwrap();
            // L'ouverture contrôle toutes les règles du modèle.
            let mut fresh = Store::open(&place.location).unwrap();
            let filter = EventFilter {
                kinds: vec!["task_created".into()],
                limit: 1_000_000,
                ..Default::default()
            };
            let created = fresh.events(&filter).unwrap().len();
            assert_eq!(created, fresh.project().tasks.len());
            assert_eq!(created % 5, 1, "un lot entier, ou rien");
        }
        store.refresh().unwrap();
        assert!(store.project().tasks.len() > 1, "les processus ont écrit");
    }
}
