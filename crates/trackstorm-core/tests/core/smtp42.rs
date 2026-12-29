//! Le parcours de référence des specs, de la création à la clôture, refus compris.

use crate::fixture::*;
use trackstorm_core::*;

#[test]
fn the_reference_story_from_creation_to_closing() {
    let mut w = World::new();
    let lea = human();
    let at = |w: &mut World, minutes: i64| w.now = 9 * 60 * MINUTE + minutes * MINUTE;

    // 09 h 00 — Léa crée la tâche.
    w.project.next_task = 42;
    let new = NewTask {
        title: "Conserver la file après redémarrage".into(),
        criteria: vec!["Après redémarrage, chacun des trois messages part une seule fois".into()],
        ..Default::default()
    };
    let smtp42 = w.create(&lea, new);
    assert_eq!(w.project.task_ref(smtp42), "SMTP-42");

    // 09 h 04 — A la prend ; 09 h 11 — B rejoint.
    at(&mut w, 4);
    let a = w.session("Agent A");
    w.run(&a, claim(smtp42));
    assert_eq!(w.status(smtp42), Status::InProgress);
    at(&mut w, 11);
    let b = w.session("Agent B");
    w.alive(&[&a], true);
    let Refusal::AlreadyClaimed { owner, .. } = w.refused(&b, claim(smtp42)) else {
        panic!("B should be told who owns the task");
    };
    assert_eq!(owner, Author::from(&a));
    let scope = "Test de redémarrage".to_owned();
    w.run(
        &b,
        Command::Join {
            task: smtp42,
            scope,
        },
    );

    // 09 h 18 — B reproduit la perte, puis s'en va.
    at(&mut w, 18);
    w.run(
        &b,
        note(
            smtp42,
            "Les trois messages sont perdus : tests/restart.rs",
            "",
        ),
    );
    w.run(&b, release(smtp42, ""));
    assert_eq!(w.status(smtp42), Status::InProgress, "A travaille encore");

    // 09 h 23 — A pose une question bloquante : la tâche est bloquée, sans changer de statut.
    at(&mut w, 23);
    w.alive(&[&a], true);
    w.run(
        &a,
        ask(
            smtp42,
            "Reprendre aussi les messages à l'envoi incertain ?",
            true,
        ),
    );
    assert!(w.task(smtp42).is_blocked());
    let inbox = w.project.inbox("Léa", w.now);
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0].expected, Expected::Answer(1));
    assert_eq!(
        w.refused(&a, submit(smtp42)),
        Refusal::NotReady(vec![Obstacle::Question(1)])
    );

    // 09 h 32 — Léa décide ; la tâche se débloque toute seule.
    at(&mut w, 32);
    w.alive(&[&a], false);
    let answer = |text: &str| Command::Answer {
        question: 1,
        text: text.into(),
    };
    assert_eq!(
        w.refused(&a, answer("Oui")),
        Refusal::HumanOnly(HumanGesture::Answer)
    );
    w.run(
        &lea,
        answer("Non : seulement ceux en attente. Une autre tâche pour les incertains."),
    );
    assert!(!w.task(smtp42).is_blocked());
    assert!(w.project.inbox("Léa", w.now).is_empty());

    // 09 h 34 — A crée SMTP-43 et la relie.
    at(&mut w, 34);
    w.alive(&[&a], true);
    let related = NewTask {
        related: vec![Target::Task(smtp42)],
        ..titled("Traiter les envois incertains")
    };
    let smtp43 = w.create(&a, related);
    assert!(w.task(smtp42).related.contains(&smtp43));

    // 09 h 40 — Note de reprise. 09 h 56 — la session n'est plus là.
    at(&mut w, 40);
    w.run(
        &a,
        note(
            smtp42,
            "Écriture persistante terminée",
            "Tester la relecture",
        ),
    );
    at(&mut w, 56);
    assert!(w.project.needs_resuming(w.task(smtp42), w.now));
    assert_eq!(w.project.inbox("Léa", w.now)[0].expected, Expected::Resume);

    // 10 h 02 — C retrouve la décision et le point de reprise, et reprend sans rien demander.
    at(&mut w, 62);
    let c = w.session("Agent C");
    let task = w.task(smtp42);
    assert!(w.project.is_ready(task, w.now));
    assert!(task.last_decision.as_ref().unwrap().text.starts_with("Non"));
    assert_eq!(
        task.resume_point.as_ref().unwrap().text,
        "Tester la relecture"
    );
    w.run(&c, claim(smtp42));
    // A revient : on lui dit qui a repris, et ses contributions restent les siennes.
    assert_eq!(
        w.refused(&a, submit(smtp42)),
        Refusal::ParticipationLost {
            by: Author::from(&c)
        }
    );
    let by_a = |e: &&Event| e.by == Author::from(&a) && e.body.kind() == "progress";
    assert_eq!(w.journal.iter().filter(by_a).count(), 1);

    // 10 h 15 — C soumet ; il ne peut pas clore une tâche principale.
    at(&mut w, 75);
    w.alive(&[&c], true);
    w.run(
        &c,
        Command::Submit {
            task: smtp42,
            summary: "La file survit au redémarrage".into(),
            evidence: vec![proof(1, "Trois messages envoyés, aucun doublon")],
        },
    );
    assert_eq!(w.status(smtp42), Status::InReview);
    assert_eq!(w.task(smtp42).active_participations().count(), 0);
    assert_eq!(
        w.refused(&c, close(smtp42)),
        Refusal::HumanOnly(HumanGesture::Close)
    );

    // 10 h 18 — Léa valide.
    at(&mut w, 78);
    assert_eq!(w.project.inbox("Léa", w.now)[0].expected, Expected::Review);
    w.run(&lea, close(smtp42));
    assert_eq!(w.status(smtp42), Status::Done);
    assert_eq!(
        w.kinds(smtp42),
        [
            "task_created",
            "claimed",
            "joined",
            "progress",
            "left",
            "question_asked",
            "decision",
            "progress",
            "claimed",
            "verified",
            "submitted",
            "closed",
        ]
    );
}
