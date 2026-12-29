//! Tout ce qu'on peut demander à un projet, quelle que soit l'interface.

use crate::{event::ImageFormat, id::*, model::*};
use std::{fmt, sync::Arc};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewSession {
    pub label: String,
    pub client: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub external_id: Option<String>,
    pub opened_by: String,
}

/// Une tâche citée à la création : déjà là, ou plus tôt dans le même lot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Task(TaskId),
    InBatch(usize),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewTask {
    pub title: String,
    /// Rubrique du tableau. Vide : celle du parent, ou aucune.
    pub group: String,
    pub description: String,
    pub priority: Priority,
    pub due: Option<String>,
    pub tags: Vec<String>,
    pub criteria: Vec<String>,
    pub parent: Option<Target>,
    pub requires: Vec<Target>,
    pub related: Vec<Target>,
}

/// Seuls les champs donnés changent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskPatch {
    pub title: Option<String>,
    pub group: Option<String>,
    pub description: Option<String>,
    pub priority: Option<Priority>,
    pub due: Option<Option<String>>,
    pub parent: Option<Option<TaskId>>,
    pub closer: Option<Option<Closer>>,
    pub add_tags: Vec<String>,
    pub remove_tags: Vec<String>,
    pub add_criteria: Vec<String>,
    pub edit_criteria: Vec<(i64, String)>,
    pub remove_criteria: Vec<i64>,
    pub add_requires: Vec<TaskId>,
    pub remove_requires: Vec<TaskId>,
    pub add_related: Vec<TaskId>,
    pub remove_related: Vec<TaskId>,
    /// Vide : aucune à elle.
    pub branch: Option<String>,
}

impl TaskPatch {
    /// Remplace ou retire un texte existant : il faut l'avoir lu.
    pub fn replaces_text(&self) -> bool {
        self.title.is_some()
            || self.description.is_some()
            || !self.edit_criteria.is_empty()
            || !self.remove_criteria.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewEvidence {
    pub criterion: i64,
    pub observed: String,
    pub limits: String,
    pub link: String,
}

/// Une image déjà contrôlée et réduite par l'appelant : `core` ne sait pas lire une image.
#[derive(Clone, PartialEq, Eq)]
pub struct NewImage {
    pub caption: String,
    pub format: ImageFormat,
    pub width: i64,
    pub height: i64,
    pub data: Arc<[u8]>,
}

impl fmt::Debug for NewImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewImage")
            .field("caption", &self.caption)
            .field("format", &self.format)
            .field("bytes", &self.data.len())
            .finish()
    }
}

// Une commande vit seule, le temps d'un appel : sa taille n'a pas d'importance.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    RegisterSession(NewSession),
    ChangeProject {
        name: Option<String>,
        goal: Option<String>,
        policy: Option<ClosingPolicy>,
        reason: String,
    },
    /// Remplace le plan partagé du projet. Vide : le retire.
    WritePlan {
        text: String,
        /// L'événement où l'on a lu le plan. Exigé pour en remplacer un.
        expected: Option<Seq>,
        reason: String,
    },
    /// Dit quel est le dépôt Git du projet. Vide : il n'en a pas.
    LinkRepository {
        repository: String,
    },
    CreateTasks(Vec<NewTask>),
    UpdateTask {
        task: TaskId,
        patch: TaskPatch,
        /// Révision lue. Exigée pour remplacer un texte.
        expected: Option<i64>,
        reason: String,
    },
    /// Prend ou reprend la responsabilité ; démarre une tâche à faire.
    Claim {
        task: TaskId,
        scope: String,
        reason: String,
        /// Vide : celle de la tâche, ou un nom choisi ici si le projet a un dépôt.
        branch: String,
    },
    Join {
        task: TaskId,
        scope: String,
    },
    /// Confie la tâche à une personne ou à un agent, sans la démarrer.
    Assign {
        task: TaskId,
        to: Actor,
        reason: String,
    },
    /// Rend la tâche, ou la quitte.
    Release {
        task: TaskId,
        handoff: String,
    },
    Note {
        task: TaskId,
        text: String,
        next_step: String,
        corrects: Option<Seq>,
        images: Vec<NewImage>,
    },
    /// Une personne écrit à l'agent qui tient la tâche. Ce n'est pas une décision.
    Message {
        task: TaskId,
        text: String,
    },
    Decide {
        task: TaskId,
        text: String,
    },
    Verify {
        task: TaskId,
        evidence: Vec<NewEvidence>,
    },
    Ask {
        task: TaskId,
        text: String,
        options: Vec<String>,
        blocking: bool,
    },
    Answer {
        question: i64,
        text: String,
    },
    WithdrawQuestion {
        question: i64,
        reason: String,
    },
    Submit {
        task: TaskId,
        summary: String,
        evidence: Vec<NewEvidence>,
    },
    /// Un humain clôture : il valide une soumission, ou dit que c'est fait.
    Close {
        task: TaskId,
        comment: String,
    },
    SendBack {
        task: TaskId,
        reason: String,
        /// Critères dont la preuve est refusée ; vide : tous.
        criteria: Vec<i64>,
    },
    Cancel {
        task: TaskId,
        reason: String,
    },
    Reopen {
        task: TaskId,
        reason: String,
    },
}
