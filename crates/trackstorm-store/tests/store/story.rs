//! Ce qu'on écrit se relit à l'identique, depuis n'importe quelle connexion.

use crate::fixture::*;
use trackstorm_core::*;
use trackstorm_store::{EventFilter, REDACTED, Store, StoreError};

/// Une suite de commandes qui touche à tous les champs.
fn full_story(store: &mut Store, mut after_each: impl FnMut(&mut Store)) -> TaskId {
    let lea = lea();
    let a = register(store, "Agent A");
    let goal = create_task(
        store,
        &lea,
        NewTask {
            description: "Ligne 1\nLigne 2 — « guillemets » 🙂".into(),
            due: Some("2027-03-01".into()),
            tags: vec!["réseau".into(), "urgent".into()],
            group: "Mise en service".into(),
            priority: Priority::P0,
            ..new_task("Conserver la file")
        },
    );
    after_each(store);
    let batch = vec![
        NewTask {
            parent: Some(Target::Task(goal)),
            requires: vec![Target::InBatch(1)],
            related: vec![Target::Task(goal)],
            ..new_task("Relire")
        },
        NewTask {
            parent: Some(Target::Task(goal)),
            ..new_task("Écrire")
        },
    ];
    let created = run(store, &a, Command::CreateTasks(batch)).created_tasks();
    let [read, write] = created[..] else {
        panic!("two tasks");
    };
    after_each(store);
    let submit = |task| Command::Submit {
        task,
        summary: "Fait".into(),
        evidence: vec![NewEvidence {
            criterion: 1,
            observed: "Vu".into(),
            limits: "Un seul poste".into(),
            link: "https://example.org/rapport".into(),
        }],
    };
    let ask = |task, blocking| Command::Ask {
        task,
        text: "Quel format ?".into(),
        options: vec!["JSON".into(), "Texte".into()],
        blocking,
    };
    let commands = [
        (&a, claim(goal)),
        (&a, note(goal, "En route")),
        (&a, report(goal, "L'écran d'accueil", &[0, 255, 39, 0])),
        (
            &lea,
            Command::Message {
                task: goal,
                text: "Plus grand, s'il te plaît".into(),
            },
        ),
        (&a, ask(goal, true)),
        (&a, ask(goal, false)),
        (
            &lea,
            Command::Answer {
                question: 1,
                text: "JSON".into(),
            },
        ),
        (
            &a,
            Command::WithdrawQuestion {
                question: 2,
                reason: "Déjà répondu".into(),
            },
        ),
        (&a, claim(write)),
        (&a, submit(write)),
        (&a, claim(read)),
        (&a, submit(read)),
        (&a, submit(goal)),
        (
            &lea,
            Command::SendBack {
                task: goal,
                reason: "Encore un doublon".into(),
                criteria: vec![1],
            },
        ),
        (
            &lea,
            Command::UpdateTask {
                task: goal,
                patch: TaskPatch {
                    title: Some("Conserver la file d'attente".into()),
                    add_criteria: vec!["Aucun doublon".into()],
                    remove_tags: vec!["urgent".into()],
                    due: Some(None),
                    closer: Some(Some(Closer::Human)),
                    ..Default::default()
                },
                expected: Some(1),
                reason: "Précision".into(),
            },
        ),
        (
            &lea,
            Command::Assign {
                task: goal,
                to: Actor::Human("Marc: l'admin".into()),
                reason: String::new(),
            },
        ),
        (
            &lea,
            Command::ChangeProject {
                name: Some("Relais".into()),
                goal: Some("Ne rien perdre".into()),
                policy: Some(ClosingPolicy::Agent),
                reason: String::new(),
            },
        ),
        (
            &lea,
            Command::Cancel {
                task: goal,
                reason: "Abandonné".into(),
            },
        ),
        (
            &lea,
            Command::Reopen {
                task: goal,
                reason: "Finalement non".into(),
            },
        ),
    ];
    for (actor, command) in commands {
        run(store, actor, command);
        after_each(store);
    }
    goal
}

fn all_events(store: &mut Store) -> Vec<Event> {
    let filter = EventFilter {
        limit: 10_000,
        ..Default::default()
    };
    store.events(&filter).unwrap()
}

#[test]
fn every_change_is_read_back_identically() {
    for place in places() {
        let mut store = create(&place);
        let mut other = Store::open(&place.location).unwrap();
        full_story(&mut store, |store| {
            other.refresh().unwrap();
            assert_eq!(other.project(), store.project());
            let fresh = Store::open_read_only(&place.location).unwrap();
            assert_eq!(fresh.project(), store.project());
        });
        let events = all_events(&mut store);
        let numbers: Vec<_> = events.iter().map(|e| e.seq).collect();
        let expected: Vec<_> = (1..=store.project().last_seq).collect();
        assert_eq!(numbers, expected);
        assert_eq!(all_events(&mut other), events);
    }
}

/// D'un fichier à la base de l'équipe, ou d'une sauvegarde à un autre fichier.
#[test]
fn a_backup_is_restored_whole_wherever_one_wants_to_work() {
    let home = sqlite();
    let mut original = create(&home);
    let goal = full_story(&mut original, |_| ());
    // Assez de lignes pour qu'elles partent en plusieurs fois.
    for i in 0..120 {
        run(&mut original, &lea(), note(goal, &format!("Étape {i}")));
    }
    for place in places() {
        Store::restore(home.url.as_ref(), &place.location).unwrap();
        let mut restored = Store::open(&place.location).unwrap();
        assert_eq!(restored.project(), original.project());
        assert_eq!(all_events(&mut restored), all_events(&mut original));
        let image = original.image(1).unwrap();
        assert!(image.is_some());
        assert_eq!(restored.image(1).unwrap(), image);

        // On y travaille aussitôt, et une seconde restauration n'écrase rien.
        run(&mut restored, &lea(), note(goal, "En équipe"));
        assert!(matches!(
            Store::restore(home.url.as_ref(), &place.location),
            Err(StoreError::AlreadyExists)
        ));
        let again = Store::open(&place.location).unwrap();
        assert_eq!(again.project(), restored.project());
    }
}

#[test]
fn the_journal_is_filtered_and_paged() {
    for place in places() {
        let mut store = create(&place);
        let goal = full_story(&mut store, |_| ());
        let of_goal = EventFilter {
            task: Some(goal),
            newest_first: true,
            limit: 2,
            ..Default::default()
        };
        let last = store.events(&of_goal).unwrap();
        let kinds: Vec<_> = last.iter().map(|e| e.body.kind()).collect();
        assert_eq!(kinds, ["reopened", "cancelled"]);
        let before = EventFilter {
            before: Some(last[1].seq),
            kinds: vec!["decision".into(), "sent_back".into()],
            ..of_goal
        };
        let kinds = store.events(&before).unwrap();
        let kinds: Vec<_> = kinds.iter().map(|e| e.body.kind()).collect();
        assert_eq!(kinds, ["sent_back", "decision"]);
    }
}

#[test]
fn a_replayed_request_gives_the_first_result_once() {
    for place in places() {
        let mut store = create(&place);
        let request = Some(RequestId::new());
        let command = Command::CreateTasks(vec![new_task("Une seule fois")]);
        let first = store.execute(&lea(), &command, request).unwrap();
        // Une autre connexion, comme après une coupure.
        let mut other = Store::open(&place.location).unwrap();
        let second = other.execute(&lea(), &command, request).unwrap();
        assert!(!first.replayed && second.replayed);
        assert_eq!(first.events, second.events);
        assert_eq!(first.created_tasks(), second.created_tasks());
        assert_eq!(other.project().tasks.len(), 1);
    }
}

#[test]
fn a_refusal_writes_nothing() {
    for place in places() {
        let mut store = create(&place);
        let lea = lea();
        let task = create_task(&mut store, &lea, new_task("Relais"));
        let before = store.project().clone();
        let batch = vec![new_task("Bonne"), new_task("")];
        refused(&mut store, &lea, Command::CreateTasks(batch));
        assert_eq!(store.project(), &before);
        let fresh = Store::open(&place.location).unwrap();
        assert_eq!(fresh.project(), &before);
        assert!(fresh.project().task(task).is_some());
    }
}

#[test]
fn presence_is_shared_without_an_event() {
    for place in places() {
        let mut store = create(&place);
        let a = register(&mut store, "A");
        let Actor::Agent(id) = a else { panic!() };
        let task = create_task(&mut store, &lea(), new_task("Relais"));
        run(&mut store, &a, claim(task));
        let last_seq = store.project().last_seq;
        let mut other = Store::open(&place.location).unwrap();
        let mut needs_resuming = |shift| {
            other.shift_clock(shift);
            let now = other.refresh().unwrap();
            let project = other.project();
            project.needs_resuming(project.task(task).unwrap(), now)
        };
        assert!(!needs_resuming(0));
        assert!(needs_resuming(4 * MINUTE), "plus de signe de vie");
        store.shift_clock(4 * MINUTE);
        store.touch_sessions(&[id], false).unwrap();
        assert!(!needs_resuming(0));
        store.end_sessions(&[id]).unwrap();
        assert!(needs_resuming(0), "départ annoncé");
        store.touch_sessions(&[id], true).unwrap();
        assert!(!needs_resuming(0), "elle est revenue");
        assert_eq!(store.project().last_seq, last_seq);
    }
}

#[test]
fn a_redacted_text_is_nowhere_left() {
    const SECRET: &str = "hunter2-é\"\\-ligne";
    for place in places() {
        let mut store = create(&place);
        let lea = lea();
        let a = register(&mut store, "A");
        let task = create_task(
            &mut store,
            &a,
            NewTask {
                description: format!("Mot de passe : {SECRET}"),
                ..new_task("Relais")
            },
        );
        run(
            &mut store,
            &a,
            note(task, &format!("Avec {SECRET}, ça passe")),
        );
        let ask = Command::Ask {
            task,
            text: format!("Garder {SECRET} ?"),
            options: vec![SECRET.into()],
            blocking: true,
        };
        run(&mut store, &a, ask);
        let error = store.redact(&a, SECRET, "").unwrap_err();
        assert!(format!("{error:?}").contains("HumanOnly"));

        let done = store.redact(&lea, SECRET, "Mot de passe").unwrap();
        assert_eq!(
            done.places, 6,
            "description, note, dernier compte rendu, question, option, événement"
        );
        assert_eq!(done.erased_from_storage, !store.is_shared());
        let events = all_events(&mut store);
        let written = format!("{:?}{events:?}", store.project());
        assert!(!written.contains("hunter2"));
        assert!(written.contains(REDACTED));
        let last = all_events(&mut store).pop().unwrap();
        assert_eq!(
            (last.body.kind(), &last.by),
            ("redacted", &Author::from(&lea))
        );
        let mut fresh = Store::open(&place.location).unwrap();
        assert_eq!(fresh.project(), store.project());
        run(&mut fresh, &a, note(task, "Le projet vit encore"));
        assert_eq!(store.redact(&lea, SECRET, "").unwrap().places, 0);

        if !store.is_shared() {
            for suffix in ["", "-wal"] {
                let bytes = std::fs::read(format!("{}{suffix}", place.url)).unwrap_or_default();
                let found = bytes.windows(7).any(|w| w == b"hunter2");
                assert!(!found, "encore dans le fichier{suffix}");
            }
        }
    }
}

#[test]
fn the_plan_the_repository_and_the_branches_are_kept() {
    for place in places() {
        let mut store = create(&place);
        let a = register(&mut store, "A");
        let write = |text: &str, expected| Command::WritePlan {
            text: text.into(),
            expected,
            reason: "La suite".into(),
        };
        run(&mut store, &a, write("# Plan\n1. « La file »", None));
        let repository = "git@github.com:exemple/relais.git".into();
        run(&mut store, &a, Command::LinkRepository { repository });
        let task = create_task(&mut store, &a, new_task("La file"));
        run(&mut store, &a, claim(task));
        let mut fresh = Store::open(&place.location).unwrap();
        assert_eq!(fresh.project(), store.project());
        let project = fresh.project();
        assert_eq!(project.task(task).unwrap().branch, "smtp-1-la-file");
        let seq = project.plan.as_ref().unwrap().seq;
        run(&mut fresh, &lea(), write("", Some(seq)));
        run(
            &mut fresh,
            &lea(),
            Command::LinkRepository {
                repository: String::new(),
            },
        );
        let again = Store::open(&place.location).unwrap();
        let project = again.project();
        assert_eq!(
            (&project.plan, project.repository.as_deref()),
            (&None, Some(""))
        );
        let events = all_events(&mut fresh);
        assert!(events.iter().any(|e| matches!(
            &e.body,
            EventBody::PlanWritten { text, .. } if text.starts_with("# Plan")
        )));
    }
}

/// Un secret mis dans un titre passe aussi dans la branche, écrit autrement.
#[test]
fn a_redacted_text_leaves_the_branch_and_the_plan_too() {
    for place in places() {
        let mut store = create(&place);
        let a = register(&mut store, "A");
        let link = |name: &str| Command::LinkRepository {
            repository: name.into(),
        };
        run(&mut store, &a, link("exemple/Hunter-2042"));
        let task = create_task(&mut store, &a, new_task("Avec Hunter 2042"));
        run(&mut store, &a, claim(task));
        let plan = Command::WritePlan {
            text: "Mot de passe : Hunter 2042".into(),
            expected: None,
            reason: String::new(),
        };
        run(&mut store, &a, plan);
        store.redact(&lea(), "Hunter 2042", "").unwrap();
        let events = all_events(&mut store);
        let written = format!("{:?}{events:?}", store.project()).to_lowercase();
        assert!(!written.contains("hunter"), "{written}");
        assert_eq!(store.project().repository(), None);
        assert!(Store::open(&place.location).is_ok());
    }
}

#[test]
fn a_word_of_the_format_can_be_redacted_without_harm() {
    for place in places() {
        let mut store = create(&place);
        full_story(&mut store, |_| ());
        for word in [
            "progress", "human", "agent", "requires", "kind", "text", "jpeg",
        ] {
            store.redact(&lea(), word, "").unwrap();
        }
        assert!(Store::open(&place.location).is_ok());
        all_events(&mut store);
    }
}

#[test]
fn a_backup_restores_the_same_project() {
    for place in places() {
        let mut store = create(&place);
        let goal = full_story(&mut store, |_| ());
        let events = all_events(&mut store);
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("copie.trackstorm");
        Store::backup(&place.location, &copy).unwrap();
        // La suite de l'original n'entre pas dans la copie.
        run(&mut store, &lea(), note(goal, "Après la sauvegarde"));
        assert!(matches!(
            Store::backup(&place.location, &copy),
            Err(StoreError::AlreadyExists)
        ));
        let copy = trackstorm_store::Location::Sqlite(copy);
        let mut restored = Store::open(&copy).unwrap();
        assert_eq!(all_events(&mut restored), events);
        assert_eq!(restored.project().id, store.project().id);
        let id = restored.make_independent().unwrap();
        assert_ne!(id, store.project().id);
        assert_eq!(Store::open(&copy).unwrap().project().id, id);
    }
}

/// Ce que la base accepte doit pouvoir se rouvrir : ses règles sont contrôlées en lisant.
#[test]
fn whatever_was_written_can_be_opened_again() {
    for place in places() {
        let mut store = create(&place);
        let a = register(&mut store, "A");
        let task = create_task(&mut store, &lea(), new_task("Relais"));
        let scope = "La suite".to_owned();
        let evidence = vec![NewEvidence {
            criterion: 1,
            observed: "Vu".into(),
            ..Default::default()
        }];
        let submit = Command::Submit {
            task,
            summary: "Fait".into(),
            evidence,
        };
        let back = Command::SendBack {
            task,
            reason: "Encore un point".into(),
            criteria: Vec::new(),
        };
        run(&mut store, &a, claim(task));
        run(&mut store, &a, submit);
        run(&mut store, &a, Command::Join { task, scope });
        let _ = store.execute(&lea(), &back, None);
        let fresh = Store::open(&place.location).unwrap();
        assert_eq!(fresh.project(), store.project());
    }
}
