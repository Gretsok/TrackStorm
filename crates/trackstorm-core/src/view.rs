//! Ce qu'on tire de l'état pour répondre aux questions d'une personne ou d'une IA.

use crate::{id::TaskId, model::*};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Ce qu'on attend d'une personne.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Expected {
    /// Répondre à cette question.
    Answer(i64),
    /// Contrôler les preuves, puis valider ou renvoyer.
    Review,
    /// Un prérequis est annulé : retirer le lien ou le remplacer.
    FixPrerequisite,
    /// Faire cette tâche, qui lui est confiée.
    DoIt,
    /// Relancer une IA : plus personne ne s'en occupe.
    Resume,
}

/// Ce qu'une tâche montre à une personne. Déduit du statut, des questions et de la présence du
/// responsable, jamais enregistré. L'ordre est celui du tri par état : ce qui attend d'abord.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Une question bloquante attend sa réponse.
    Question,
    Review,
    /// Commencée, mais plus personne ne s'en occupe.
    Stopped,
    InProgress,
    Todo,
    Done,
    Cancelled,
}

impl Phase {
    pub const ALL: [Self; 7] = [
        Self::Question,
        Self::Review,
        Self::Stopped,
        Self::InProgress,
        Self::Todo,
        Self::Done,
        Self::Cancelled,
    ];

    /// Un geste d'une personne la fait avancer.
    pub fn is_waiting(self) -> bool {
        matches!(self, Self::Question | Self::Review | Self::Stopped)
    }
}

#[derive(Clone, Debug)]
pub struct InboxItem<'a> {
    pub task: &'a Task,
    pub expected: Expected,
    /// Depuis quand cela attend.
    pub since: Millis,
}

impl Project {
    pub fn phase(&self, task: &Task, now: Millis) -> Phase {
        match task.status {
            Status::Done => Phase::Done,
            Status::Cancelled => Phase::Cancelled,
            _ if task.is_blocked() => Phase::Question,
            Status::InReview => Phase::Review,
            Status::InProgress if self.needs_resuming(task, now) => Phase::Stopped,
            Status::InProgress => Phase::InProgress,
            Status::Todo => Phase::Todo,
        }
    }

    /// « À moi de jouer » : ce qui attend un geste de `me`, le plus pressé d'abord.
    pub fn inbox(&self, me: &str, now: Millis) -> Vec<InboxItem<'_>> {
        let expected = |task| self.expected(task, me, now);
        let mut all: Vec<_> = self.all_tasks().flat_map(expected).collect();
        all.sort_by_key(|i| (i.expected.rank(), i.task.priority, i.since, i.task.number));
        all
    }

    /// Ce qu'une seule tâche attend de `me`.
    pub fn expected<'a>(&self, task: &'a Task, me: &str, now: Millis) -> Vec<InboxItem<'a>> {
        let mut all = Vec::new();
        if !task.status.is_open() {
            return all;
        }
        let mut add = |expected, since| {
            all.push(InboxItem {
                task,
                expected,
                since,
            });
        };
        for question in task.open_questions() {
            add(Expected::Answer(question.number), question.asked.at);
        }
        let submitted = task.summary.as_ref().map_or(task.updated_at, |s| s.at);
        // Une validation encore impossible n'est pas à faire : le prérequis, lui, est listé.
        if task.status == Status::InReview
            && self.closer(task) == Closer::Human
            && self.obstacles_to_close(task).is_empty()
        {
            add(Expected::Review, submitted);
        }
        let cancelled = |id: &TaskId| self.task(*id).filter(|t| t.status == Status::Cancelled);
        if let Some(prerequisite) = task.requires.iter().find_map(cancelled) {
            let since = prerequisite.closed_at.unwrap_or(prerequisite.updated_at);
            add(Expected::FixPrerequisite, since);
        }
        match task.owner() {
            Some(p) if matches!(&p.who, Author::Human(name) if name == me) => {
                add(Expected::DoIt, p.started_at);
            }
            _ if self.needs_resuming(task, now) && !task.is_blocked() => {
                add(Expected::Resume, self.last_sign_of_life(task));
            }
            _ => {}
        }
        all
    }

    fn last_sign_of_life(&self, task: &Task) -> Millis {
        match task.owner().map(|p| &p.who) {
            Some(Author::Agent(id)) => self.session(*id).map_or(task.updated_at, |s| s.last_active),
            _ => task.updated_at,
        }
    }

    /// Tâches ouvertes dont le titre ressemble à `title`, les plus proches d'abord.
    pub fn similar_tasks(&self, title: &str, except: &BTreeSet<TaskId>) -> Vec<&Task> {
        let words = significant_words(title);
        if words.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<_> = self
            .all_tasks()
            .filter(|t| t.status.is_open() && !except.contains(&t.id))
            .filter_map(|task| {
                let others = significant_words(&task.title);
                let common = words.intersection(&others).count();
                let all = words.union(&others).count();
                // La moitié des mots en commun : assez pour attirer l'œil, sans tout signaler.
                (common * 2 >= all).then_some((common * 100 / all, task))
            })
            .collect();
        found.sort_by_key(|(score, task)| (std::cmp::Reverse(*score), task.number));
        found.into_iter().map(|(_, task)| task).take(5).collect()
    }
}

impl Expected {
    /// Ce qui bloque une IA passe avant ce qui peut attendre.
    fn rank(self) -> u8 {
        match self {
            Self::Answer(_) => 0,
            Self::Review => 1,
            Self::FixPrerequisite => 2,
            Self::DoIt => 3,
            Self::Resume => 4,
        }
    }
}

/// Texte comparable : minuscules, sans accents.
pub fn fold(text: &str) -> String {
    let plain = |c: char| match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' | 'í' => 'i',
        'ô' | 'ö' | 'ó' | 'õ' => 'o',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    };
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase());
        } else {
            out.extend(c.to_lowercase().map(plain));
        }
    }
    out
}

/// Mots d'au moins trois lettres, sans les plus courants.
fn significant_words(text: &str) -> BTreeSet<String> {
    const COMMON: [&str; 20] = [
        "les", "des", "une", "aux", "sur", "par", "pour", "dans", "avec", "sans", "est", "que",
        "qui", "apres", "avant", "the", "and", "for", "with", "from",
    ];
    fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3 && !COMMON.contains(w))
        .map(str::to_owned)
        .collect()
}
