//! L'état d'un projet, tel qu'il est maintenant. Son histoire est dans les événements
//! ([`crate::event`]).

use crate::id::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

/// Millisecondes Unix. Toujours données par l'appelant : `core` ne lit jamais l'horloge.
pub type Millis = i64;
/// Numéro d'un événement dans le journal du projet.
pub type Seq = i64;

pub const MINUTE: Millis = 60_000;
/// Sans signe de vie du processus depuis ce temps, la session est partie.
pub const GONE_AFTER: Millis = 3 * MINUTE;
/// Présente, mais sans aucun appel depuis ce temps : la session est silencieuse.
pub const SILENT_AFTER: Millis = 60 * MINUTE;
/// Un agent raconte où il en est au moins aussi souvent.
pub const REPORT_EVERY: Millis = 15 * MINUTE;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Todo,
    InProgress,
    InReview,
    Done,
    Cancelled,
}

impl Status {
    pub const ALL: [Self; 5] = [
        Self::Todo,
        Self::InProgress,
        Self::InReview,
        Self::Done,
        Self::Cancelled,
    ];

    pub fn is_open(self) -> bool {
        !matches!(self, Self::Done | Self::Cancelled)
    }
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum Priority {
    P0,
    P1,
    #[default]
    P2,
    P3,
}

impl Priority {
    pub const ALL: [Self; 4] = [Self::P0, Self::P1, Self::P2, Self::P3];
}

/// Qui clôture les tâches d'un projet, sauf règle propre à une tâche.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClosingPolicy {
    /// Un humain pour les tâches principales, leur responsable pour les sous-tâches.
    #[default]
    MainTasks,
    Human,
    Agent,
}

/// Qui clôture une tâche donnée.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Closer {
    Human,
    /// Le responsable de la tâche, en la soumettant.
    Agent,
}

/// L'auteur d'un fait. Une session d'IA garde ses propres métadonnées ([`Session`]).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Author {
    Human(String),
    Agent(SessionId),
    /// Conséquence automatique d'un autre fait.
    System,
}

/// Celui qui demande une modification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Actor {
    Human(String),
    Agent(SessionId),
}

impl From<&Actor> for Author {
    fn from(actor: &Actor) -> Self {
        match actor {
            Actor::Human(name) => Self::Human(name.clone()),
            Actor::Agent(session) => Self::Agent(*session),
        }
    }
}

/// Un texte avec son auteur, son heure et l'événement où il est né.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamped {
    pub text: String,
    pub by: Author,
    pub at: Millis,
    pub seq: Seq,
}

/// Ce qu'on a observé pour un critère. Déclaré par son auteur, jamais contrôlé par TrackStorm.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub observed: String,
    /// Ce que cette preuve ne montre pas.
    pub limits: String,
    /// Rapport, commit, page : facultatif, car il peut disparaître.
    pub link: String,
    pub by: Author,
    pub at: Millis,
    pub seq: Seq,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Criterion {
    pub id: CriterionId,
    /// Numéro dans la tâche, jamais réutilisé.
    pub number: i64,
    pub text: String,
    pub evidence: Option<Evidence>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Owner,
    Contributor,
}

/// Pourquoi une participation a pris fin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// Départ volontaire.
    Left,
    /// Quelqu'un d'autre a repris la responsabilité.
    TakenOver(Author),
    /// Le contributeur est devenu responsable.
    Promoted,
    /// La tâche a été soumise, close ou annulée.
    TaskEnded,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Participation {
    pub id: ParticipationId,
    pub who: Author,
    pub role: Role,
    pub scope: String,
    pub started_at: Millis,
    pub ended: Option<(Millis, Ending)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuestionOutcome {
    Answered(Stamped),
    Withdrawn(Stamped),
}

/// Une décision ou un geste attendu d'un humain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub id: QuestionId,
    /// Numéro dans le projet : « Q3 ».
    pub number: i64,
    pub asked: Stamped,
    pub options: Vec<String>,
    pub blocking: bool,
    pub outcome: Option<QuestionOutcome>,
}

impl Question {
    pub fn is_open(&self) -> bool {
        self.outcome.is_none()
    }

    pub fn answer(&self) -> Option<&Stamped> {
        match &self.outcome {
            Some(QuestionOutcome::Answered(answer)) => Some(answer),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub id: TaskId,
    /// Numéro dans le projet : « SMTP-42 ».
    pub number: i64,
    pub parent: Option<TaskId>,
    pub title: String,
    /// Rubrique du tableau, ou vide : voir [`Project::group_of`].
    pub group: String,
    pub description: String,
    pub status: Status,
    pub priority: Priority,
    pub tags: BTreeSet<String>,
    /// `AAAA-MM-JJ`.
    pub due: Option<String>,
    /// Remplace la règle du projet. Fixé par un humain seulement.
    pub closer: Option<Closer>,
    pub criteria: Vec<Criterion>,
    pub next_criterion: i64,
    pub requires: BTreeSet<TaskId>,
    pub related: BTreeSet<TaskId>,
    pub participations: Vec<Participation>,
    pub questions: Vec<Question>,
    pub created_by: Author,
    pub created_at: Millis,
    pub updated_at: Millis,
    pub closed_at: Option<Millis>,
    /// Augmente quand le titre, la description ou un critère change.
    pub revision: i64,
    /// Quelqu'un d'autre que son créateur l'a modifiée.
    pub touched_by_others: bool,
    pub last_decision: Option<Stamped>,
    /// Par où continuer : dernier point de reprise ou dernière « prochaine étape ».
    pub resume_point: Option<Stamped>,
    /// Résumé de la dernière soumission ou de la clôture.
    pub summary: Option<Stamped>,
    /// Dernier compte rendu : ce qui se passe sur la tâche, en une phrase.
    pub last_report: Option<Stamped>,
    /// Sa branche Git, ou vide : voir [`Project::branch_of`].
    pub branch: String,
}

impl Task {
    /// Par où continuer, tant qu'il reste quelque chose à faire. Une fois la tâche soumise, la
    /// dernière étape annoncée est faite : la redire ferait croire le contraire.
    pub fn next_step(&self) -> Option<&Stamped> {
        let to_do = matches!(self.status, Status::Todo | Status::InProgress);
        self.resume_point.as_ref().filter(|_| to_do)
    }

    pub fn owner(&self) -> Option<&Participation> {
        self.active_participations().find(|p| p.role == Role::Owner)
    }

    /// Le responsable, ou le dernier à l'avoir été : une tâche soumise n'a plus de responsable,
    /// mais on veut encore savoir qui l'a faite.
    pub fn last_owner(&self) -> Option<&Author> {
        let owners = self.participations.iter().rev();
        let mut owners = owners.filter(|p| p.role == Role::Owner);
        self.owner().or_else(|| owners.next()).map(|p| &p.who)
    }

    pub fn active_participations(&self) -> impl Iterator<Item = &Participation> {
        self.participations.iter().filter(|p| p.ended.is_none())
    }

    pub fn participation_of(&self, who: &Author) -> Option<&Participation> {
        self.active_participations().find(|p| p.who == *who)
    }

    pub fn open_questions(&self) -> impl Iterator<Item = &Question> {
        self.questions.iter().filter(|q| q.is_open())
    }

    /// Une question bloquante attend sa réponse.
    pub fn is_blocked(&self) -> bool {
        self.status.is_open() && self.open_questions().any(|q| q.blocking)
    }

    /// Critères vérifiés, et leur total. Personne ne saisit de pourcentage.
    pub fn progress(&self) -> (usize, usize) {
        let verified = self.criteria.iter().filter(|c| c.evidence.is_some());
        (verified.count(), self.criteria.len())
    }

    pub fn criterion(&self, number: i64) -> Option<&Criterion> {
        self.criteria.iter().find(|c| c.number == number)
    }
}

/// Une session d'IA. Ce qu'elle dit d'elle-même est déclaré, jamais vérifié.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: SessionId,
    /// Numéro dans le projet : « S17 ».
    pub number: i64,
    pub label: String,
    /// Nom du client IA, lu dans le protocole.
    pub client: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// Identifiant que la session a chez son client.
    pub external_id: Option<String>,
    /// Personne sur le poste de qui la session tourne.
    pub opened_by: String,
    pub created_at: Millis,
    /// Dernier signe de vie du processus. Tenu hors du journal.
    pub last_seen: Millis,
    /// Dernier appel de l'IA. Tenu hors du journal.
    pub last_active: Millis,
    /// Départ annoncé.
    pub ended_at: Option<Millis>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    Active,
    /// Son processus vit, mais elle n'appelle plus.
    Silent,
    Gone,
}

impl Session {
    pub fn presence(&self, now: Millis) -> Presence {
        if self.ended_at.is_some() || now - self.last_seen > GONE_AFTER {
            Presence::Gone
        } else if now - self.last_active > SILENT_AFTER {
            Presence::Silent
        } else {
            Presence::Active
        }
    }
}

/// Un projet entier, sans son journal. Se copie à peu de frais : les tâches sont partagées.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    /// Lettres et chiffres en majuscules, devant le numéro des tâches.
    pub prefix: String,
    pub goal: String,
    /// Le plan partagé. L'événement qui l'a écrit lui sert de révision.
    pub plan: Option<Stamped>,
    /// Son dépôt Git ([`crate::normalize_repository`]). `None` : personne ne l'a dit ; vide : une
    /// personne a dit qu'il n'y en a pas.
    pub repository: Option<String>,
    pub policy: ClosingPolicy,
    pub created_at: Millis,
    pub next_task: i64,
    pub next_question: i64,
    pub next_session: i64,
    pub next_image: i64,
    /// Dernier événement du journal.
    pub last_seq: Seq,
    pub tasks: BTreeMap<TaskId, Arc<Task>>,
    pub sessions: BTreeMap<SessionId, Arc<Session>>,
}

/// Ce qui empêche une tâche de démarrer, d'être soumise ou d'être clôturée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    /// Une question bloquante attend sa réponse.
    Question(i64),
    /// Un prérequis n'est pas assez avancé.
    Prerequisite(TaskId),
    /// Un prérequis est annulé : il faut retirer le lien ou le remplacer.
    CancelledPrerequisite(TaskId),
    OpenChild(TaskId),
    NoCriteria,
    MissingEvidence(i64),
}

impl Project {
    pub fn task(&self, id: TaskId) -> Option<&Task> {
        self.tasks.get(&id).map(Arc::as_ref)
    }

    pub fn task_by_number(&self, number: i64) -> Option<&Task> {
        self.all_tasks().find(|t| t.number == number)
    }

    pub fn all_tasks(&self) -> impl Iterator<Item = &Task> {
        self.tasks.values().map(Arc::as_ref)
    }

    pub fn session(&self, id: SessionId) -> Option<&Session> {
        self.sessions.get(&id).map(Arc::as_ref)
    }

    pub fn session_by_number(&self, number: i64) -> Option<&Session> {
        self.sessions
            .values()
            .map(Arc::as_ref)
            .find(|s| s.number == number)
    }

    pub fn question(&self, number: i64) -> Option<(&Task, &Question)> {
        self.all_tasks()
            .find_map(|t| Some((t, t.questions.iter().find(|q| q.number == number)?)))
    }

    /// « SMTP-42 ».
    pub fn task_ref(&self, id: TaskId) -> String {
        match self.task(id) {
            Some(task) => format!("{}-{}", self.prefix, task.number),
            None => id.to_string(),
        }
    }

    pub fn children(&self, id: TaskId) -> impl Iterator<Item = &Task> {
        self.all_tasks().filter(move |t| t.parent == Some(id))
    }

    /// Tâches qui ont `id` pour prérequis.
    pub fn dependents(&self, id: TaskId) -> impl Iterator<Item = &Task> {
        self.all_tasks().filter(move |t| t.requires.contains(&id))
    }

    /// La rubrique où ranger la tâche : la sienne, sinon celle de son parent.
    pub fn group_of<'a>(&'a self, task: &'a Task) -> &'a str {
        self.own_or_inherited(task, |t| &t.group)
    }

    fn own_or_inherited<'a>(&'a self, task: &'a Task, read: fn(&Task) -> &String) -> &'a str {
        let mut task = task;
        while read(task).is_empty() {
            match task.parent.and_then(|id| self.task(id)) {
                Some(parent) => task = parent,
                None => break,
            }
        }
        read(task)
    }

    /// Le dépôt Git du projet, s'il en a un. Sans lui, les branches ne se montrent pas.
    pub fn repository(&self) -> Option<&str> {
        self.repository.as_deref().filter(|r| !r.is_empty())
    }

    /// La branche où se fait la tâche : la sienne, sinon celle de son parent. Vide : aucune.
    pub fn branch_of<'a>(&'a self, task: &'a Task) -> &'a str {
        self.own_or_inherited(task, |t| &t.branch)
    }

    pub fn closer(&self, task: &Task) -> Closer {
        self.closer_with_parent(task, task.parent)
    }

    /// Qui clôturerait `task` si son parent était `parent`.
    pub(crate) fn closer_with_parent(&self, task: &Task, parent: Option<TaskId>) -> Closer {
        task.closer.unwrap_or(match self.policy {
            ClosingPolicy::Human => Closer::Human,
            ClosingPolicy::Agent => Closer::Agent,
            ClosingPolicy::MainTasks if parent.is_none() => Closer::Human,
            ClosingPolicy::MainTasks => Closer::Agent,
        })
    }

    fn blocking_questions(task: &Task) -> impl Iterator<Item = Obstacle> {
        task.open_questions()
            .filter(|q| q.blocking)
            .map(|q| Obstacle::Question(q.number))
    }

    fn prerequisites_below<'a>(
        &'a self,
        task: &'a Task,
        enough: fn(Status) -> bool,
    ) -> impl Iterator<Item = Obstacle> + 'a {
        task.requires.iter().filter_map(move |id| {
            let status = self.task(*id)?.status;
            match status {
                Status::Cancelled => Some(Obstacle::CancelledPrerequisite(*id)),
                _ if enough(status) => None,
                _ => Some(Obstacle::Prerequisite(*id)),
            }
        })
    }

    /// Un prérequis soumis suffit pour démarrer : sinon un agent s'arrêterait à chaque validation.
    pub fn obstacles_to_start(&self, task: &Task) -> Vec<Obstacle> {
        let enough = |s| matches!(s, Status::InReview | Status::Done);
        Self::blocking_questions(task)
            .chain(self.prerequisites_below(task, enough))
            .collect()
    }

    /// Ce qui manque pour soumettre, une fois `proven` (numéros de critères) prouvés.
    pub fn obstacles_to_submit(&self, task: &Task, proven: &BTreeSet<i64>) -> Vec<Obstacle> {
        let mut all: Vec<_> = Self::blocking_questions(task).collect();
        all.extend(self.open_children(task.id));
        if task.criteria.is_empty() {
            all.push(Obstacle::NoCriteria);
        }
        let missing = |c: &&Criterion| c.evidence.is_none() && !proven.contains(&c.number);
        all.extend(
            task.criteria
                .iter()
                .filter(missing)
                .map(|c| Obstacle::MissingEvidence(c.number)),
        );
        all
    }

    pub fn obstacles_to_close(&self, task: &Task) -> Vec<Obstacle> {
        Self::blocking_questions(task)
            .chain(self.prerequisites_below(task, |s| s == Status::Done))
            .chain(self.open_children(task.id))
            .collect()
    }

    fn open_children(&self, id: TaskId) -> impl Iterator<Item = Obstacle> {
        self.children(id)
            .filter(|c| c.status.is_open())
            .map(|c| Obstacle::OpenChild(c.id))
    }

    /// Présence du responsable : `None` sans responsable, toujours active pour un humain.
    pub fn owner_presence(&self, task: &Task, now: Millis) -> Option<Presence> {
        Some(match &task.owner()?.who {
            Author::Agent(id) => self
                .session(*id)
                .map_or(Presence::Gone, |s| s.presence(now)),
            _ => Presence::Active,
        })
    }

    /// Commencée, mais plus personne ne s'en occupe.
    pub fn needs_resuming(&self, task: &Task, now: Millis) -> bool {
        task.status == Status::InProgress
            && self.owner_presence(task, now) != Some(Presence::Active)
    }

    /// Une IA peut s'en saisir maintenant.
    pub fn is_ready(&self, task: &Task, now: Millis) -> bool {
        match task.status {
            // Confiée à un agent parti avant de commencer, elle est de nouveau libre.
            Status::Todo => {
                self.owner_presence(task, now) != Some(Presence::Active)
                    && self.obstacles_to_start(task).is_empty()
            }
            Status::InProgress => self.needs_resuming(task, now) && !task.is_blocked(),
            _ => false,
        }
    }

    /// Les tâches que cette session mène sans avoir rien raconté depuis [`REPORT_EVERY`], et depuis
    /// combien de temps. Une tâche bloquée attend une personne : il n'y a rien à raconter.
    pub fn late_reports(&self, me: SessionId, now: Millis) -> Vec<(&Task, Millis)> {
        let me = Author::Agent(me);
        let silence = |task: &Task| {
            let since = task.owner().filter(|p| p.who == me)?.started_at;
            let report = task.last_report.iter().filter(|r| r.by == me);
            let answers = task.questions.iter().filter_map(Question::answer);
            let latest = report.chain(answers).map(|s| s.at).fold(since, Millis::max);
            Some(now - latest)
        };
        self.all_tasks()
            .filter(|t| t.status == Status::InProgress && !t.is_blocked())
            .filter_map(|t| Some((t, silence(t)?)))
            .filter(|(_, silence)| *silence > REPORT_EVERY)
            .collect()
    }
}
