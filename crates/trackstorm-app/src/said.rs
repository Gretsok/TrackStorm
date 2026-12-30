//! Un événement, en mots : ce que son auteur a fait, et ce qu'il a écrit. Les mêmes phrases dans la
//! timeline, dans l'activité et dans la cellule « Dernière nouvelle ».

use crate::{snapshot::Snapshot, when};
use trackstorm_core::{
    Author, Event, EventBody, Expected, Field, FieldChange, Phase, Priority, repository_label,
};
use trackstorm_i18n::Lang;
use trackstorm_text::Phrases;

pub struct Said {
    /// « a noté une avancée ».
    pub verb: String,
    /// Vide : le verbe dit tout.
    pub text: String,
    /// Sous le texte, en plus discret : libellé et valeur.
    pub more: Vec<(String, String)>,
}

pub fn said(lang: Lang, snapshot: &Snapshot, event: &Event) -> Said {
    let phrases = Phrases {
        lang,
        project: &snapshot.project,
    };
    let mut verb = phrases.event(&event.body).headline;
    let mut more = Vec::new();
    let mut add = |key: &'static str, text: &str| {
        if !text.is_empty() {
            more.push((lang.tr(key).to_owned(), text.to_owned()));
        }
    };
    let text = match &event.body {
        EventBody::ProjectCreated { name } => name.clone(),
        EventBody::SessionRegistered { .. } => String::new(),
        // Le titre est déjà au-dessus.
        EventBody::TaskCreated { .. } => String::new(),
        EventBody::Claimed {
            scope,
            reason,
            branch,
            ..
        } => {
            add("field.branch", branch);
            add("field.reason", reason);
            scope.clone()
        }
        EventBody::Joined { scope } => scope.clone(),
        EventBody::Assigned { reason, .. } => reason.clone(),
        EventBody::Left { handoff, .. } => handoff.clone(),
        EventBody::Progress {
            text, next_step, ..
        } => {
            add("field.next_step", next_step);
            text.clone()
        }
        EventBody::Message { text } | EventBody::Decision { text, .. } => text.clone(),
        EventBody::QuestionAsked { text, options, .. } => {
            add("app.options", &options.join(" · "));
            text.clone()
        }
        EventBody::QuestionWithdrawn { reason, .. } => reason.clone(),
        EventBody::Verified {
            observed,
            limits,
            link,
            ..
        } => {
            add("field.limits", limits);
            add("field.link", link);
            observed.clone()
        }
        EventBody::Submitted { summary } => {
            for proof in snapshot.proofs_of(event) {
                let EventBody::Verified {
                    criterion,
                    observed,
                    limits,
                    ..
                } = &proof.body
                else {
                    continue;
                };
                let label = lang.tr_with("app.point_n", &[("n", &criterion.to_string())]);
                let mut text = observed.clone();
                if !limits.is_empty() {
                    let limits = lang.tr_with("app.not_shown", &[("text", limits)]);
                    text = format!("{text} ({limits})");
                }
                more.push((label, text));
            }
            summary.clone()
        }
        EventBody::Closed { comment } => comment.clone(),
        // Le plan se lit dans son onglet, jamais au fil de l'activité.
        EventBody::PlanWritten { reason, .. } => reason.clone(),
        EventBody::SentBack { reason, .. }
        | EventBody::Cancelled { reason }
        | EventBody::Reopened { reason }
        | EventBody::Redacted { reason, .. }
        | EventBody::ImageRemoved { reason, .. } => reason.clone(),
        EventBody::TaskChanged { changes, reason }
        | EventBody::ProjectChanged { changes, reason } => {
            add("field.reason", reason);
            if let [change] = &changes[..] {
                if let Some(key) = changed_key(change.field) {
                    verb = lang.tr(key).to_owned();
                }
                value(lang, change)
            } else {
                let mut names: Vec<_> = changes.iter().map(|c| field_name(lang, c)).collect();
                names.dedup();
                names.join(", ")
            }
        }
    };
    Said { verb, text, more }
}

fn changed_key(field: Field) -> Option<&'static str> {
    Some(match field {
        Field::Title => "app.changed_title",
        Field::Priority => "app.changed_priority",
        Field::Due => "app.changed_due",
        Field::Group => "app.changed_group",
        Field::Description => "app.changed_description",
        Field::Tag => "app.changed_tags",
        Field::Criterion => "app.changed_criteria",
        Field::Repository => "app.changed_repository",
        Field::Branch => "app.changed_branch",
        _ => return None,
    })
}

fn field_name(lang: Lang, change: &FieldChange) -> String {
    let key = match change.field {
        Field::Name => "field.name",
        Field::Goal => "field.goal",
        Field::Policy => "field.policy",
        Field::Title => "field.title",
        Field::Group => "field.group",
        Field::Description => "field.description",
        Field::Priority => "field.priority",
        Field::Due => "field.due",
        Field::Parent => "field.parent",
        Field::Closer => "field.closer",
        Field::Tag => "field.tag",
        Field::Criterion => "app.point",
        Field::Requires => "field.requires",
        Field::Related => "field.related",
        Field::Repository => "field.repository",
        Field::Branch => "field.branch",
    };
    lang.tr(key).to_lowercase()
}

/// La nouvelle valeur ; l'ancienne, barrée par un mot, quand il n'y a plus rien.
fn value(lang: Lang, change: &FieldChange) -> String {
    let say = |text: &str| match change.field {
        Field::Priority => Priority::ALL
            .into_iter()
            .find(|p| format!("{p:?}") == text)
            .map_or(text.to_owned(), |p| lang.tr(priority_key(p)).to_owned()),
        Field::Due => when::parse(text).map_or(text.to_owned(), |day| when::long_day(lang, day)),
        Field::Repository => repository_label(text).to_owned(),
        _ => text.to_owned(),
    };
    if change.after.is_empty() {
        return match change.field {
            Field::Due | Field::Group => lang.tr("app.nothing").to_owned(),
            // Une description effacée n'a pas à être relue en entier.
            Field::Description => String::new(),
            _ => lang.tr_with("app.removed", &[("text", &say(&change.before))]),
        };
    }
    if change.field == Field::Description {
        return String::new();
    }
    say(&change.after)
}

/// La dernière nouvelle d'une tâche, pour une cellule : ce qui a été écrit, ou ce qui a été fait.
pub fn news_line(lang: Lang, snapshot: &Snapshot, event: &Event) -> String {
    let said = said(lang, snapshot, event);
    let written = !matches!(
        event.body,
        EventBody::TaskChanged { .. } | EventBody::Assigned { .. } | EventBody::Claimed { .. }
    );
    if written && !said.text.is_empty() {
        return said.text;
    }
    let who = snapshot.short_name(&event.by);
    if said.text.is_empty() {
        format!("{who} {}", said.verb)
    } else {
        lang.tr_with(
            "app.news_change",
            &[("who", &who), ("verb", &said.verb), ("text", &said.text)],
        )
    }
}

pub fn phase_key(phase: Phase) -> &'static str {
    match phase {
        Phase::Question => "phase.question",
        Phase::Review => "phase.review",
        Phase::Stopped => "phase.stopped",
        Phase::InProgress => "phase.in_progress",
        Phase::Todo => "phase.todo",
        Phase::Done => "phase.done",
        Phase::Cancelled => "phase.cancelled",
    }
}

pub fn priority_key(priority: Priority) -> &'static str {
    match priority {
        Priority::P0 => "priority.urgent",
        Priority::P1 => "priority.high",
        Priority::P2 => "priority.normal",
        Priority::P3 => "priority.low",
    }
}

/// Barres pleines, de 1 à 4.
pub fn priority_level(priority: Priority) -> usize {
    match priority {
        Priority::P0 => 4,
        Priority::P1 => 3,
        Priority::P2 => 2,
        Priority::P3 => 1,
    }
}

/// L'état qui résume ce qu'on attend, pour sa pastille.
pub fn expected_phase(expected: Expected) -> Phase {
    match expected {
        Expected::Answer(_) => Phase::Question,
        Expected::Review => Phase::Review,
        Expected::Resume => Phase::Stopped,
        Expected::FixPrerequisite => Phase::Question,
        Expected::DoIt => Phase::Todo,
    }
}

/// Ce que l'agent est, en un mot : « Claude Code », ou son modèle.
pub fn tool_of(snapshot: &Snapshot, who: &Author) -> String {
    let Author::Agent(id) = who else {
        return String::new();
    };
    let session = snapshot.project.session(*id);
    let tool = session.and_then(|s| s.model.clone().or_else(|| s.client.clone()));
    tool.unwrap_or_default()
}
