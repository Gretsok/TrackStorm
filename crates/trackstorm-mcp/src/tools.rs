//! Ce que fait chaque outil.

use crate::{
    args,
    projects::{Desk, Projects, Reply, failure},
    view::{Fields, Texts, fitting},
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::{collections::BTreeSet, path::Path};
use trackstorm_core::*;
use trackstorm_i18n::Lang;
use trackstorm_store::EventFilter;

/// Dit au moment où l'IA se met au travail : la consigne générale, lue bien avant, ne suffit pas.
const FOLLOWED: &str = "People follow this task live and see only what you write here. Send a \
    task_note as soon as each step ends, not one at the end: what you found, a first version that \
    runs (with a screenshot if it can be seen), a criterion verified (with its evidence), a problem \
    met.";
const ON_BRANCH: &str = "of the project's repository: create it if it does not exist yet. If you \
    have to use another one, give its name with task_update (branch).";
const BLOCKED: &str = "The task is blocked until a person answers. Ask the user now, in the chat \
    too, then stop working on it or take another ready task. The answer will be in task_get.";
const IN_REVIEW: &str = "Submitted. A person must now validate it in TrackStorm: tell the user. \
    Tasks that require this one can already start.";
const WAITS: &str = "Submitted. It will close by itself once what it waits for is done.";
const CLOSED: &str = "The task is closed.";
const REGISTERED: &str = "Give this session in every write. Now find your task (tasks_list) or \
    create it (tasks_create), then task_claim before you start.";

fn parse<T: DeserializeOwned>(arguments: Value) -> Reply<T> {
    serde_json::from_value(arguments)
        .or_else(|e| failure("INVALID_REQUEST", format!("Invalid arguments: {e}.")))
}

fn some(text: &str) -> Option<&str> {
    Some(text).filter(|t| !t.trim().is_empty())
}

/// Répond à un appel. `client` : le nom du programme qui parle, lu dans le protocole.
pub fn answer(projects: &mut Projects, tool: &str, arguments: Value, client: String) -> Reply {
    match tool {
        "project_overview" => {
            let args: args::Overview = parse(arguments)?;
            let session = args.session.as_deref();
            let show = |desk: &mut Desk| Ok(desk.view().overview());
            match args.project {
                Some(project) => projects.with(Some(&project), None, session, show),
                None => projects.with_each(session, show),
            }
        }
        "session_register" => {
            let args: args::Register = parse(arguments)?;
            let project = args.project.clone();
            projects.with(project.as_deref(), None, None, |desk| {
                register(desk, args, client)
            })
        }
        "tasks_list" => {
            let args: args::List = parse(arguments)?;
            let (project, session) = (args.project.clone(), args.session.clone());
            let parent = args.parent.clone();
            projects.with(
                project.as_deref(),
                parent.as_deref(),
                session.as_deref(),
                |desk| list(desk, &args),
            )
        }
        "task_get" => {
            let args: args::Get = parse(arguments)?;
            projects.with(None, Some(&args.task), args.session.as_deref(), |desk| {
                let id = desk.task(&args.task)?;
                show(desk, id, args.full)
            })
        }
        "tasks_create" => {
            let args: args::Create = parse(arguments)?;
            projects.with(args.project.as_deref(), None, Some(&args.session), |desk| {
                create(desk, &args.tasks)
            })
        }
        "task_update" => {
            let args: args::Update = parse(arguments)?;
            projects.with(None, Some(&args.task), Some(&args.session), |desk| {
                update(desk, &args)
            })
        }
        "task_claim" => {
            let args: args::Claim = parse(arguments)?;
            projects.with(None, Some(&args.task), Some(&args.session), |desk| {
                claim(desk, &args)
            })
        }
        "task_note" => {
            let args: args::Note = parse(arguments)?;
            projects.with(None, Some(&args.task), Some(&args.session), |desk| {
                note(desk, &args)
            })
        }
        "task_ask" => {
            let args: args::Ask = parse(arguments)?;
            projects.with(None, Some(&args.task), Some(&args.session), |desk| {
                ask(desk, &args)
            })
        }
        "task_submit" => {
            let args: args::Submit = parse(arguments)?;
            projects.with(None, Some(&args.task), Some(&args.session), |desk| {
                submit(desk, args.summary, &args.task, &args.evidence)
            })
        }
        "task_release" => {
            let args: args::Release = parse(arguments)?;
            projects.with(None, Some(&args.task), Some(&args.session), |desk| {
                let task = desk.task(&args.task)?;
                let handoff = args.resume_point.clone();
                desk.act(&Command::Release { task, handoff })?;
                Ok(written(desk, task).json())
            })
        }
        "plan_read" => {
            let args: args::ReadPlan = parse(arguments)?;
            let (project, session) = (args.project.as_deref(), args.session.as_deref());
            projects.with(project, None, session, |desk| Ok(desk.view().plan()))
        }
        "plan_write" => {
            let args: args::WritePlan = parse(arguments)?;
            projects.with(args.project.as_deref(), None, Some(&args.session), |desk| {
                write_plan(desk, &args)
            })
        }
        "events_list" => {
            let args: args::Events = parse(arguments)?;
            projects.with(
                args.project.as_deref(),
                args.task.as_deref(),
                args.session.as_deref(),
                |desk| events(desk, &args),
            )
        }
        other => failure("NOT_FOUND", format!("Unknown tool \"{other}\".")),
    }
}

/// Début de la réponse à une écriture : la tâche, son état et sa révision.
fn written(desk: &Desk, id: TaskId) -> Fields {
    let project = desk.project();
    let fields = Fields::default().add("task", project.task_ref(id));
    match project.task(id) {
        Some(task) => fields
            .add("state", desk.view().state(task))
            .add("revision", task.revision),
        None => fields,
    }
}

fn register(desk: &mut Desk, args: args::Register, client: String) -> Reply {
    let given = |text: &Option<String>| text.as_deref().and_then(some).map(str::to_owned);
    let declared = [
        ("model", given(&args.model)),
        ("effort", given(&args.effort)),
        ("session_id", given(&args.session_id)),
    ];
    let missing: Vec<_> = declared
        .iter()
        .filter(|(_, value)| value.is_none())
        .map(|(name, _)| *name)
        .collect();
    let [(_, model), (_, effort), (_, external_id)] = declared.clone();
    // La même conversation qui se déclare de nouveau, après un résumé par exemple, reste elle-même.
    let label = args.label.trim();
    let same = |s: &&std::sync::Arc<Session>| {
        external_id.is_some()
            && s.external_id == external_id
            && s.label == label
            && s.model == model
            && s.effort == effort
    };
    let known = desk.project().sessions.values().find(same).map(|s| s.id);
    let id = match known {
        Some(id) => id,
        None => {
            let command = Command::RegisterSession(NewSession {
                label: args.label,
                client: some(&client).map(str::to_owned),
                provider: given(&args.provider),
                model,
                effort,
                external_id,
                opened_by: desk.user.to_owned(),
            });
            let actor = Actor::Human(desk.user.to_owned());
            let done = desk.execute(&actor, &command)?;
            match done.created_session() {
                Some(id) => id,
                None => return failure("INVALID_REQUEST", "The session was not created."),
            }
        }
    };
    desk.welcome(id)?;
    desk.find_repository();
    let project = desk.project();
    let number = project.session(id).map_or(0, |s| s.number);
    let undeclared = (!missing.is_empty()).then(|| {
        let missing = missing.join(", ");
        format!("{missing}: shown as not given. Register again if you learn them; never guess.")
    });
    Ok(Fields::default()
        .add("session", format!("S{number}"))
        .add("project", format!("{} ({})", project.name, project.prefix))
        .add("repository", project.repository())
        .add("already_registered", known.map(|_| true))
        .add("undeclared", undeclared)
        .add("next", REGISTERED)
        .json())
}

fn list(desk: &mut Desk, args: &args::List) -> Reply {
    let parent = args.parent.as_deref().map(|p| desk.task(p)).transpose()?;
    let words = fold(args.words.as_deref().unwrap_or_default());
    let tag = args.tag.as_deref().map(normalize_tag);
    let (project, view, now) = (desk.project(), desk.view(), desk.now);
    let wanted = |task: &Task| match args.show.unwrap_or_default() {
        args::Show::Open => task.status.is_open(),
        args::Show::Ready => project.is_ready(task, now),
        args::Show::ToResume => project.needs_resuming(task, now) && !task.is_blocked(),
        args::Show::Blocked => task.status.is_open() && task.is_blocked(),
        args::Show::InProgress => task.status == Status::InProgress,
        args::Show::InReview => task.status == Status::InReview,
        args::Show::Closed => !task.status.is_open(),
        args::Show::All => true,
    };
    let mut found: Vec<_> = project
        .all_tasks()
        .filter(|t| wanted(t))
        .filter(|t| parent.is_none() || t.parent == parent)
        .filter(|t| tag.as_ref().is_none_or(|tag| t.tags.contains(tag)))
        .filter(|t| {
            let reference = project.task_ref(t.id);
            let group = project.group_of(t);
            let branch = view.branch(t).unwrap_or_default();
            let text = format!("{reference} {} {group} {branch} {}", t.title, t.description);
            let text = fold(&text);
            words.split_whitespace().all(|w| text.contains(w))
        })
        .collect();
    found.sort_by_key(|t| (t.priority, t.number));
    let limit = args.limit.unwrap_or(50).clamp(1, 200);
    let offset = args.offset.unwrap_or(0);
    let page = found.iter().skip(offset).take(limit);
    let mut lines: Vec<_> = page.map(|t| view.line(t)).collect();
    lines.truncate(fitting(lines.iter().map(|l| l.to_string().len())));
    let next = offset + lines.len();
    let more = (next < found.len()).then_some(next);
    Ok(Fields::default()
        .add("project", format!("{} ({})", project.name, project.prefix))
        .add("total", found.len())
        .add("tasks", lines)
        .add("next_offset", more)
        .json())
}

/// Décisions, puis messages, montrés dans une fiche : le dernier seul ne suffit pas pour reprendre
/// un travail.
const LATEST: usize = 5;

fn show(desk: &mut Desk, id: TaskId, full: bool) -> Reply {
    let mut latest = |kinds: &[&str], limit: usize| {
        let mut events = desk.events(&EventFilter {
            task: Some(id),
            kinds: kinds.iter().map(|k| (*k).to_owned()).collect(),
            newest_first: true,
            limit: limit as i64,
            ..Default::default()
        })?;
        events.reverse();
        Ok(events)
    };
    let mut decisions = latest(&["decision"], LATEST + 1)?;
    let mut messages = latest(&["message"], LATEST + 1)?;
    let events = latest(&[], if full { 50 } else { 5 })?;
    let mut older = Vec::new();
    for (kind, texts) in [("decision", &mut decisions), ("message", &mut messages)] {
        if texts.len() > LATEST {
            texts.remove(0);
            older.push(kind);
        }
    }
    let Some(task) = desk.project().task(id) else {
        return failure("NOT_FOUND", "This task does not exist.");
    };
    let texts = Texts {
        decisions: &decisions,
        messages: &messages,
        events: &events,
    };
    let mut shown = desk.view().task(task, texts, full);
    if !older.is_empty() {
        let kinds = json!(older);
        shown["older_texts"] = format!("events_list with this task and kinds={kinds}").into();
    }
    Ok(shown)
}

/// « SMTP-42 », ou « #1 » pour la première tâche du lot.
fn target(desk: &Desk, text: &str, batch: usize) -> Reply<Target> {
    let Some(rank) = text.trim().strip_prefix('#') else {
        return desk.task(text).map(Target::Task);
    };
    match rank.parse::<usize>() {
        Ok(rank) if (1..=batch).contains(&rank) => Ok(Target::InBatch(rank - 1)),
        _ => failure(
            "NOT_FOUND",
            format!("\"{text}\" is not in this call: it has {batch} tasks, from #1."),
        ),
    }
}

fn create(desk: &mut Desk, tasks: &[args::CreatedTask]) -> Reply {
    let targets = |all: &[String]| -> Reply<Vec<_>> {
        all.iter().map(|t| target(desk, t, tasks.len())).collect()
    };
    let new = |task: &args::CreatedTask| {
        let parent = task.parent.as_deref().and_then(some);
        Ok(NewTask {
            title: task.title.clone(),
            group: task.group.clone(),
            description: task.description.clone(),
            priority: task.priority.map(Into::into).unwrap_or_default(),
            due: task.due.clone().filter(|d| some(d).is_some()),
            tags: task.tags.clone(),
            criteria: task.criteria.clone(),
            parent: parent.map(|p| target(desk, p, tasks.len())).transpose()?,
            requires: targets(&task.requires)?,
            related: targets(&task.related)?,
        })
    };
    let new: Vec<_> = tasks.iter().map(new).collect::<Reply<_>>()?;
    let created = desk.act(&Command::CreateTasks(new))?.created_tasks();
    let project = desk.project();
    let all: BTreeSet<_> = created.iter().copied().collect();
    let lines = created.iter().filter_map(|id| project.task(*id)).map(|t| {
        let similar = project.similar_tasks(&t.title, &all);
        let similar = similar.into_iter().map(|s| desk.view().line(s));
        Fields::default()
            .add("task", project.task_ref(t.id))
            .add("title", t.title.as_str())
            .add("looks_like", similar.collect::<Vec<_>>())
            .add(
                "note",
                t.criteria
                    .is_empty()
                    .then_some("Without criteria, this task cannot be submitted."),
            )
            .json()
    });
    Ok(json!({ "created": lines.collect::<Vec<_>>() }))
}

fn update(desk: &mut Desk, args: &args::Update) -> Reply {
    let id = desk.task(&args.task)?;
    let parent = match args.parent.as_deref() {
        None => None,
        Some(text) => Some(some(text).map(|p| desk.task(p)).transpose()?),
    };
    let patch = TaskPatch {
        title: args.title.clone(),
        group: args.group.clone(),
        description: args.description.clone(),
        priority: args.priority.map(Into::into),
        due: args.due.as_ref().map(|d| some(d).map(str::to_owned)),
        parent,
        closer: None,
        add_tags: args.add_tags.clone(),
        remove_tags: args.remove_tags.clone(),
        add_criteria: args.add_criteria.clone(),
        edit_criteria: args
            .edit_criteria
            .iter()
            .map(|c| (c.number, c.text.clone()))
            .collect(),
        remove_criteria: args.remove_criteria.clone(),
        add_requires: desk.tasks(&args.add_requires)?,
        remove_requires: desk.tasks(&args.remove_requires)?,
        add_related: desk.tasks(&args.add_related)?,
        remove_related: desk.tasks(&args.remove_related)?,
        branch: args.branch.clone(),
    };
    let reason = args.reason.clone();
    let command = match args.cancel {
        true if patch == TaskPatch::default() => Command::Cancel { task: id, reason },
        true => return failure("INVALID_REQUEST", "Cancel alone, without other changes."),
        false => Command::UpdateTask {
            task: id,
            patch,
            expected: args.revision,
            reason,
        },
    };
    let done = desk.act(&command)?;
    let changed = !done.events.is_empty();
    Ok(written(desk, id).add("changed", changed).json())
}

fn claim(desk: &mut Desk, args: &args::Claim) -> Reply {
    let task = desk.task(&args.task)?;
    let scope = args.scope.clone();
    desk.act(&match args.role {
        args::Role::Contributor => Command::Join { task, scope },
        args::Role::Owner => Command::Claim {
            task,
            scope,
            reason: args.reason.clone(),
            branch: args.branch.clone(),
        },
    })?;
    let mut shown = show(desk, task, false)?;
    let branch = desk
        .project()
        .task(task)
        .and_then(|t| desk.view().branch(t));
    let branch = branch.map(|branch| format!("Do it on the Git branch {branch} {ON_BRANCH} "));
    shown["next"] = (branch.unwrap_or_default() + FOLLOWED).into();
    Ok(shown)
}

fn evidence(all: &[args::Evidence]) -> Vec<NewEvidence> {
    all.iter()
        .map(|e| NewEvidence {
            criterion: e.criterion,
            observed: e.observed.clone(),
            limits: e.limits.clone(),
            link: e.link.clone(),
        })
        .collect()
}

/// Lit les images avant toute écriture : une seule mauvaise, et l'appel entier est à refaire.
fn images(all: &[args::NoteImage]) -> Reply<Vec<NewImage>> {
    if all.len() > MAX_IMAGES {
        let message = format!("At most {MAX_IMAGES} images in one note.");
        return failure("INVALID_REQUEST", message);
    }
    let read = |image: &args::NoteImage| {
        if some(&image.caption).is_none() {
            return failure("INVALID_REQUEST", "Give each image a caption.");
        }
        match trackstorm_image::load(Path::new(image.path.trim())) {
            Ok(prepared) => Ok(prepared.captioned(image.caption.clone())),
            Err(error) => {
                let why = Lang::En.tr(error.key());
                let message = format!("{}: {why}. Nothing was recorded.", image.path);
                failure("INVALID_IMAGE", message)
            }
        }
    };
    all.iter().map(read).collect()
}

fn note(desk: &mut Desk, args: &args::Note) -> Reply {
    let task = desk.task(&args.task)?;
    let images = images(&args.images)?;
    let mut commands = Vec::new();
    if some(&args.decision).is_some() {
        let text = args.decision.clone();
        commands.push(("decision", Command::Decide { task, text }));
    }
    if !args.evidence.is_empty() {
        let evidence = evidence(&args.evidence);
        commands.push(("evidence", Command::Verify { task, evidence }));
    }
    if some(&args.text).is_some() {
        commands.push((
            "text",
            Command::Note {
                task,
                text: args.text.clone(),
                next_step: args.next_step.clone(),
                corrects: args.corrects,
                images,
            },
        ));
    } else if some(&args.next_step).is_some() || args.corrects.is_some() || !images.is_empty() {
        let message = "next_step, images and corrects go with text: say what was done too.";
        return failure("INVALID_REQUEST", message);
    }
    if commands.is_empty() {
        let message = "Nothing to note: give text, decision or evidence.";
        return failure("INVALID_REQUEST", message);
    }
    let (mut events, mut saved) = (Vec::new(), Vec::new());
    let mut recorded = Vec::new();
    for (name, command) in &commands {
        match desk.act(command) {
            Ok(done) => {
                recorded.push(*name);
                events.extend(done.events.iter().map(|e| e.seq));
                saved.extend(done.events.iter().flat_map(|e| {
                    match &e.body {
                        EventBody::Progress { images, .. } => &images[..],
                        _ => &[],
                    }
                    .iter()
                    .map(|i| format!("Image {}, {}×{}", i.number, i.width, i.height))
                }));
            }
            Err(mut error) => {
                // Refaire tout l'appel écrirait deux fois ce qui est passé.
                if !recorded.is_empty() {
                    let recorded = recorded.join(", ");
                    error.message += &format!(" Already recorded, do not send again: {recorded}.");
                }
                return Err(error);
            }
        }
    }
    let no_point = desk.project().task(task).is_some_and(|t| {
        t.status == Status::InProgress && t.owner().is_some_and(|p| point_is_missing(t, p))
    });
    let advice = no_point.then_some("There is no next_step yet: someone else could not resume.");
    Ok(written(desk, task)
        .add("events", events)
        .add("images", saved)
        .add("note", advice)
        .json())
}

/// Ce responsable n'a pas encore dit par où reprendre ; un point laissé par le précédent ne compte
/// pas.
pub fn point_is_missing(task: &Task, owner: &Participation) -> bool {
    let point = task.resume_point.as_ref();
    point.is_none_or(|point| point.at < owner.started_at)
}

fn ask(desk: &mut Desk, args: &args::Ask) -> Reply {
    let task = desk.task(&args.task)?;
    if let Some(question) = &args.withdraw {
        let digits = question.trim().trim_start_matches(['Q', 'q']);
        let Ok(question) = digits.parse() else {
            let message = format!("\"{question}\" is not a question. Write it like Q3.");
            return failure("NOT_FOUND", message);
        };
        let reason = args.reason.clone();
        desk.act(&Command::WithdrawQuestion { question, reason })?;
        return Ok(written(desk, task).json());
    }
    let done = desk.act(&Command::Ask {
        task,
        text: args.question.clone(),
        options: args.options.clone(),
        blocking: args.blocking,
    })?;
    let asked = done.events.iter().find_map(|e| match e.body {
        EventBody::QuestionAsked { number, .. } => Some(format!("Q{number}")),
        _ => None,
    });
    Ok(written(desk, task)
        .add("question", asked)
        .add("next", args.blocking.then_some(BLOCKED))
        .json())
}

fn submit(desk: &mut Desk, summary: String, task: &str, proofs: &[args::Evidence]) -> Reply {
    let task = desk.task(task)?;
    let evidence = evidence(proofs);
    desk.act(&Command::Submit {
        task,
        summary,
        evidence,
    })?;
    let project = desk.project();
    let next = project.task(task).map(|t| match t.status {
        Status::InReview if project.closer(t) == Closer::Human => IN_REVIEW,
        Status::InReview => WAITS,
        _ => CLOSED,
    });
    Ok(written(desk, task).add("next", next).json())
}

fn write_plan(desk: &mut Desk, args: &args::WritePlan) -> Reply {
    let done = desk.act(&Command::WritePlan {
        text: args.text.clone(),
        expected: args.revision,
        reason: args.reason.clone(),
    })?;
    let revision = desk.project().plan.as_ref().map(|p| p.seq);
    Ok(Fields::default()
        .add("changed", !done.events.is_empty())
        .add("revision", revision)
        .json())
}

fn events(desk: &mut Desk, args: &args::Events) -> Reply {
    let known = |kind: &&String| !EventBody::KINDS.contains(&kind.as_str());
    if let Some(unknown) = args.kinds.iter().find(known) {
        let all = EventBody::KINDS.join(", ");
        let message = format!("\"{unknown}\" is not a kind of event. Kinds: {all}.");
        return failure("INVALID_REQUEST", message);
    }
    let limit = args.limit.unwrap_or(30).clamp(1, 100);
    let forward = args.after.is_some() && args.before.is_none();
    let filter = EventFilter {
        task: args.task.as_deref().map(|t| desk.task(t)).transpose()?,
        after: args.after,
        before: args.before,
        kinds: args.kinds.clone(),
        newest_first: !forward,
        // Un de plus, pour savoir s'il y a une suite.
        limit: limit + 1,
    };
    let mut events = desk.events(&filter)?;
    let view = desk.view();
    // Dans l'ordre de lecture : les plus proches du point de départ d'abord.
    let mut lines: Vec<_> = events.iter().map(|e| view.event(e, usize::MAX)).collect();
    let kept = fitting(lines.iter().map(String::len)).min(limit as usize);
    let more = events.len() > kept;
    events.truncate(kept);
    lines.truncate(kept);
    let end = events.last().filter(|_| more).map(|e| e.seq);
    let (older, newer) = if forward { (None, end) } else { (end, None) };
    if !forward {
        lines.reverse();
    }
    let project = desk.project();
    Ok(Fields::default()
        .add("project", format!("{} ({})", project.name, project.prefix))
        .add("last_event", project.last_seq)
        .add("events", lines)
        .add("older", older.map(|seq| format!("before={seq}")))
        .add("newer", newer.map(|seq| format!("after={seq}")))
        .json())
}
