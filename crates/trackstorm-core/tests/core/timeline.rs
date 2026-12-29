//! Ce qu'on suit sur une tâche : son groupe, son avancement, les comptes rendus avec leurs
//! captures, les messages d'une personne, et le silence d'un agent.

use crate::fixture::*;
use trackstorm_core::*;

fn capture(caption: &str) -> NewImage {
    NewImage {
        caption: caption.into(),
        format: ImageFormat::Png,
        width: 1600,
        height: 900,
        data: vec![1, 2, 3].into(),
    }
}

fn report(task: TaskId, images: Vec<NewImage>) -> Command {
    Command::Note {
        task,
        text: "La liste s'affiche".into(),
        next_step: String::new(),
        corrects: None,
        images,
    }
}

fn message(task: TaskId, text: &str) -> Command {
    Command::Message {
        task,
        text: text.into(),
    }
}

fn assign(task: TaskId, to: &Actor) -> Command {
    Command::Assign {
        task,
        to: to.clone(),
        reason: String::new(),
    }
}

#[test]
fn a_task_is_filed_under_a_group_and_its_subtasks_follow() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let task = w.create(
        &a,
        NewTask {
            group: "  Construire   l'application ".into(),
            ..titled("Afficher la liste")
        },
    );
    let child = w.child(&a, "Trier", task);
    let group = |w: &World, id| w.project.group_of(w.task(id)).to_owned();
    assert_eq!(group(&w, task), "Construire l'application");
    assert_eq!(group(&w, child), "Construire l'application");

    let moved = |group: &str| {
        update(
            task,
            TaskPatch {
                group: Some(group.into()),
                ..Default::default()
            },
        )
    };
    let out = w.run(&lea, moved("Publier"));
    let EventBody::TaskChanged { changes, .. } = &out.events[0].body else {
        panic!("{:?}", out.events);
    };
    assert_eq!(changes[0].field, Field::Group);
    assert_eq!(changes[0].before, "Construire l'application");
    assert_eq!(group(&w, child), "Publier");
    // Ranger une tâche ne change pas ce qu'elle demande.
    assert_eq!(w.task(task).revision, 1);
    assert!(w.run(&lea, moved("Publier")).events.is_empty());
    w.run(&lea, moved(""));
    assert_eq!(group(&w, task), "");
}

#[test]
fn progress_counts_the_verified_criteria() {
    let mut w = World::new();
    let a = w.session("A");
    let task = w.create(
        &a,
        NewTask {
            criteria: vec!["Un".into(), "Deux".into(), "Trois".into()],
            ..titled("Afficher")
        },
    );
    assert_eq!(w.task(task).progress(), (0, 3));
    let evidence = vec![proof(2, "Vu"), proof(3, "Vu")];
    w.run(&a, Command::Verify { task, evidence });
    assert_eq!(w.task(task).progress(), (2, 3));
}

#[test]
fn a_report_carries_numbered_captures() {
    let mut w = World::new();
    let (a, b) = (w.session("A"), w.session("B"));
    let (first, second) = (w.main_task(&a, "Une"), w.main_task(&b, "Deux"));
    let out = w.run(
        &a,
        report(first, vec![capture(" Avant "), capture("Après")]),
    );
    let numbers: Vec<_> = out.new_images.iter().map(|i| i.number).collect();
    assert_eq!(numbers, [1, 2]);
    let seq = out.events.last().unwrap().seq;
    assert!(
        out.new_images
            .iter()
            .all(|i| i.task == first && i.seq == seq)
    );
    let EventBody::Progress { images, .. } = &out.events.last().unwrap().body else {
        panic!("{:?}", out.events);
    };
    assert_eq!(
        images[0],
        Image {
            number: 1,
            caption: "Avant".into(),
            format: ImageFormat::Png,
            width: 1600,
            height: 900,
            bytes: 3,
            removed: false,
        }
    );
    let out = w.run(&b, report(second, vec![capture("Ailleurs")]));
    assert_eq!(out.new_images[0].number, 3);
    assert!(w.run(&a, report(first, Vec::new())).new_images.is_empty());
    let last = w.task(first).last_report.as_ref().unwrap();
    assert_eq!(
        (&last.text[..], &last.by),
        ("La liste s'affiche", &Author::from(&a))
    );
}

#[test]
fn a_capture_without_caption_or_too_heavy_is_refused() {
    let mut w = World::new();
    let a = w.session("A");
    let task = w.main_task(&a, "Afficher");
    assert_eq!(
        w.refused(&a, report(task, vec![capture(" ")])),
        Refusal::Empty(TextField::Caption)
    );
    let too_many = vec![capture("Encore"); MAX_IMAGES + 1];
    let max = MAX_IMAGES;
    assert_eq!(
        w.refused(&a, report(task, too_many)),
        Refusal::TooMany { max }
    );
    for data in [Vec::new(), vec![0; MAX_IMAGE_BYTES + 1]] {
        let wrong = NewImage {
            data: data.into(),
            ..capture("Écran")
        };
        assert_eq!(
            w.refused(&a, report(task, vec![wrong])),
            Refusal::InvalidImage
        );
    }
}

#[test]
fn a_person_writes_to_the_agent_without_deciding() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let task = w.main_task(&a, "Afficher");
    w.run(&a, claim(task));
    let before = w.task(task).clone();
    w.run(&lea, message(task, "Peux-tu agrandir les titres ?"));
    let after = w.task(task);
    assert_eq!(after.last_decision, before.last_decision);
    assert_eq!(after.last_report, before.last_report);
    assert_eq!(*w.kinds(task).last().unwrap(), "message");

    assert_eq!(
        w.refused(&a, message(task, "Moi aussi")),
        Refusal::HumanOnly(HumanGesture::Message)
    );
    assert_eq!(
        w.refused(&lea, message(task, "")),
        Refusal::Empty(TextField::Message)
    );
    w.run(&lea, cancel(task));
    assert_eq!(
        w.refused(&lea, message(task, "Trop tard")),
        Refusal::WrongStatus(Status::Cancelled)
    );
}

#[test]
fn a_task_is_given_to_an_agent_who_then_starts_it() {
    let mut w = World::new();
    let (lea, a, b) = (human(), w.session("A"), w.session("B"));
    let task = w.main_task(&lea, "Afficher");
    w.run(&lea, assign(task, &a));
    assert_eq!(w.status(task), Status::Todo);
    assert_eq!(w.task(task).owner().unwrap().who, Author::from(&a));
    assert!(!w.project.is_ready(w.task(task), w.now));
    let refusal = w.refused(&b, claim(task));
    assert!(matches!(refusal, Refusal::AlreadyClaimed { .. }));
    // Le travail commence quand l'agent s'y met, pas quand on le lui a confié.
    w.now += 2 * REPORT_EVERY;
    w.alive(&[&a], true);
    let scope = "L'affichage".to_owned();
    let reason = String::new();
    w.run(
        &a,
        Command::Claim {
            task,
            scope: scope.clone(),
            reason,
            branch: String::new(),
        },
    );
    assert_eq!(w.status(task), Status::InProgress);
    let [only] = &w.task(task).participations[..] else {
        panic!("une seule participation");
    };
    assert_eq!((only.started_at, &only.scope), (w.now, &scope));
    let Actor::Agent(me) = a else { panic!() };
    assert!(w.project.late_reports(me, w.now).is_empty());
}

#[test]
fn a_task_given_to_an_agent_that_left_is_free_again() {
    let mut w = World::new();
    let (lea, a, b) = (human(), w.session("A"), w.session("B"));
    let task = w.main_task(&lea, "Afficher");
    w.run(&lea, assign(task, &a));
    w.now += GONE_AFTER + 1;
    w.alive(&[&b], true);
    assert!(w.project.is_ready(w.task(task), w.now));
    // On ne confie rien à un agent qui ne le lira pas.
    let other = w.main_task(&lea, "Trier");
    assert_eq!(w.refused(&lea, assign(other, &a)), Refusal::AgentGone);
    let stranger = Actor::Agent(SessionId::new());
    assert_eq!(
        w.refused(&lea, assign(other, &stranger)),
        Refusal::UnknownSession
    );
    w.run(&b, claim(task));
    assert_eq!(w.task(task).owner().unwrap().who, Author::from(&b));
}

#[test]
fn an_agent_that_says_nothing_for_a_while_is_reminded() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let Actor::Agent(me) = a else { panic!() };
    let task = w.main_task(&a, "Afficher");
    let late = |w: &World| -> Vec<_> {
        let late = w.project.late_reports(me, w.now);
        late.iter().map(|(t, late)| (t.id, *late)).collect()
    };
    assert!(late(&w).is_empty(), "pas commencée");
    w.run(&a, claim(task));
    w.now += REPORT_EVERY;
    assert!(late(&w).is_empty());
    w.now += MINUTE;
    assert_eq!(late(&w), [(task, REPORT_EVERY + MINUTE)]);
    // Le mot d'une personne n'est pas un compte rendu de l'agent.
    w.run(&lea, note(task, "J'attends", ""));
    assert_eq!(late(&w).len(), 1);
    w.run(&a, report(task, Vec::new()));
    assert!(late(&w).is_empty());

    // En attente d'une réponse, il n'a rien à raconter ; la réponse relance le compte.
    w.run(&a, ask(task, "Quelle couleur ?", true));
    w.now += 3 * REPORT_EVERY;
    assert!(late(&w).is_empty());
    let text = "Bleu".into();
    w.run(&lea, Command::Answer { question: 1, text });
    assert!(late(&w).is_empty());
    w.now += REPORT_EVERY + MINUTE;
    assert_eq!(late(&w).len(), 1);
    w.run(&a, submit(task));
    assert!(late(&w).is_empty());
}
