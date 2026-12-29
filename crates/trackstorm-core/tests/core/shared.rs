//! Ce que tout le projet partage : son plan, son dépôt Git, et la branche de chaque tâche.

use crate::fixture::*;
use trackstorm_core::*;

fn plan(text: &str, expected: Option<Seq>) -> Command {
    Command::WritePlan {
        text: text.into(),
        expected,
        reason: "Le but a changé".into(),
    }
}

fn link(repository: &str) -> Command {
    Command::LinkRepository {
        repository: repository.into(),
    }
}

fn on_branch(task: TaskId, branch: &str) -> Command {
    Command::Claim {
        task,
        scope: String::new(),
        reason: String::new(),
        branch: branch.into(),
    }
}

const GITHUB: &str = "https://github.com/exemple/relais";

// --- Plan ---

#[test]
fn a_plan_is_replaced_only_by_someone_who_read_it() {
    let mut w = World::new();
    let agent = w.session("A");
    assert_eq!(w.project.plan, None);
    w.run(&agent, plan("# Étapes\n1. La file", None));
    let first = w.project.plan.clone().unwrap();
    assert_eq!(first.text, "# Étapes\n1. La file");
    assert_eq!((first.seq, first.at), (w.project.last_seq, w.now));

    let current = first.seq;
    let refusal = w.refused(&agent, plan("Autre", None));
    assert_eq!(refusal, Refusal::RevisionRequired { current });
    w.run(&human(), plan("Relu par Léa", Some(current)));
    let second = w.project.plan.clone().unwrap();
    assert_eq!(second.by, Author::Human("Léa".into()));
    let refusal = w.refused(&agent, plan("Autre", Some(current)));
    let current = second.seq;
    assert_eq!(refusal, Refusal::RevisionConflict { current });
}

#[test]
fn every_version_of_the_plan_stays_in_the_journal() {
    let mut w = World::new();
    w.run(&human(), plan("Un", None));
    let seq = w.project.last_seq;
    w.run(&human(), plan("Deux", Some(seq)));
    let versions: Vec<_> = w
        .journal
        .iter()
        .filter_map(|e| match &e.body {
            EventBody::PlanWritten { text, .. } => Some((e.task, text.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(versions, [(None, "Un"), (None, "Deux")]);
}

#[test]
fn a_plan_written_again_as_it_is_changes_nothing() {
    let mut w = World::new();
    w.run(&human(), plan("Un", None));
    let seq = w.project.last_seq;
    assert!(w.run(&human(), plan(" Un\n", Some(seq))).events.is_empty());
}

#[test]
fn an_agent_says_why_it_replaces_a_plan_and_never_empties_it() {
    let mut w = World::new();
    let agent = w.session("A");
    let write = |text: &str, expected| Command::WritePlan {
        text: text.into(),
        expected,
        reason: String::new(),
    };
    // Rien n'est remplacé : rien à expliquer.
    w.run(&agent, write("Un", None));
    let seq = w.project.last_seq;
    let refusal = w.refused(&agent, write("Deux", Some(seq)));
    assert_eq!(refusal, Refusal::ReasonRequired);
    let refusal = w.refused(&agent, plan("", Some(seq)));
    assert_eq!(refusal, Refusal::Empty(TextField::Plan));
    w.run(&human(), write("", Some(seq)));
    assert_eq!(w.project.plan, None);
    // Qui n'a pas vu le plan disparaître ne le remet pas sans le savoir.
    let refusal = w.refused(&agent, plan("Deux", Some(seq)));
    assert_eq!(refusal, Refusal::RevisionConflict { current: 0 });
}

#[test]
fn a_plan_has_a_length() {
    let mut w = World::new();
    let max = TextField::Plan.max_length();
    let refusal = w.refused(&human(), plan(&"é".repeat(max + 1), None));
    let (field, actual) = (TextField::Plan, max + 1);
    assert_eq!(refusal, Refusal::TooLong { field, max, actual });
}

// --- Dépôt ---

#[test]
fn a_repository_is_written_in_a_single_way_and_never_with_a_password() {
    for (given, kept) in [
        ("https://github.com/exemple/relais.git", GITHUB),
        ("https://GitHub.com/exemple/relais/", GITHUB),
        ("https://lea:ghp_secret@github.com/exemple/relais", GITHUB),
        ("git@github.com:exemple/relais.git", GITHUB),
        ("ssh://git@github.com:22/exemple/relais.git", GITHUB),
        ("github.com/exemple/relais", GITHUB),
        ("exemple/relais", GITHUB),
        (
            "git@gitlab.exemple.org:equipe/outils/relais.git",
            "https://gitlab.exemple.org/equipe/outils/relais",
        ),
        ("  Relais SMTP ", "Relais SMTP"),
        ("", ""),
    ] {
        assert_eq!(
            normalize_repository(given).as_deref(),
            Some(kept),
            "{given}"
        );
        assert_eq!(normalize_repository(kept).as_deref(), Some(kept));
    }
    // Un chemin de ce poste n'a rien à faire dans un projet partagé.
    for refused in [
        "C:\\travail\\relais.git",
        "C:/travail/relais",
        "/srv/git/relais.git",
        "../relais",
        "~/relais",
        "file:///srv/relais",
        "https://github.com",
        "https:///relais",
        "https://github.com/exemple/../relais",
        "https://github.com/exemple/re lais",
        "https://github.com/exemple/relais?token=1",
        "https://github.com/$(ls)/relais",
        "deux\nlignes",
    ] {
        assert_eq!(normalize_repository(refused), None, "{refused}");
    }
}

#[test]
fn only_a_github_repository_has_github_pages() {
    assert_eq!(github_repository(GITHUB), Some("exemple/relais"));
    for other in [
        "Relais",
        "https://gitlab.com/exemple/relais",
        "https://github.com/exemple",
        "https://github.com.exemple.org/a/b",
    ] {
        assert_eq!(github_repository(other), None, "{other}");
    }
    let page = github_branch_page(GITHUB, "smtp-1/é#2").unwrap();
    assert_eq!(page, format!("{GITHUB}/tree/smtp-1/%C3%A9%232"));
    assert_eq!(repository_label(GITHUB), "exemple/relais");
    assert_eq!(repository_label("Relais"), "Relais");
}

#[test]
fn an_agent_names_the_repository_only_if_nobody_did() {
    let mut w = World::new();
    let agent = w.session("A");
    assert_eq!(w.project.repository(), None);
    w.run(&agent, link("git@github.com:exemple/relais.git"));
    assert_eq!(w.project.repository(), Some(GITHUB));
    let refusal = w.refused(&agent, link("exemple/autre"));
    assert_eq!(refusal, Refusal::HumanOnly(HumanGesture::ChangeProject));
    // Une personne dit qu'il n'y en a pas : une IA ne le remet pas.
    w.run(&human(), link(""));
    assert_eq!(w.project.repository(), None);
    w.refused(&agent, link(GITHUB));
    let refusal = w.refused(&human(), link("C:\\travail"));
    assert_eq!(refusal, Refusal::InvalidRepository);
    let last = &w.journal.last().unwrap().body;
    let EventBody::ProjectChanged { changes, .. } = last else {
        panic!("{last:?}")
    };
    assert_eq!(changes[0].field, Field::Repository);
    assert_eq!((&*changes[0].before, &*changes[0].after), (GITHUB, ""));
}

/// Dire « aucun dépôt » compte, même quand il n'y en avait pas : sinon une IA en mettrait un.
#[test]
fn saying_that_there_is_no_repository_is_kept() {
    let mut w = World::new();
    let agent = w.session("A");
    let out = w.run(&human(), link(""));
    assert_eq!(out.events.len(), 1);
    w.refused(&agent, link(GITHUB));
    assert!(w.run(&human(), link("")).events.is_empty());
}

// --- Branches ---

#[test]
fn a_started_task_has_a_branch_once_the_project_has_a_repository() {
    let mut w = World::new();
    let agent = w.session("A");
    let before = w.main_task(&agent, "Sans dépôt");
    w.run(&agent, claim(before));
    assert_eq!(w.task(before).branch, "");
    w.run(&agent, link(GITHUB));

    let id = w.main_task(&agent, "Conserver la file, même après l'arrêt !");
    assert_eq!(w.task(id).branch, "", "rien tant qu'elle n'est pas prise");
    w.run(&agent, claim(id));
    let branch = "smtp-2-conserver-la-file-meme-apres-l-arret";
    assert_eq!(w.task(id).branch, branch);
    let last = &w.journal.last().unwrap().body;
    assert!(matches!(last, EventBody::Claimed { branch: b, .. } if b == branch));

    // Qui reprend la tâche reprend sa branche.
    w.run(&agent, release(id, "La suite"));
    let other = w.session("B");
    w.run(&other, claim(id));
    assert_eq!(w.task(id).branch, branch);
    let last = &w.journal.last().unwrap().body;
    assert!(matches!(last, EventBody::Claimed { branch, .. } if branch.is_empty()));
}

#[test]
fn an_agent_can_give_its_own_branch() {
    let mut w = World::new();
    let agent = w.session("A");
    w.run(&agent, link(GITHUB));
    let id = w.main_task(&agent, "La file");
    w.run(&agent, on_branch(id, "refs/heads/claude/file-7f3"));
    assert_eq!(w.task(id).branch, "claude/file-7f3");
    // Reprendre ce qu'on tient déjà, avec une autre branche, la change.
    w.run(&agent, on_branch(id, "claude/file-8a1"));
    assert_eq!(w.task(id).branch, "claude/file-8a1");
    assert!(w.run(&agent, claim(id)).events.is_empty());
    let revision = w.task(id).revision;
    let change = |branch: &str| {
        update(
            id,
            TaskPatch {
                branch: Some(branch.into()),
                ..Default::default()
            },
        )
    };
    w.run(&agent, change("feature/file"));
    assert_eq!(w.task(id).branch, "feature/file");
    assert_eq!(w.task(id).revision, revision, "aucun texte n'a changé");
    w.run(&human(), change(""));
    assert_eq!(w.task(id).branch, "");
}

/// Un nom de branche finit dans une ligne de commande : rien qui puisse y faire autre chose.
#[test]
fn a_branch_name_is_only_a_name() {
    let mut w = World::new();
    let id = w.main_task(&human(), "La file");
    for refused in [
        "-force", "a b", "a..b", "a;ls", "$(ls)", "`ls`", "a|b", "a&b", "a>b", "a\"b", "a'b",
        "a\\b", "a~1", "a^", "a:b", "a?", "a*", "a[b", "a{b}", "/a", "a/", "a//b", ".a", "a/.b",
        "a.", "a.lock", "a.lock/b", "@", "a\nb", "%PATH%", "!a",
    ] {
        let refusal = w.refused(&human(), on_branch(id, refused));
        assert_eq!(refusal, Refusal::InvalidBranch, "{refused}");
    }
    for (kept, title) in [
        ("feature/été_2.0-a+b#3", "a"),
        ("main", "b"),
        ("v1@x=2", "c"),
    ] {
        let id = w.main_task(&human(), title);
        w.run(&human(), on_branch(id, kept));
        assert_eq!(w.task(id).branch, kept);
    }
}

#[test]
fn a_subtask_is_done_on_the_branch_of_its_parent() {
    let mut w = World::new();
    let agent = w.session("A");
    w.run(&agent, link(GITHUB));
    let parent = w.main_task(&agent, "La file");
    w.run(&agent, claim(parent));
    let child = w.child(&agent, "Le format", parent);
    w.run(&agent, claim(child));
    assert_eq!(w.task(child).branch, "");
    assert_eq!(w.project.branch_of(w.task(child)), "smtp-1-la-file");
    // Un agent qui en change le dit pour cette sous-tâche seulement.
    let patch = TaskPatch {
        branch: Some("smtp-2-a-part".into()),
        ..Default::default()
    };
    w.run(&agent, update(child, patch));
    assert_eq!(w.project.branch_of(w.task(child)), "smtp-2-a-part");
    assert_eq!(w.project.branch_of(w.task(parent)), "smtp-1-la-file");
}

#[test]
fn a_text_is_recognised_in_a_name() {
    let branch = suggested_branch("SMTP", 1, "Mot de passe Été-2042");
    assert!(name_tells(&branch, "Été-2042"));
    assert!(name_tells("feature/file", "file"));
    assert!(!name_tells(&branch, "autre"));
    assert!(!name_tells(&branch, "à ?"), "trop court pour décider");
}

#[test]
fn a_suggested_branch_is_short_and_always_valid() {
    let long = "Écrire tout ce qu'il faut pour que rien ne se perde pendant la nuit";
    let name = suggested_branch("SMTP", 12, long);
    assert_eq!(name, "smtp-12-ecrire-tout-ce-qu-il-faut-pour-que-rien");
    assert_eq!(suggested_branch("SMTP", 3, "日本語 !"), "smtp-3");
    assert_eq!(suggested_branch("SMTP", 3, "Œuvre ça"), "smtp-3-uvre-ca");
    let one_word = suggested_branch("SMTP", 4, &"a".repeat(200));
    assert!(one_word.len() <= 60, "{one_word}");
}
