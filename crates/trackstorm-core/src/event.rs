//! Le journal : ce qui s'est passé, dans l'ordre. On n'y réécrit rien, sauf le retrait d'un texte.

use crate::{id::*, model::*};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub seq: Seq,
    pub at: Millis,
    pub by: Author,
    pub task: Option<TaskId>,
    pub body: EventBody,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Name,
    Goal,
    Policy,
    Title,
    Group,
    Description,
    Priority,
    Due,
    Parent,
    Closer,
    Tag,
    Criterion,
    Requires,
    Related,
    Repository,
    Branch,
}

/// Un champ modifié. Une valeur vide : ajouté, ou retiré.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldChange {
    pub field: Field,
    /// Numéro du critère.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<i64>,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFormat {
    Png,
    Jpeg,
}

/// Une capture jointe à un compte rendu. Ses octets sont rangés à part : l'état et le journal
/// restent légers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Image {
    /// Numéro dans le projet, jamais réutilisé.
    pub number: i64,
    pub caption: String,
    pub format: ImageFormat,
    pub width: i64,
    pub height: i64,
    pub bytes: i64,
    /// Retirée par une personne : ses octets n'existent plus.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
}

/// Le nom de chaque variante et de chaque champ est écrit en base : les changer change le format.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EventBody {
    ProjectCreated {
        name: String,
    },
    ProjectChanged {
        changes: Vec<FieldChange>,
        reason: String,
    },
    /// Une version du plan partagé, en entier : on peut toujours la retrouver. Aucune liste ne la
    /// montre, car une IA ne lit le plan que si on le lui demande.
    PlanWritten {
        text: String,
        reason: String,
    },
    SessionRegistered {
        session: SessionId,
    },
    TaskCreated {
        title: String,
    },
    TaskChanged {
        changes: Vec<FieldChange>,
        reason: String,
    },
    /// Responsabilité prise, ou reprise à `from`.
    Claimed {
        scope: String,
        from: Option<Author>,
        reason: String,
        /// La branche, si elle vient d'être donnée.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        branch: String,
    },
    Joined {
        scope: String,
    },
    /// Confiée à quelqu'un par un humain.
    Assigned {
        to: Author,
        from: Option<Author>,
        reason: String,
    },
    Left {
        role: Role,
        /// Point de reprise.
        handoff: String,
    },
    Progress {
        text: String,
        next_step: String,
        corrects: Option<Seq>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        images: Vec<Image>,
    },
    /// Une personne a écrit à l'agent.
    Message {
        text: String,
    },
    Decision {
        text: String,
        question: Option<i64>,
    },
    QuestionAsked {
        number: i64,
        text: String,
        options: Vec<String>,
        blocking: bool,
    },
    QuestionWithdrawn {
        number: i64,
        reason: String,
    },
    Verified {
        criterion: i64,
        observed: String,
        limits: String,
        link: String,
    },
    Submitted {
        summary: String,
    },
    Closed {
        comment: String,
    },
    SentBack {
        reason: String,
        /// Critères dont la preuve est refusée.
        criteria: Vec<i64>,
    },
    Cancelled {
        reason: String,
    },
    Reopened {
        reason: String,
    },
    /// Un texte a été retiré du projet entier. Ne dit pas lequel.
    Redacted {
        places: i64,
        reason: String,
    },
    /// Une capture a été retirée du projet.
    ImageRemoved {
        number: i64,
        reason: String,
    },
}

impl EventBody {
    /// Le nom écrit en base, qui sert aussi de filtre.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::ProjectCreated { .. } => "project_created",
            Self::ProjectChanged { .. } => "project_changed",
            Self::PlanWritten { .. } => "plan_written",
            Self::SessionRegistered { .. } => "session_registered",
            Self::TaskCreated { .. } => "task_created",
            Self::TaskChanged { .. } => "task_changed",
            Self::Claimed { .. } => "claimed",
            Self::Joined { .. } => "joined",
            Self::Assigned { .. } => "assigned",
            Self::Left { .. } => "left",
            Self::Progress { .. } => "progress",
            Self::Message { .. } => "message",
            Self::Decision { .. } => "decision",
            Self::QuestionAsked { .. } => "question_asked",
            Self::QuestionWithdrawn { .. } => "question_withdrawn",
            Self::Verified { .. } => "verified",
            Self::Submitted { .. } => "submitted",
            Self::Closed { .. } => "closed",
            Self::SentBack { .. } => "sent_back",
            Self::Cancelled { .. } => "cancelled",
            Self::Reopened { .. } => "reopened",
            Self::Redacted { .. } => "redacted",
            Self::ImageRemoved { .. } => "image_removed",
        }
    }

    pub const KINDS: [&'static str; 23] = [
        "project_created",
        "project_changed",
        "plan_written",
        "session_registered",
        "task_created",
        "task_changed",
        "claimed",
        "joined",
        "assigned",
        "left",
        "progress",
        "message",
        "decision",
        "question_asked",
        "question_withdrawn",
        "verified",
        "submitted",
        "closed",
        "sent_back",
        "cancelled",
        "reopened",
        "redacted",
        "image_removed",
    ];
}
