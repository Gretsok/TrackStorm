//! Des suites de commandes au hasard, sensées ou non : aucune ne casse une règle, et tout
//! changement laisse un événement (contrôlé par `World::attempt`).

use crate::fixture::*;
use proptest::prelude::*;
use trackstorm_core::*;

#[derive(Clone, Debug)]
struct Step {
    actor: usize,
    gesture: u8,
    task: usize,
    other: usize,
    flag: bool,
    minutes: i64,
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let step = (
        0..4usize,
        0..23u8,
        0..8usize,
        0..8usize,
        any::<bool>(),
        0..30i64,
    )
        .prop_map(|(actor, gesture, task, other, flag, minutes)| Step {
            actor,
            gesture,
            task,
            other,
            flag,
            minutes,
        });
    prop::collection::vec(step, 1..80)
}

fn command(step: &Step, task: TaskId, other: TaskId, agent: Actor) -> Command {
    let text = if step.flag { "Texte" } else { "" }.to_owned();
    let linked = |patch| update(task, patch);
    match step.gesture {
        0 => Command::CreateTasks(vec![NewTask {
            parent: step.flag.then_some(Target::Task(other)),
            ..titled("Nouvelle")
        }]),
        1 | 2 => Command::Claim {
            task,
            scope: String::new(),
            reason: text,
            branch: String::new(),
        },
        3 => Command::Join { task, scope: text },
        4 => release(task, &text),
        5 => note(task, "Note", &text),
        6 => ask(task, "Question ?", step.flag),
        7 => Command::Answer {
            question: step.other as i64,
            text: "Oui".into(),
        },
        8 => Command::WithdrawQuestion {
            question: step.other as i64,
            reason: text,
        },
        9 | 10 => submit(task),
        11 | 12 => Command::Close {
            task,
            comment: text,
        },
        13 => send_back(task, &[]),
        14 => cancel(task),
        15 => Command::Reopen {
            task,
            reason: "Encore".into(),
        },
        16 => linked(TaskPatch {
            add_requires: vec![other],
            add_related: if step.flag { vec![other] } else { Vec::new() },
            ..Default::default()
        }),
        17 => linked(TaskPatch {
            parent: Some(step.flag.then_some(other)),
            remove_related: vec![other],
            ..Default::default()
        }),
        18 => Command::Message { task, text },
        19 => Command::WritePlan {
            text,
            expected: Some(step.other as i64).filter(|n| *n > 0),
            reason: "Le but a changé".into(),
        },
        20 => Command::LinkRepository {
            repository: if step.flag { "exemple/relais" } else { "" }.into(),
        },
        21 => linked(TaskPatch {
            branch: Some(if step.flag { "file" } else { "" }.into()),
            ..Default::default()
        }),
        _ => Command::Assign {
            task,
            to: if step.flag { human() } else { agent },
            reason: text,
        },
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn no_sequence_of_commands_breaks_a_rule(steps in steps()) {
        let mut w = World::new();
        let actors = [human(), w.session("A"), w.session("B"), w.session("C")];
        w.main_task(&actors[0], "Première");
        w.main_task(&actors[1], "Deuxième");
        for step in &steps {
            w.now += step.minutes * MINUTE;
            let actor = &actors[step.actor];
            w.alive(&[actor], true);
            let ids: Vec<_> = w.project.tasks.keys().copied().collect();
            let pick = |n: usize| ids[n % ids.len()];
            let agent = actors[1 + step.other % 3].clone();
            let command = command(step, pick(step.task), pick(step.other), agent);
            let was_done = |p: &Project| {
                p.all_tasks().filter(|t| t.status == Status::Done).map(|t| t.id).collect::<Vec<_>>()
            };
            let before = was_done(&w.project);
            let project = w.project.clone();
            if w.attempt(actor, command).is_err() {
                prop_assert!(w.project == project);
                continue;
            }
            // Une IA ne clôt jamais ce qu'un humain doit clore.
            let is_agent = matches!(actor, Actor::Agent(_));
            for id in was_done(&w.project) {
                if is_agent && !before.contains(&id) {
                    prop_assert_eq!(project.closer(project.task(id).unwrap()), Closer::Agent);
                }
            }
        }
    }
}
