use crate::fixture::*;
use trackstorm_core::*;

fn not_ready(obstacle: Obstacle) -> Refusal {
    Refusal::NotReady(vec![obstacle])
}

// --- Démarrer, prérequis, enfants ---

#[test]
fn a_submitted_prerequisite_lets_the_next_task_start_but_not_close() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let first = w.main_task(&lea, "Stocker");
    let second = w.main_task(&lea, "Relire");
    let patch = TaskPatch {
        add_requires: vec![first],
        ..Default::default()
    };
    w.run(&lea, update(second, patch));
    let waiting = not_ready(Obstacle::Prerequisite(first));
    assert_eq!(w.refused(&a, claim(second)), waiting);

    w.run(&a, claim(first));
    assert_eq!(w.refused(&a, claim(second)), waiting);
    w.run(&a, submit(first));
    w.run(&a, claim(second));
    w.run(&a, submit(second));

    assert_eq!(w.refused(&lea, close(second)), waiting);
    // Une validation impossible n'est pas présentée comme à faire.
    let inbox = w.project.inbox("Léa", w.now);
    assert_eq!(inbox.iter().map(|i| i.task.id).collect::<Vec<_>>(), [first]);
    w.run(&lea, close(first));
    w.run(&lea, close(second));
}

#[test]
fn an_agent_closes_a_subtask_as_soon_as_its_prerequisite_is_done() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let parent = w.main_task(&lea, "Objectif");
    let validated_by_human = w.main_task(&lea, "Schéma");
    let sub = w.create(
        &a,
        NewTask {
            parent: Some(Target::Task(parent)),
            requires: vec![Target::Task(validated_by_human)],
            ..titled("Migration")
        },
    );
    w.run(&a, claim(validated_by_human));
    w.run(&a, submit(validated_by_human));
    w.run(&a, claim(sub));
    w.run(&a, submit(sub));
    assert_eq!(w.status(sub), Status::InReview);
    w.run(&lea, close(validated_by_human));
    assert_eq!(w.status(sub), Status::Done);
    let closing = w.journal.last().unwrap();
    assert_eq!((closing.task, &closing.by), (Some(sub), &Author::from(&a)));
}

#[test]
fn a_parent_waits_for_its_children() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let parent = w.main_task(&lea, "Objectif");
    let sub = w.child(&a, "Détail", parent);
    w.run(&a, claim(parent));
    let open = not_ready(Obstacle::OpenChild(sub));
    assert_eq!(w.refused(&a, submit(parent)), open);
    assert_eq!(
        w.refused(
            &lea,
            Command::Close {
                task: parent,
                comment: "Fini".into()
            }
        ),
        open
    );
    w.run(&a, claim(sub));
    w.run(&a, submit(sub));
    assert_eq!(
        w.status(sub),
        Status::Done,
        "le responsable clôt sa sous-tâche"
    );
    w.run(&a, submit(parent));
    assert_eq!(w.status(parent), Status::InReview);
}

#[test]
fn waiting_loops_are_refused_and_existing_links_kept() {
    let mut w = World::new();
    let lea = human();
    let (a, b, c) = (
        w.main_task(&lea, "Un"),
        w.main_task(&lea, "Deux"),
        w.main_task(&lea, "Trois"),
    );
    let requires = |id, target| {
        let patch = TaskPatch {
            add_requires: vec![target],
            ..Default::default()
        };
        update(id, patch)
    };
    w.run(&lea, requires(b, a));
    w.run(&lea, requires(c, b));
    assert_eq!(w.refused(&lea, requires(a, c)), Refusal::Cycle(c));
    assert_eq!(w.refused(&lea, requires(a, a)), Refusal::Cycle(a));
    assert!(w.task(b).requires.contains(&a) && w.task(c).requires.contains(&b));

    let parent = |id, parent| {
        let patch = TaskPatch {
            parent: Some(Some(parent)),
            ..Default::default()
        };
        update(id, patch)
    };
    // `a` attendrait son enfant `c`, qui l'attend déjà.
    assert_eq!(w.refused(&lea, parent(c, a)), Refusal::Cycle(a));
    let child = w.child(&lea, "Enfant", a);
    assert_eq!(w.refused(&lea, parent(a, child)), Refusal::Cycle(child));
    assert_eq!(w.refused(&lea, requires(child, a)), Refusal::Cycle(a));
    // Nouveau parent et prérequis dans la même demande.
    let d = w.main_task(&lea, "Quatre");
    let both = TaskPatch {
        parent: Some(Some(a)),
        add_requires: vec![a],
        ..Default::default()
    };
    assert_eq!(w.refused(&lea, update(d, both)), Refusal::Cycle(a));
}

#[test]
fn a_cancelled_prerequisite_must_be_replaced_or_removed() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let first = w.main_task(&lea, "Un");
    let second = w.create(
        &lea,
        NewTask {
            requires: vec![Target::Task(first)],
            ..titled("Deux")
        },
    );
    w.run(&lea, cancel(first));
    let refusal = not_ready(Obstacle::CancelledPrerequisite(first));
    assert_eq!(w.refused(&a, claim(second)), refusal);
    let inbox = w.project.inbox("Léa", w.now);
    assert_eq!(inbox[0].expected, Expected::FixPrerequisite);
    let patch = TaskPatch {
        remove_requires: vec![first],
        ..Default::default()
    };
    assert_eq!(
        w.refused(&a, update(second, patch.clone())),
        Refusal::ReasonRequired
    );
    w.run(&lea, update(second, patch));
    w.run(&a, claim(second));
}

// --- Responsabilité et présence ---

#[test]
fn presence_decides_who_may_take_over() {
    let mut w = World::new();
    let (lea, a, b) = (human(), w.session("A"), w.session("B"));
    let task = w.main_task(&lea, "Longue compilation");
    w.run(&a, claim(task));

    // 40 minutes sans appel, mais le processus vit : la tâche reste à A.
    w.now += 40 * MINUTE;
    w.alive(&[&a, &b], false);
    assert!(!w.project.needs_resuming(w.task(task), w.now));
    assert!(matches!(
        w.refused(&b, claim(task)),
        Refusal::AlreadyClaimed { .. }
    ));

    // Silencieuse : reprise possible, avec un motif.
    w.now += 30 * MINUTE;
    w.alive(&[&a, &b], false);
    assert!(w.project.needs_resuming(w.task(task), w.now));
    assert_eq!(w.refused(&b, claim(task)), Refusal::ReasonRequired);

    // Partie : reprise libre. Revenue avant tout le monde, elle garde sa tâche.
    w.now += 10 * MINUTE;
    w.run(&a, note(task, "Toujours là", ""));
    w.run(&b, claim(task));
    assert_eq!(w.task(task).owner().unwrap().who, Author::from(&b));
    assert!(matches!(
        w.refused(&a, note(task, "Encore moi", "")),
        Refusal::ParticipationLost { .. }
    ));
    // Elle revient en le disant.
    let scope = "Finir ma note".to_owned();
    w.run(&a, Command::Join { task, scope });
    w.run(&a, note(task, "Encore moi", ""));
}

#[test]
fn a_person_takes_over_a_working_agent_only_with_a_reason() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let task = w.main_task(&lea, "Relais");
    w.run(&a, claim(task));
    assert_eq!(w.refused(&lea, claim(task)), Refusal::ReasonRequired);
    let reason = "Je termine".to_owned();
    w.run(
        &lea,
        Command::Claim {
            task,
            scope: String::new(),
            reason,
            branch: String::new(),
        },
    );
    // Une personne n'expire pas.
    w.now += 7 * 24 * 60 * MINUTE;
    assert!(!w.project.needs_resuming(w.task(task), w.now));
}

#[test]
fn a_task_can_be_given_to_a_person_who_closes_it_with_its_result() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let task = w.main_task(&a, "Créer le compte Stripe");
    let give = |to: &str| Command::Assign {
        task,
        to: Actor::Human(to.into()),
        reason: String::new(),
    };
    assert_eq!(
        w.refused(&a, give("Léa")),
        Refusal::HumanOnly(HumanGesture::Assign)
    );
    w.run(&lea, give("Léa"));
    assert_eq!(w.status(task), Status::Todo);
    assert_eq!(w.project.inbox("Léa", w.now)[0].expected, Expected::DoIt);
    assert!(w.project.inbox("Marc", w.now).is_empty());
    assert!(matches!(
        w.refused(&a, claim(task)),
        Refusal::AlreadyClaimed { .. }
    ));
    assert_eq!(w.refused(&lea, close(task)), Refusal::ReasonRequired);
    let comment = "Compte créé, clés dans le coffre".to_owned();
    w.run(&lea, Command::Close { task, comment });
    assert_eq!(w.status(task), Status::Done);
}

#[test]
fn leaving_a_started_task_requires_a_handoff() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let task = w.main_task(&lea, "Relais");
    assert_eq!(
        w.refused(&a, release(task, "x")),
        Refusal::NotOwner { owner: None }
    );
    w.run(&a, claim(task));
    assert_eq!(w.refused(&a, release(task, "  ")), Refusal::HandoffRequired);
    w.run(&a, release(task, "Reste la relecture"));
    assert_eq!(w.status(task), Status::Todo);
    let point = w.task(task).resume_point.as_ref().unwrap();
    assert_eq!(point.text, "Reste la relecture");
}

#[test]
fn an_unknown_session_cannot_write() {
    let mut w = World::new();
    let ghost = Actor::Agent(SessionId::new());
    let task = w.main_task(&human(), "Relais");
    assert_eq!(w.refused(&ghost, claim(task)), Refusal::UnknownSession);
}

// --- Soumettre, valider, renvoyer ---

#[test]
fn a_criterion_added_meanwhile_is_named_by_the_refusal() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let task = w.main_task(&lea, "Relais");
    w.run(&a, claim(task));
    let patch = TaskPatch {
        add_criteria: vec!["Marche aussi hors ligne".into()],
        ..Default::default()
    };
    w.run(&lea, update(task, patch));
    let missing = not_ready(Obstacle::MissingEvidence(2));
    assert_eq!(w.refused(&a, submit(task)), missing);
    // Une preuve notée en chemin compte.
    let evidence = vec![proof(2, "Essayé en mode avion")];
    w.run(&a, Command::Verify { task, evidence });
    w.run(&a, submit(task));
}

#[test]
fn an_agent_says_why_it_replaces_a_criterion_but_adds_one_freely() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let task = w.main_task(&lea, "Relais");
    w.run(&a, claim(task));
    let add = TaskPatch {
        add_criteria: vec!["Le son se coupe".into()],
        ..Default::default()
    };
    w.run(&a, update(task, add));
    assert_eq!(w.task(task).criteria.len(), 2);
    let remove = Command::UpdateTask {
        task,
        patch: TaskPatch {
            remove_criteria: vec![2],
            ..Default::default()
        },
        expected: Some(w.task(task).revision),
        reason: String::new(),
    };
    assert_eq!(w.refused(&a, remove), Refusal::ReasonRequired);
}

#[test]
fn a_task_without_criteria_cannot_be_submitted() {
    let mut w = World::new();
    let a = w.session("A");
    let new = NewTask {
        criteria: Vec::new(),
        ..titled("Vague")
    };
    let task = w.create(&a, new);
    w.run(&a, claim(task));
    let command = Command::Submit {
        task,
        summary: "Fait".into(),
        evidence: Vec::new(),
    };
    assert_eq!(w.refused(&a, command), not_ready(Obstacle::NoCriteria));
}

#[test]
fn work_sent_back_to_someone_who_joined_meanwhile_is_theirs_once() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let task = w.main_task(&lea, "Relais");
    w.run(&a, claim(task));
    w.run(&a, submit(task));
    // Son auteur suit encore la tâche pendant qu'elle attend la validation.
    let scope = "Répondre aux remarques".into();
    w.run(&a, Command::Join { task, scope });
    w.run(&lea, send_back(task, &[]));
    let Actor::Agent(session) = a else { panic!() };
    let active: Vec<_> = w.task(task).active_participations().collect();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].who, Author::Agent(session));
    assert_eq!(active[0].role, Role::Owner);
}

#[test]
fn a_word_added_after_the_submission_does_not_change_who_did_the_work() {
    let mut w = World::new();
    let (lea, a, b) = (human(), w.session("A"), w.session("B"));
    let task = w.main_task(&lea, "Relais");
    w.run(&a, claim(task));
    w.run(&a, submit(task));
    let add = |text: &str| Command::Note {
        task,
        text: text.into(),
        next_step: String::new(),
        corrects: None,
        images: Vec::new(),
    };
    let roles = |w: &World| {
        let all = w.task(task).participations.iter();
        all.map(|p| (p.role, p.ended.is_some())).collect::<Vec<_>>()
    };
    w.run(&a, add("Précision : essayé sous Windows seulement"));
    assert_eq!(roles(&w), [(Role::Owner, true)]);
    // Quelqu'un d'autre, qui relit par exemple, prend bien part à la tâche.
    w.run(&b, add("Relu"));
    assert_eq!(roles(&w), [(Role::Owner, true), (Role::Contributor, false)]);
    // Renvoyée, elle se travaille de nouveau : celui qui l'a faite la retrouve.
    w.run(&lea, send_back(task, &[]));
    let Actor::Agent(session) = a else { panic!() };
    assert_eq!(w.task(task).owner().unwrap().who, Author::Agent(session));
}

#[test]
fn a_refused_proof_must_be_redone() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let task = w.create(
        &lea,
        NewTask {
            criteria: vec!["Un".into(), "Deux".into()],
            ..titled("Relais")
        },
    );
    w.run(&a, claim(task));
    let both = Command::Submit {
        task,
        summary: "Fait".into(),
        evidence: vec![proof(1, "ok"), proof(2, "ok")],
    };
    w.run(&a, both);
    assert_eq!(
        w.refused(&a, send_back(task, &[2])),
        Refusal::HumanOnly(HumanGesture::SendBack)
    );
    w.run(&lea, send_back(task, &[2]));
    // Encore là, l'agent corrige son travail sans avoir à le reprendre.
    assert_eq!(w.project.phase(w.task(task), w.now), Phase::InProgress);
    let Actor::Agent(session) = a else { panic!() };
    assert_eq!(w.task(task).owner().unwrap().who, Author::Agent(session));
    let empty = Command::Submit {
        task,
        summary: "Refait".into(),
        evidence: Vec::new(),
    };
    assert_eq!(
        w.refused(&a, empty),
        not_ready(Obstacle::MissingEvidence(2))
    );
}

#[test]
fn the_project_policy_says_who_closes() {
    for (policy, main, sub) in [
        (ClosingPolicy::MainTasks, Status::InReview, Status::Done),
        (ClosingPolicy::Human, Status::InReview, Status::InReview),
        (ClosingPolicy::Agent, Status::Done, Status::Done),
    ] {
        let mut w = World::new();
        let (lea, a) = (human(), w.session("A"));
        let change = Command::ChangeProject {
            name: None,
            goal: None,
            policy: Some(policy),
            reason: String::new(),
        };
        if policy != ClosingPolicy::MainTasks {
            let refusal = Refusal::HumanOnly(HumanGesture::ChangeProject);
            assert_eq!(w.refused(&a, change.clone()), refusal);
        }
        w.run(&lea, change);
        let alone = w.main_task(&lea, "Seule");
        let parent = w.main_task(&lea, "Parent");
        let child = w.child(&lea, "Enfant", parent);
        for task in [alone, child] {
            w.run(&a, claim(task));
            w.run(&a, submit(task));
        }
        assert_eq!(
            (w.status(alone), w.status(child)),
            (main, sub),
            "{policy:?}"
        );
    }
}

#[test]
fn an_agent_cannot_escape_human_validation() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let task = w.main_task(&lea, "Sensible");
    let other = w.main_task(&a, "Fourre-tout");
    w.run(&a, claim(task));
    let under = TaskPatch {
        parent: Some(Some(other)),
        ..Default::default()
    };
    assert_eq!(
        w.refused(&a, update(task, under.clone())),
        Refusal::HumanOnly(HumanGesture::WeakenCloser)
    );
    let by_agent = TaskPatch {
        closer: Some(Some(Closer::Agent)),
        ..Default::default()
    };
    assert_eq!(
        w.refused(&a, update(task, by_agent.clone())),
        Refusal::HumanOnly(HumanGesture::ChangeCloser)
    );
    // Ce qu'elle vient de créer, elle le range comme elle veut.
    let mine = w.main_task(&a, "Détail");
    w.run(&a, update(mine, under));
    // Un humain peut déléguer cette tâche précise.
    w.run(&lea, update(task, by_agent));
    w.run(&a, submit(task));
    assert_eq!(w.status(task), Status::Done);
}

#[test]
fn reopening_is_human_and_forgets_the_proofs() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let parent = w.main_task(&lea, "Objectif");
    let sub = w.child(&a, "Détail", parent);
    for task in [sub, parent] {
        w.run(&a, claim(task));
        w.run(&a, submit(task));
    }
    w.run(&lea, close(parent));
    let reopen = |task| Command::Reopen {
        task,
        reason: "Régression".into(),
    };
    assert_eq!(
        w.refused(&a, reopen(parent)),
        Refusal::HumanOnly(HumanGesture::Reopen)
    );
    assert_eq!(
        w.refused(&lea, reopen(sub)),
        Refusal::WrongStatus(Status::Done),
        "son parent est clos"
    );
    w.run(&lea, reopen(parent));
    w.run(&lea, reopen(sub));
    assert!(w.task(sub).criterion(1).unwrap().evidence.is_none());
}

// --- Modifier, annuler ---

#[test]
fn an_agent_edits_what_it_owns_and_says_why() {
    let mut w = World::new();
    let (lea, a, b) = (human(), w.session("A"), w.session("B"));
    let task = w.main_task(&lea, "Relais");
    let title = |title: &str, expected, reason: &str| Command::UpdateTask {
        task,
        patch: TaskPatch {
            title: Some(title.into()),
            ..Default::default()
        },
        expected,
        reason: reason.into(),
    };
    assert_eq!(
        w.refused(&a, title("X", None, "Plus clair")),
        Refusal::RevisionRequired { current: 1 }
    );
    assert_eq!(
        w.refused(&a, title("X", Some(1), "")),
        Refusal::ReasonRequired
    );
    w.run(&a, title("X", Some(1), "Plus clair"));
    assert_eq!(
        w.refused(&lea, title("Y", Some(1), "")),
        Refusal::RevisionConflict { current: 2 }
    );
    w.run(&a, claim(task));
    assert_eq!(
        w.refused(&b, title("Z", Some(2), "Moi aussi")),
        Refusal::NotOwner {
            owner: Some(Author::from(&a))
        }
    );
    // Les notes ne périment pas la révision lue.
    w.run(&b, note(task, "J'ai vu autre chose", ""));
    assert_eq!(w.task(task).revision, 2);
}

#[test]
fn a_changed_criterion_loses_its_proof() {
    let mut w = World::new();
    let (lea, a) = (human(), w.session("A"));
    let task = w.main_task(&lea, "Relais");
    w.run(&a, claim(task));
    let evidence = vec![proof(1, "ok")];
    w.run(&a, Command::Verify { task, evidence });
    let patch = TaskPatch {
        edit_criteria: vec![(1, "Ça marche deux fois".into())],
        ..Default::default()
    };
    let command = Command::UpdateTask {
        task,
        patch,
        expected: Some(1),
        reason: String::new(),
    };
    w.run(&lea, command);
    assert!(w.task(task).criterion(1).unwrap().evidence.is_none());
}

#[test]
fn an_agent_cancels_only_what_nobody_else_touched() {
    let mut w = World::new();
    let (lea, a, b) = (human(), w.session("A"), w.session("B"));
    let mine = w.main_task(&a, "Doublon");
    w.run(&a, cancel(mine));
    assert_eq!(w.status(mine), Status::Cancelled);

    let human_only = Refusal::HumanOnly(HumanGesture::Cancel);
    let hers = w.main_task(&lea, "Relais");
    assert_eq!(w.refused(&a, cancel(hers)), human_only);
    let shared = w.main_task(&a, "Partagée");
    w.run(&b, note(shared, "J'ai une idée", ""));
    assert_eq!(w.refused(&a, cancel(shared)), human_only);

    let parent = w.main_task(&a, "Objectif");
    let child = w.child(&b, "Détail", parent);
    assert_eq!(w.refused(&a, cancel(parent)), human_only);
    w.run(&lea, cancel(parent));
    assert_eq!(
        w.status(child),
        Status::Cancelled,
        "annulée avec son parent"
    );
}

#[test]
fn questions_belong_to_those_who_ask() {
    let mut w = World::new();
    let (lea, a, b) = (human(), w.session("A"), w.session("B"));
    let task = w.main_task(&lea, "Relais");
    w.run(&a, ask(task, "Quel format ?", false));
    assert!(!w.task(task).is_blocked(), "elle ne bloque pas");
    let withdraw = Command::WithdrawQuestion {
        question: 1,
        reason: "Trouvé dans la doc".into(),
    };
    assert_eq!(
        w.refused(&b, withdraw.clone()),
        Refusal::HumanOnly(HumanGesture::WithdrawOthersQuestion)
    );
    w.run(&a, withdraw.clone());
    assert_eq!(w.refused(&a, withdraw), Refusal::QuestionClosed(1));
}

// --- Textes ---

#[test]
fn texts_are_cleaned_and_bounded() {
    let mut w = World::new();
    let lea = human();
    let task = w.main_task(&lea, "  Relais\u{0}\r\nSMTP ");
    assert_eq!(w.task(task).title, "Relais\nSMTP");
    assert_eq!(
        w.refused(&lea, Command::CreateTasks(vec![titled(" \u{7} ")])),
        Refusal::Empty(TextField::Title)
    );
    let long = "é".repeat(2_001);
    assert_eq!(
        w.refused(&lea, note(task, &long, "")),
        Refusal::TooLong {
            field: TextField::Note,
            max: 2_000,
            actual: 2_001
        }
    );
    w.run(&lea, note(task, &long[..4_000], ""));
}

#[test]
fn dates_and_tags_have_one_spelling() {
    let mut w = World::new();
    let lea = human();
    for (date, valid) in [
        ("2028-02-29", true),
        ("2027-02-29", false),
        ("2027-13-01", false),
        ("2027-1-01", false),
        ("demain", false),
        ("2027-é-01", false),
    ] {
        let new = NewTask {
            due: Some(date.into()),
            ..titled(date)
        };
        let result = w.attempt(&lea, Command::CreateTasks(vec![new]));
        assert_eq!(result.is_ok(), valid, "{date}");
    }
    let new = NewTask {
        tags: vec!["Base  de données".into(), "base de données".into()],
        ..titled("Étiquetée")
    };
    let task = w.create(&lea, new);
    assert_eq!(w.task(task).tags.len(), 1);
}

#[test]
fn a_batch_is_all_or_nothing_and_links_forward() {
    let mut w = World::new();
    let a = w.session("A");
    let linked = |title: &str, parent, requires: &[usize]| NewTask {
        parent,
        requires: requires.iter().map(|i| Target::InBatch(*i)).collect(),
        ..titled(title)
    };
    let first = Some(Target::InBatch(0));
    let tasks = vec![
        linked("Objectif", None, &[]),
        linked("Lire", first, &[2]),
        linked("Écrire", first, &[]),
    ];
    let out = w.run(&a, Command::CreateTasks(tasks));
    let [goal, read, write] = out.created_tasks[..] else {
        panic!("three tasks");
    };
    assert_eq!(w.task(read).parent, Some(goal));
    assert!(w.task(read).requires.contains(&write));

    let count = w.project.tasks.len();
    let looped = vec![linked("Un", None, &[1]), linked("Deux", None, &[0])];
    assert!(matches!(
        w.refused(&a, Command::CreateTasks(looped)),
        Refusal::Cycle(_)
    ));
    assert_eq!(w.project.tasks.len(), count);
}

#[test]
fn similar_titles_are_found_whatever_the_accents() {
    let mut w = World::new();
    let lea = human();
    let task = w.main_task(&lea, "Conserver la file après redémarrage");
    w.main_task(&lea, "Changer le logo");
    let similar = |title: &str| {
        let found = w.project.similar_tasks(title, &Default::default());
        found.iter().map(|t| t.id).collect::<Vec<_>>()
    };
    assert_eq!(similar("Conserver file au redemarrage"), [task]);
    assert!(similar("Changer le mot de passe").is_empty());
}
