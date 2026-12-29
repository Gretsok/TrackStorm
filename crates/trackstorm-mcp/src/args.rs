//! Ce que l'IA envoie à chaque outil. Les commentaires des champs sont leur description pour elle :
//! ils sont donc en anglais.

use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;
use trackstorm_core as core;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Overview {
    /// Prefix or name of one project. Default: every project served.
    pub project: Option<String>,
    /// Your session, such as S17.
    pub session: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Register {
    /// Prefix or name of the project. Only needed if several are served.
    pub project: Option<String>,
    /// Your role and subject in a few words, such as "Queue storage, backend".
    pub label: String,
    /// Your exact model name, if you know it. Never guess.
    pub model: Option<String>,
    /// Company that provides the model.
    pub provider: Option<String>,
    /// Your reasoning effort, if you know it.
    pub effort: Option<String>,
    /// Id of this conversation in your client, if you know it.
    pub session_id: Option<String>,
}

#[derive(Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Show {
    #[default]
    Open,
    /// Can be claimed now, including the tasks to resume.
    Ready,
    /// Started, but nobody is on it any more.
    ToResume,
    /// Waits for the answer of a person.
    Blocked,
    InProgress,
    InReview,
    Closed,
    All,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct List {
    /// Prefix or name of the project. Only needed if several are served.
    pub project: Option<String>,
    pub session: Option<String>,
    /// Default: open.
    pub show: Option<Show>,
    /// Words that the title, description or number must all contain.
    pub words: Option<String>,
    pub tag: Option<String>,
    /// Only the direct subtasks of this task.
    pub parent: Option<String>,
    /// Default 50, at most 200.
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Get {
    /// Such as SMTP-42.
    pub task: String,
    pub session: Option<String>,
    /// Also the texts cut with "…", the closed questions, everyone who worked on it and its last
    /// 50 events.
    #[serde(default)]
    pub full: bool,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
pub enum Priority {
    P0,
    P1,
    P2,
    P3,
}

impl From<Priority> for core::Priority {
    fn from(priority: Priority) -> Self {
        match priority {
            Priority::P0 => Self::P0,
            Priority::P1 => Self::P1,
            Priority::P2 => Self::P2,
            Priority::P3 => Self::P3,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Create {
    /// Prefix or name of the project. Only needed if several are served.
    pub project: Option<String>,
    pub session: String,
    /// All created, or none. At most 50.
    pub tasks: Vec<CreatedTask>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreatedTask {
    /// The result to reach, in words that anyone understands. No internal codes.
    pub title: String,
    /// Heading of the board where the task goes, such as "Payment page". Reuse an existing one if
    /// it fits. Subtasks follow their parent.
    #[serde(default)]
    pub group: String,
    /// Context, constraints, and where to look.
    #[serde(default)]
    pub description: String,
    /// What must be observed for the task to be done, one fact each. Needed to submit.
    #[serde(default)]
    pub criteria: Vec<String>,
    /// P0 is the most urgent. Default P2.
    pub priority: Option<Priority>,
    /// YYYY-MM-DD.
    pub due: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// A task (SMTP-42), or "#1" for the first task of this call.
    pub parent: Option<String>,
    /// Tasks that must be submitted before this one starts. Same format as parent.
    #[serde(default)]
    pub requires: Vec<String>,
    /// Tasks worth reading along with this one. Same format as parent.
    #[serde(default)]
    pub related: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditedCriterion {
    pub number: i64,
    pub text: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Update {
    pub session: String,
    pub task: String,
    /// The revision you read in task_get. Needed to replace a text.
    pub revision: Option<i64>,
    /// Why. Needed to replace a text, replace or remove a criterion, change the priority, remove a
    /// prerequisite or cancel.
    #[serde(default)]
    pub reason: String,
    pub title: Option<String>,
    /// Heading of the board, or "" for none.
    pub group: Option<String>,
    pub description: Option<String>,
    pub priority: Option<Priority>,
    /// YYYY-MM-DD, or "" for none.
    pub due: Option<String>,
    /// A task, or "" for none.
    pub parent: Option<String>,
    /// Git branch where the task is really done, if it is not the one shown.
    pub branch: Option<String>,
    #[serde(default)]
    pub add_tags: Vec<String>,
    #[serde(default)]
    pub remove_tags: Vec<String>,
    #[serde(default)]
    pub add_criteria: Vec<String>,
    #[serde(default)]
    pub edit_criteria: Vec<EditedCriterion>,
    /// Numbers of criteria.
    #[serde(default)]
    pub remove_criteria: Vec<i64>,
    #[serde(default)]
    pub add_requires: Vec<String>,
    #[serde(default)]
    pub remove_requires: Vec<String>,
    #[serde(default)]
    pub add_related: Vec<String>,
    #[serde(default)]
    pub remove_related: Vec<String>,
    /// Cancel a task that you created and nobody else touched. Alone, with a reason.
    #[serde(default)]
    pub cancel: bool,
}

#[derive(Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    #[default]
    Owner,
    Contributor,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub session: String,
    pub task: String,
    /// The part you take on, so that others can work on the rest.
    pub scope: String,
    /// Default: owner.
    #[serde(default, rename = "as")]
    pub role: Role,
    /// Needed to take over from a session that is there but silent.
    #[serde(default)]
    pub reason: String,
    /// Git branch where you do it, if one is already chosen. Default: the one of the task, or a
    /// name made for it.
    #[serde(default)]
    pub branch: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    /// Number of the criterion.
    pub criterion: i64,
    /// What you really observed: command, output, number.
    pub observed: String,
    /// What this does not prove: untested cases, other systems.
    #[serde(default)]
    pub limits: String,
    /// Commit, log or report.
    #[serde(default)]
    pub link: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoteImage {
    /// Absolute path of a PNG, JPEG or WebP file on this computer. It is copied into the project.
    pub path: String,
    /// What it shows, for someone who was not there.
    pub caption: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Note {
    pub session: String,
    pub task: String,
    /// What was done and observed, in one or two plain sentences.
    #[serde(default)]
    pub text: String,
    /// Screenshots of the result, at most 4. They go with text.
    #[serde(default)]
    pub images: Vec<NoteImage>,
    /// What someone else would do first if you stopped now. Goes with text.
    #[serde(default)]
    pub next_step: String,
    /// A choice that was made, by whom, and why.
    #[serde(default)]
    pub decision: String,
    /// Criteria already verified.
    #[serde(default)]
    pub evidence: Vec<Evidence>,
    /// Number of the event that text corrects.
    pub corrects: Option<i64>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ask {
    pub session: String,
    pub task: String,
    /// The question, with what a person needs to know to answer it.
    #[serde(default)]
    pub question: String,
    /// The answers you foresee, at most 6.
    #[serde(default)]
    pub options: Vec<String>,
    /// True if you cannot go on correctly without the answer. Default false.
    #[serde(default)]
    pub blocking: bool,
    /// Instead of asking: withdraw this question of yours, such as Q3, with a reason.
    pub withdraw: Option<String>,
    #[serde(default)]
    pub reason: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Submit {
    pub session: String,
    pub task: String,
    /// What was done, and what the person who validates should look at.
    pub summary: String,
    /// One per criterion that has none yet.
    #[serde(default)]
    pub evidence: Vec<Evidence>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub session: String,
    pub task: String,
    /// What is left, and what to do first. Needed from the owner of a started task.
    #[serde(default)]
    pub resume_point: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadPlan {
    /// Prefix or name of the project. Only needed if several are served.
    pub project: Option<String>,
    pub session: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WritePlan {
    /// Prefix or name of the project. Only needed if several are served.
    pub project: Option<String>,
    pub session: String,
    /// The whole plan, in Markdown: headings, lists, tasks by their number. It replaces the
    /// previous one.
    pub text: String,
    /// The revision you read in plan_read. Needed to replace a plan.
    pub revision: Option<i64>,
    /// What changes, and why. Needed to replace a plan.
    #[serde(default)]
    pub reason: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Events {
    /// Prefix or name of the project. Only needed if several are served and no task is given.
    pub project: Option<String>,
    pub task: Option<String>,
    pub session: Option<String>,
    /// Only after this event number.
    pub after: Option<i64>,
    /// Only before this event number.
    pub before: Option<i64>,
    /// Such as progress, message, decision, question_asked, submitted, sent_back.
    #[serde(default)]
    pub kinds: Vec<String>,
    /// Default 30, at most 100.
    pub limit: Option<i64>,
}
