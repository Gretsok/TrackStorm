//! Ce que l'IA lit. Du JSON : le texte écrit par d'autres y reste entre guillemets, donc distinct
//! de ce que dit le serveur. Un champ vide n'est pas envoyé.

use serde_json::{Map, Value, json};
use trackstorm_core::*;
use trackstorm_i18n::Lang;
use trackstorm_text::{Phrases, policy_text, presence_text, relative_time, role_text};

/// Lignes par rubrique dans la vue d'ensemble.
const OVERVIEW_LINES: usize = 10;
/// Sous-tâches citées dans une fiche.
const CHILDREN: usize = 30;
/// Caractères gardés d'un texte secondaire (preuve, événement), sauf dans une fiche complète.
const EXCERPT: usize = 400;
/// La même chose quand la fiche reste trop longue.
const SHORT_EXCERPT: usize = 100;
/// Taille d'une page de tâches ou d'événements, en octets. Les clients IA coupent ou mettent de
/// côté les réponses trop longues ; mieux vaut une page de plus.
pub const PAGE: usize = 30_000;

/// Combien de ces éléments tiennent dans une page ; toujours au moins un.
pub fn fitting(sizes: impl Iterator<Item = usize>) -> usize {
    let mut total = 0;
    let fits = |size: &usize| {
        total += size;
        total <= PAGE
    };
    sizes.take_while(fits).count().max(1)
}

/// Ce que le journal ajoute à une fiche : les derniers de chaque sorte, du plus ancien au plus
/// récent.
#[derive(Clone, Copy)]
pub struct Texts<'a> {
    pub decisions: &'a [Event],
    /// Ce que des personnes ont écrit à l'agent.
    pub messages: &'a [Event],
    pub events: &'a [Event],
}

#[derive(Clone, Copy)]
pub struct View<'a> {
    pub phrases: Phrases<'a>,
    pub now: Millis,
    /// Pour qui on écrit, si on le sait.
    pub me: Option<SessionId>,
}

/// Un objet JSON sans les champs vides.
#[derive(Default)]
pub struct Fields(Map<String, Value>);

impl Fields {
    pub fn add(mut self, name: &str, value: impl Into<Value>) -> Self {
        let value = value.into();
        let empty = match &value {
            Value::Null => true,
            Value::String(text) => text.is_empty(),
            Value::Array(all) => all.is_empty(),
            Value::Object(all) => all.is_empty(),
            _ => false,
        };
        if !empty {
            self.0.insert(name.to_owned(), value);
        }
        self
    }

    pub fn json(self) -> Value {
        Value::Object(self.0)
    }
}

/// Coupe un texte trop long pour une ligne.
fn shortened(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

impl<'a> View<'a> {
    pub fn new(project: &'a Project, now: Millis, me: Option<SessionId>) -> Self {
        let lang = Lang::En;
        Self {
            phrases: Phrases { lang, project },
            now,
            me,
        }
    }

    fn project(&self) -> &'a Project {
        self.phrases.project
    }

    fn ago(&self, then: Millis) -> String {
        relative_time(Lang::En, self.now, then)
    }

    pub fn state(&self, task: &Task) -> &'static str {
        match task.status {
            Status::Todo if task.is_blocked() => "blocked",
            Status::InProgress if task.is_blocked() => "blocked",
            Status::InProgress if self.project().needs_resuming(task, self.now) => "to_resume",
            Status::Todo => "todo",
            Status::InProgress => "in_progress",
            Status::InReview => "in_review",
            Status::Done => "done",
            Status::Cancelled => "cancelled",
        }
    }

    fn person(&self, author: &Author) -> String {
        let name = self.phrases.author(author);
        match (author, self.me) {
            (Author::Agent(id), Some(me)) if *id == me => format!("you, {name}"),
            _ => name,
        }
    }

    /// « Agent A (S1), gone ».
    fn participant(&self, participation: &Participation) -> String {
        let name = self.person(&participation.who);
        match &participation.who {
            Author::Agent(id) => match self.project().session(*id) {
                Some(session) => {
                    let presence = presence_text(Lang::En, session.presence(self.now));
                    format!("{name}, {presence}")
                }
                None => name,
            },
            _ => name,
        }
    }

    fn named(&self, id: TaskId) -> String {
        let Some(task) = self.project().task(id) else {
            return String::new();
        };
        let state = self.state(task);
        format!("{} [{state}] {}", self.project().task_ref(id), task.title)
    }

    fn obstacles(&self, obstacles: Vec<Obstacle>) -> Vec<String> {
        let all = obstacles.into_iter();
        all.map(|o| self.phrases.obstacle(o)).collect()
    }

    /// La branche de la tâche, si le projet a un dépôt.
    pub fn branch(&self, task: &'a Task) -> Option<&'a str> {
        self.project().repository()?;
        Some(self.project().branch_of(task)).filter(|b| !b.is_empty())
    }

    /// Le plan partagé, en entier.
    pub fn plan(&self) -> Value {
        let project = self.project();
        let fields =
            Fields::default().add("project", format!("{} ({})", project.name, project.prefix));
        match &project.plan {
            Some(plan) => fields
                .add("plan", plan.text.as_str())
                .add("revision", plan.seq)
                .add("written_by", self.person(&plan.by))
                .add("when", self.ago(plan.at)),
            None => fields.add("note", "Nobody has written a plan yet."),
        }
        .json()
    }

    /// Une tâche dans une liste.
    pub fn line(&self, task: &'a Task) -> Value {
        let waiting = match task.status {
            Status::Todo => self.obstacles(self.project().obstacles_to_start(task)),
            _ => Vec::new(),
        };
        let tags: Vec<_> = task.tags.iter().map(String::as_str).collect();
        let (verified, total) = task.progress();
        Fields::default()
            .add("task", self.project().task_ref(task.id))
            .add("title", task.title.as_str())
            .add("group", self.project().group_of(task))
            .add("state", self.state(task))
            .add(
                "verified",
                (verified > 0).then(|| format!("{verified} of {total}")),
            )
            .add("priority", format!("{:?}", task.priority))
            .add("owner", task.owner().map(|p| self.participant(p)))
            .add("waits_for", waiting)
            .add("due", task.due.as_deref())
            .add("tags", tags)
            .add("parent", task.parent.map(|id| self.project().task_ref(id)))
            .add("branch", self.branch(task))
            .json()
    }

    fn stamped(&self, text: &Stamped) -> Value {
        json!({
            "text": text.text,
            "by": self.person(&text.by),
            "when": self.ago(text.at),
            "event": text.seq,
        })
    }

    fn question(&self, question: &Question, max: usize) -> Value {
        let outcome = match &question.outcome {
            None => None,
            Some(QuestionOutcome::Answered(text)) => Some(("answer", self.stamped(text))),
            Some(QuestionOutcome::Withdrawn(text)) => Some(("withdrawn", self.stamped(text))),
        };
        let fields = Fields::default()
            .add("question", format!("Q{}", question.number))
            .add("text", shortened(&question.asked.text, max))
            .add("options", question.options.clone())
            .add("blocking", question.blocking)
            .add("asked_by", self.person(&question.asked.by))
            .add("when", self.ago(question.asked.at));
        match outcome {
            Some((name, text)) => fields.add(name, text).json(),
            None => fields.json(),
        }
    }

    pub fn overview(&self) -> Value {
        let project = self.project();
        let mut tasks: Vec<_> = project.all_tasks().collect();
        tasks.sort_by_key(|t| (t.priority, t.number));
        let count = |status| tasks.iter().filter(|t| t.status == status).count();
        // Au-delà de quelques lignes, tasks_list prend le relais.
        let some = |keep: &dyn Fn(&Task) -> bool| -> Vec<Value> {
            let found: Vec<_> = tasks.iter().filter(|t| keep(t)).collect();
            let mut lines: Vec<_> = found
                .iter()
                .take(OVERVIEW_LINES)
                .map(|t| self.line(t))
                .collect();
            if found.len() > OVERVIEW_LINES {
                let more = found.len() - OVERVIEW_LINES;
                lines.push(format!("… and {more} more: see tasks_list").into());
            }
            lines
        };
        let mine = |t: &Task| {
            let owner = t.owner().map(|p| &p.who);
            self.me.is_some_and(|me| owner == Some(&Author::Agent(me)))
        };
        let count_questions: usize = tasks.iter().map(|t| t.open_questions().count()).sum();
        let open_questions = tasks
            .iter()
            .flat_map(|t| t.open_questions().map(move |q| (t, q)));
        let mut questions: Vec<_> = open_questions
            .take(OVERVIEW_LINES)
            .map(|(task, question)| {
                let mut json = self.question(question, EXCERPT);
                json["task"] = project.task_ref(task.id).into();
                json
            })
            .collect();
        if count_questions > OVERVIEW_LINES {
            let more = count_questions - OVERVIEW_LINES;
            questions.push(format!("… and {more} more: see tasks_list with show=blocked").into());
        }
        Fields::default()
            .add("project", format!("{} ({})", project.name, project.prefix))
            .add("goal", project.goal.as_str())
            .add("validation", policy_text(Lang::En, project.policy))
            .add(
                "counts",
                json!({
                    "todo": count(Status::Todo),
                    "in_progress": count(Status::InProgress),
                    "in_review": count(Status::InReview),
                    "done": count(Status::Done),
                }),
            )
            .add("yours", some(&mine))
            .add(
                "to_resume",
                some(&|t| project.needs_resuming(t, self.now) && !t.is_blocked()),
            )
            .add("open_questions", questions)
            .add(
                "in_progress",
                some(&|t| {
                    t.status == Status::InProgress
                        && !mine(t)
                        && !project.needs_resuming(t, self.now)
                }),
            )
            .add("in_review", some(&|t| t.status == Status::InReview))
            .add(
                "ready",
                some(&|t| t.status == Status::Todo && project.is_ready(t, self.now)),
            )
            .json()
    }

    /// Tout ce qu'il faut pour commencer ou reprendre la tâche.
    pub fn task(&self, task: &'a Task, texts: Texts, full: bool) -> Value {
        if full {
            return self.task_cut_at(task, texts, usize::MAX);
        }
        let shown = self.task_cut_at(task, texts, EXCERPT);
        if shown.to_string().len() <= PAGE {
            return shown;
        }
        self.task_cut_at(task, texts, SHORT_EXCERPT)
    }

    fn task_cut_at(&self, task: &'a Task, texts: Texts, max: usize) -> Value {
        let full = max == usize::MAX;
        let lines = |events: &[Event], max| -> Vec<_> {
            events.iter().map(|e| self.event(e, max)).collect()
        };
        let project = self.project();
        let criteria: Vec<_> = task
            .criteria
            .iter()
            .map(|criterion| {
                let evidence = criterion.evidence.as_ref().map(|e| {
                    Fields::default()
                        .add("observed", shortened(&e.observed, max))
                        .add("limits", shortened(&e.limits, max))
                        .add("link", e.link.as_str())
                        .add("declared_by", self.person(&e.by))
                        .add("when", self.ago(e.at))
                        .add("event", e.seq)
                        .json()
                });
                json!({
                    "number": criterion.number,
                    "text": criterion.text,
                    "evidence": evidence.unwrap_or_else(|| "none yet".into()),
                })
            })
            .collect();
        let participations: Vec<_> = task
            .participations
            .iter()
            .filter(|p| p.ended.is_none() || full)
            .map(|p| {
                let role = role_text(Lang::En, p.role);
                Fields::default()
                    .add("who", self.participant(p))
                    .add("role", role)
                    .add("scope", p.scope.as_str())
                    .add("since", self.ago(p.started_at))
                    .add("ended", p.ended.as_ref().map(|(at, _)| self.ago(*at)))
                    .json()
            })
            .collect();
        let questions = task.questions.iter().filter(|q| q.is_open() || full);
        let missing = match task.status {
            Status::Todo => ("missing_to_start", project.obstacles_to_start(task)),
            Status::InProgress => (
                "missing_to_submit",
                project.obstacles_to_submit(task, &Default::default()),
            ),
            _ if task.status.is_open() => ("missing_to_close", project.obstacles_to_close(task)),
            _ => ("", Vec::new()),
        };
        let closer = match project.closer(task) {
            Closer::Human => "a person validates this task after you submit it",
            Closer::Agent => "submitting closes this task",
        };
        let names = |ids: &mut dyn Iterator<Item = TaskId>| -> Vec<String> {
            ids.map(|id| self.named(id)).collect()
        };
        let mut children: Vec<_> = project.children(task.id).collect();
        children.sort_by_key(|t| (!t.status.is_open(), t.number));
        let mut subtasks = names(&mut children.iter().take(CHILDREN).map(|t| t.id));
        if children.len() > CHILDREN {
            let more = children.len() - CHILDREN;
            subtasks.push(format!("… and {more} more: see tasks_list with parent"));
        }
        let tags: Vec<_> = task.tags.iter().map(String::as_str).collect();
        Fields::default()
            .add("task", project.task_ref(task.id))
            .add("title", task.title.as_str())
            .add("group", project.group_of(task))
            .add("state", self.state(task))
            .add("priority", format!("{:?}", task.priority))
            .add("due", task.due.as_deref())
            .add("tags", tags)
            .add("branch", self.branch(task))
            .add("repository", project.repository())
            .add("revision", task.revision)
            .add("description", task.description.as_str())
            .add("parent", task.parent.map(|id| self.named(id)))
            .add("requires", names(&mut task.requires.iter().copied()))
            .add("subtasks", subtasks)
            .add("related", names(&mut task.related.iter().copied()))
            .add("participants", participations)
            .add(
                "questions",
                questions
                    .map(|q| self.question(q, usize::MAX))
                    .collect::<Vec<_>>(),
            )
            .add("decisions", lines(texts.decisions, usize::MAX))
            .add("messages", lines(texts.messages, usize::MAX))
            .add("resume_point", task.next_step().map(|t| self.stamped(t)))
            .add("summary", task.summary.as_ref().map(|t| self.stamped(t)))
            .add("criteria", criteria)
            .add(missing.0, self.obstacles(missing.1))
            .add("validation", task.status.is_open().then_some(closer))
            .add("recent_events", lines(texts.events, max))
            .json()
    }

    /// Ce que cette session doit raconter, si elle ne l'a pas fait depuis longtemps.
    pub fn reminder(&self, me: SessionId) -> Option<String> {
        let late = self.project().late_reports(me, self.now);
        let tasks: Vec<_> = late
            .iter()
            .map(|(task, silence)| {
                let minutes = silence / MINUTE;
                format!("{} ({minutes} min)", self.project().task_ref(task.id))
            })
            .collect();
        (!tasks.is_empty()).then(|| {
            format!(
                "People follow your work in TrackStorm and have read nothing new on {}. Say where \
                 you are now with task_note: one or two plain sentences, and a screenshot if there \
                 is something to see.",
                tasks.join(", ")
            )
        })
    }

    /// « #118 SMTP-42, Léa answered Q1 (5 min ago). Decision: 7 jours ».
    /// Chaque texte est coupé à `max` caractères.
    pub fn event(&self, event: &Event, max: usize) -> String {
        let text = self.phrases.event(&event.body);
        let task = event.task.map(|id| self.project().task_ref(id) + ", ");
        let mut line = format!(
            "#{} {}{} {} ({}).",
            event.seq,
            task.unwrap_or_default(),
            self.person(&event.by),
            text.headline,
            self.ago(event.at)
        );
        for (name, text) in text.details {
            let text = shortened(&text, max);
            line.push_str(&format!(" {name}: {text}"));
            if !text.ends_with(['.', '!', '?', '…']) {
                line.push('.');
            }
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_cut_between_characters() {
        assert_eq!(shortened("déjà vu", 4), "déjà…");
        assert_eq!(shortened("déjà", 4), "déjà");
        assert_eq!(shortened("déjà", usize::MAX), "déjà");
    }
}
