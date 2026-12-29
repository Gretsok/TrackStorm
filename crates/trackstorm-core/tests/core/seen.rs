//! Ce qu'une personne lit d'une tâche : sa phase, qui l'a faite, ce qu'on attend d'elle.

use crate::fixture::*;
use trackstorm_core::*;

fn phase(w: &World, id: TaskId) -> Phase {
    w.project.phase(w.task(id), w.now)
}

/// Ce qu'on attend de Léa sur cette tâche.
fn expected(w: &World, id: TaskId) -> Vec<Expected> {
    let all = w.project.expected(w.task(id), "Léa", w.now);
    all.into_iter().map(|i| i.expected).collect()
}

#[test]
fn a_task_goes_through_its_phases() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let task = w.main_task(&lea, "Afficher");
    assert_eq!(phase(&w, task), Phase::Todo);
    assert_eq!(w.task(task).last_owner(), None);

    w.run(&a, claim(task));
    assert_eq!(
        (phase(&w, task), expected(&w, task)),
        (Phase::InProgress, vec![])
    );

    w.run(&a, ask(task, "Une remarque ?", false));
    assert_eq!(
        phase(&w, task),
        Phase::InProgress,
        "elle n'attend pas la réponse"
    );
    w.run(&a, ask(task, "En quelle langue ?", true));
    assert_eq!(phase(&w, task), Phase::Question);
    assert_eq!(
        expected(&w, task),
        [Expected::Answer(1), Expected::Answer(2)]
    );
    for question in [1, 2] {
        let text = "Oui".into();
        w.run(&lea, Command::Answer { question, text });
    }

    w.run(&a, submit(task));
    assert_eq!(
        (phase(&w, task), expected(&w, task)),
        (Phase::Review, vec![Expected::Review])
    );
    let Actor::Agent(session) = a else { panic!() };
    let author = Author::Agent(session);
    assert_eq!(w.task(task).owner(), None);
    assert_eq!(
        w.task(task).last_owner(),
        Some(&author),
        "on sait encore qui l'a faite"
    );

    w.run(&lea, close(task));
    assert_eq!((phase(&w, task), expected(&w, task)), (Phase::Done, vec![]));
}

#[test]
fn a_task_sent_back_returns_to_whoever_is_still_there() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let task = w.main_task(&lea, "Afficher");
    w.run(&a, claim(task));
    w.run(&a, submit(task));
    w.run(&lea, send_back(task, &[]));
    assert_eq!(
        (phase(&w, task), expected(&w, task)),
        (Phase::InProgress, vec![])
    );
    w.run(&a, submit(task));

    w.now += GONE_AFTER + 1;
    w.run(&lea, send_back(task, &[]));
    assert_eq!(
        (phase(&w, task), expected(&w, task)),
        (Phase::Stopped, vec![Expected::Resume])
    );
    assert_eq!(
        w.task(task).owner(),
        None,
        "partie, elle ne la reprendra pas"
    );
}

#[test]
fn a_person_sees_what_is_hers_only() {
    let mut w = World::new();
    let lea = human();
    let task = w.main_task(&lea, "Signer");
    w.run(&lea, claim(task));
    assert_eq!(expected(&w, task), [Expected::DoIt]);
    let marc = w.project.expected(w.task(task), "Marc", w.now);
    assert!(marc.is_empty());
    let first = w.main_task(&lea, "Relire");
    let patch = TaskPatch {
        add_requires: vec![first],
        ..Default::default()
    };
    w.run(&lea, update(task, patch));
    w.run(&lea, cancel(first));
    assert_eq!(
        expected(&w, task),
        [Expected::FixPrerequisite, Expected::DoIt]
    );
}
