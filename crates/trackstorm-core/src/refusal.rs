//! Pourquoi une commande est refusée. Des valeurs, pas des phrases : chaque interface les dit dans
//! sa langue et à son public.

use crate::{id::*, model::*};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    UnknownTask,
    UnknownSession,
    /// Numéro de question.
    UnknownQuestion(i64),
    /// Numéro de critère.
    UnknownCriterion(i64),
    /// Réservé à un humain.
    HumanOnly(HumanGesture),
    /// Seul le responsable de la tâche peut le faire.
    NotOwner {
        owner: Option<Author>,
    },
    AlreadyClaimed {
        owner: Author,
        scope: String,
        presence: Presence,
    },
    /// La session n'est plus responsable : quelqu'un a repris la tâche.
    ParticipationLost {
        by: Author,
    },
    /// Le statut de la tâche ne permet pas ce geste.
    WrongStatus(Status),
    /// Il manque quelque chose ; tout est cité.
    NotReady(Vec<Obstacle>),
    /// Le texte a changé depuis la révision lue.
    RevisionConflict {
        current: i64,
    },
    /// Remplacer un texte demande de dire quelle révision on a lue.
    RevisionRequired {
        current: i64,
    },
    ReasonRequired,
    HandoffRequired,
    Empty(TextField),
    TooLong {
        field: TextField,
        max: usize,
        actual: usize,
    },
    TooMany {
        max: usize,
    },
    /// Le lien fermerait une boucle avec cette tâche.
    Cycle(TaskId),
    InvalidDate(String),
    InvalidPrefix,
    /// Ni une adresse de dépôt, ni un simple nom.
    InvalidRepository,
    /// Git, ou un terminal, comprendrait mal ce nom de branche.
    InvalidBranch,
    /// La question a déjà sa réponse, ou a été retirée.
    QuestionClosed(i64),
    /// Cet agent est parti : il ne verrait pas la demande.
    AgentGone,
    /// Image vide, ou plus lourde que [`crate::MAX_IMAGE_BYTES`].
    InvalidImage,
    /// Numéro d'une capture absente, ou déjà retirée.
    UnknownImage(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HumanGesture {
    Answer,
    Close,
    SendBack,
    Assign,
    Reopen,
    Cancel,
    ChangeCloser,
    WeakenCloser,
    ChangeProject,
    WithdrawOthersQuestion,
    Redact,
    Message,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextField {
    Name,
    Prefix,
    Goal,
    Label,
    Title,
    Group,
    Description,
    Criterion,
    Tag,
    Scope,
    Reason,
    Note,
    NextStep,
    Question,
    Option,
    Answer,
    Decision,
    Observed,
    Limits,
    Link,
    Summary,
    Comment,
    Message,
    Caption,
    Plan,
    Branch,
}

impl TextField {
    /// En caractères. Une note trop longue rend la reprise illisible, pour une IA comme pour
    /// une personne.
    pub fn max_length(self) -> usize {
        match self {
            Self::Prefix => 10,
            Self::Tag => 40,
            Self::Group => 60,
            Self::Name | Self::Label | Self::Option => 120,
            Self::Caption => 300,
            Self::Title | Self::Branch => 200,
            Self::Criterion | Self::Scope | Self::Link => 500,
            Self::Reason | Self::NextStep | Self::Question | Self::Limits | Self::Comment => 1_000,
            Self::Note
            | Self::Answer
            | Self::Decision
            | Self::Observed
            | Self::Summary
            | Self::Message => 2_000,
            Self::Goal => 4_000,
            Self::Description => 10_000,
            Self::Plan => 20_000,
        }
    }
}
