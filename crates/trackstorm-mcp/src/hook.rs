//! Commandes pour les *hooks* de Claude Code : donner le contexte au démarrage, demander des
//! nouvelles pendant un long travail, et rappeler à la fin d'un tour une tâche laissée sans point de
//! reprise. Une consigne seule s'oublie.

use crate::{tools::point_is_missing, view::View};
use clap::ValueEnum;
use serde::Deserialize;
use serde_json::{Value, json};
use trackstorm_core::*;
use trackstorm_store::{Location, Store, StoreError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Hook {
    SessionStart,
    /// Après chaque outil : le seul moment où l'on peut parler à une IA qui travaille sans appeler
    /// TrackStorm.
    PostToolUse,
    Stop,
}

/// Ce que Claude Code écrit sur l'entrée. Les autres champs ne servent pas ici.
#[derive(Default, Deserialize)]
struct Input {
    #[serde(default)]
    session_id: String,
    /// Claude continue déjà à cause d'un rappel : ne pas insister.
    #[serde(default)]
    stop_hook_active: bool,
}

/// Ce qu'il faut écrire sur la sortie, s'il y a quelque chose à dire.
pub fn run(hook: Hook, input: &str, locations: &[Location]) -> Result<Option<Value>, StoreError> {
    let input: Input = serde_json::from_str(input).unwrap_or_default();
    if hook == Hook::Stop && input.stop_hook_active {
        return Ok(None);
    }
    let mut said = Vec::new();
    for location in locations {
        let mut store = Store::open_read_only(location)?;
        let now = store.refresh()?;
        let view = View::new(store.project(), now, None);
        let mine: Vec<_> = sessions_of(store.project(), &input.session_id).collect();
        said.extend(match hook {
            Hook::SessionStart => Some(welcome(&view, &mine, &input.session_id)),
            Hook::PostToolUse => late_reports(&view, &mine),
            Hook::Stop => reminder(&view, &mine),
        });
    }
    if said.is_empty() {
        return Ok(None);
    }
    let said = said.join("\n\n");
    Ok(Some(match hook {
        Hook::SessionStart => context("SessionStart", &said),
        Hook::PostToolUse => context("PostToolUse", &said),
        Hook::Stop => json!({"decision": "block", "reason": said}),
    }))
}

fn context(event: &str, said: &str) -> Value {
    json!({"hookSpecificOutput": {"hookEventName": event, "additionalContext": said}})
}

fn late_reports(view: &View, mine: &[&Session]) -> Option<String> {
    let late: Vec<_> = mine.iter().filter_map(|s| view.reminder(s.id)).collect();
    (!late.is_empty()).then(|| late.join(" "))
}

fn sessions_of<'a>(project: &'a Project, client_id: &'a str) -> impl Iterator<Item = &'a Session> {
    let same = |s: &&Session| !client_id.is_empty() && s.external_id.as_deref() == Some(client_id);
    project.sessions.values().map(|s| &**s).filter(same)
}

fn owned<'a>(project: &'a Project, sessions: &[&Session]) -> Vec<(&'a Task, i64)> {
    let mut all = Vec::new();
    for task in project.all_tasks() {
        let Some(Author::Agent(owner)) = task.owner().map(|p| &p.who) else {
            continue;
        };
        if let Some(session) = sessions.iter().find(|s| s.id == *owner) {
            all.push((task, session.number));
        }
    }
    all
}

fn welcome(view: &View, mine: &[&Session], client_id: &str) -> String {
    let project = view.phrases.project;
    let mut text = format!(
        "This project is followed in TrackStorm ({}, tasks {}-…) through the trackstorm MCP \
         server. Follow the instructions of that server: claim a task before working on it, tell \
         each step in plain words with a screenshot when there is something to see, submit with \
         evidence.",
        project.name, project.prefix
    );
    if mine.is_empty() {
        if !client_id.is_empty() {
            text += &format!(" When you call session_register, give session_id \"{client_id}\".");
        }
    } else {
        let names: Vec<_> = mine
            .iter()
            .map(|s| format!("S{} ({})", s.number, s.label))
            .collect();
        text += &format!(
            " This conversation already has a session: {}. Keep using it.",
            names.join(", ")
        );
    }
    for (task, session) in owned(project, mine) {
        text += &format!(
            " S{session} owns {}: read it again with task_get before you go on.",
            project.task_ref(task.id)
        );
    }
    // Des nombres et des références, pas de titres : le texte des autres n'a rien à faire ici, où
    // il passerait pour une consigne.
    let to_resume: Vec<_> = project
        .all_tasks()
        .filter(|t| project.needs_resuming(t, view.now) && !t.is_blocked())
        .map(|t| project.task_ref(t.id))
        .collect();
    if !to_resume.is_empty() {
        text += &format!(" Started, with nobody on it: {}.", to_resume.join(", "));
    }
    text
}

fn reminder(view: &View, mine: &[&Session]) -> Option<String> {
    let project = view.phrases.project;
    let forgotten: Vec<_> = owned(project, mine)
        .into_iter()
        .filter(|(task, _)| {
            task.status == Status::InProgress
                && task.owner().is_some_and(|p| point_is_missing(task, p))
        })
        .map(|(task, session)| format!("{} (S{session})", project.task_ref(task.id)))
        .collect();
    if forgotten.is_empty() {
        return None;
    }
    Some(format!(
        "TrackStorm: {} is in progress and does not say where to resume. Before you stop, call \
         task_note with what was done and next_step, or task_submit, or task_release.",
        forgotten.join(", ")
    ))
}
