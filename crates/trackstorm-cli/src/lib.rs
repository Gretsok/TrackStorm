//! `trackstorm-cli` : suivre un projet au terminal. C'est l'interface d'une personne ; une IA passe
//! par le serveur MCP, qui n'a pas ces droits.

mod show;

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::{
    ffi::OsString,
    io::{BufRead, Write},
    path::PathBuf,
};
use trackstorm_core::*;
use trackstorm_i18n::Lang;
use trackstorm_store::{
    EventFilter, ExecuteError, Executed, Location, MIN_REDACTED_LENGTH, PASSWORD_VARIABLE, Store,
    StoreError, member_grants,
};
use trackstorm_text::{Phrases, status_text};

/// Les règles du projet ont refusé.
const REFUSED: i32 = 1;
/// Commande mal écrite.
const USAGE: i32 = 2;
/// Projet absent, illisible ou injoignable.
const UNAVAILABLE: i32 = 3;

#[derive(Parser)]
#[command(
    name = "trackstorm-cli",
    version,
    about = "Follow a TrackStorm project from the terminal",
    after_help = "Exit codes: 0 done, 1 refused by the rules of the project, 2 wrong usage, \
                  3 project unavailable."
)]
struct Cli {
    /// SQLite file, or postgres://user@host/database (password: TRACKSTORM_PGPASSWORD). Default:
    /// the TRACKSTORM_PROJECT variable
    #[arg(short, long, global = true)]
    project: Option<String>,
    /// Your name in the project. Default: TRACKSTORM_USER, then your system user name
    #[arg(long = "as", global = true, value_name = "NAME")]
    user: Option<String>,
    /// Language of the output (en, fr, it, de or es). Default: from the system, then French
    #[arg(long, global = true)]
    lang: Option<String>,
    #[command(subcommand)]
    command: CliCommand,
}

#[derive(Subcommand)]
enum CliCommand {
    /// Create a project; never overwrites a file
    New {
        name: String,
        /// Put before task numbers: SMTP gives SMTP-42
        #[arg(long)]
        prefix: String,
        #[arg(long, default_value = "")]
        goal: String,
    },
    /// What is waiting for you, and what is in progress
    Status,
    /// List the open tasks
    List {
        /// Closed tasks too
        #[arg(long)]
        all: bool,
        /// Only the tasks whose title or description contains these words
        words: Vec<String>,
    },
    /// Show a task
    Show {
        task: String,
        /// All its events instead of the latest five
        #[arg(long)]
        history: bool,
    },
    /// The journal of the project, oldest first
    Log {
        /// Only after this event number
        #[arg(long)]
        since: Option<i64>,
        #[arg(long, default_value_t = 50)]
        limit: i64,
    },
    /// Create a task
    Add(AddArgs),
    /// Change a task
    Edit(EditArgs),
    /// Answer a question, and get the text to paste into your AI client
    Answer { question: String, text: String },
    /// Validate a submitted task, or say that a task is done (then give its result)
    Close {
        task: String,
        #[arg(default_value = "")]
        comment: String,
    },
    /// Refuse a submitted task
    SendBack {
        task: String,
        reason: String,
        /// Only refuse the proof of this criterion (repeatable)
        #[arg(long = "criterion")]
        criteria: Vec<i64>,
    },
    /// Give a task to a person, or to an agent that is there (S3)
    Assign {
        task: String,
        to: String,
        #[arg(long, default_value = "")]
        reason: String,
    },
    /// Add a note to a task
    Note {
        task: String,
        text: String,
        #[arg(long, default_value = "")]
        next_step: String,
        /// PNG, JPEG or WebP file, copied into the project (repeatable, each with its caption)
        #[arg(long = "image")]
        images: Vec<PathBuf>,
        /// What the image shows
        #[arg(long = "caption")]
        captions: Vec<String>,
    },
    /// Write to the agent that works on a task; it reads it at its next exchange with TrackStorm
    Message { task: String, text: String },
    /// Save an image of the project into a new file
    Image { number: i64, destination: PathBuf },
    /// Remove an image from the project
    RemoveImage {
        number: i64,
        #[arg(long, default_value = "")]
        reason: String,
    },
    /// Record a decision on a task
    Decide { task: String, text: String },
    /// Give up a task, and say why
    Cancel { task: String, reason: String },
    /// Put a finished or cancelled task back to work, and say why
    Reopen { task: String, reason: String },
    /// Print the text that makes an AI resume a task
    Prompt { task: String },
    /// Show the shared plan of the project, or replace it
    Plan {
        /// Replace it with this text file ("-" reads the standard input); an empty one removes it.
        /// Earlier versions stay in the journal
        #[arg(long, value_name = "FILE")]
        write: Option<PathBuf>,
        #[arg(long, default_value = "")]
        reason: String,
    },
    /// Change the project
    Configure {
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        goal: Option<String>,
        /// Who validates tasks
        #[arg(long, value_enum)]
        validation: Option<Validation>,
        /// Address of its Git repository, a simple name if it is on no server, or "none". With
        /// one, each task that starts has its branch
        #[arg(long)]
        repository: Option<String>,
    },
    /// Remove a text (such as a password) from the whole project. It is asked for, not given as an
    /// argument, so that it does not stay in your shell history
    Redact {
        #[arg(long, default_value = "")]
        reason: String,
    },
    /// Clear the unused bytes of the project file, after a redaction that could not do it
    Erase,
    /// Copy the project into a new file
    Backup { destination: PathBuf },
    /// Copy a backup to where you want to work: a new file, or an empty PostgreSQL database that your
    /// team will share. Its history and images come along
    Restore {
        backup: PathBuf,
        /// Make it a project of its own rather than the same one
        #[arg(long)]
        independent: bool,
    },
    /// Update a project made by an older version; older versions can then no longer open it
    Upgrade,
    /// Print the PostgreSQL rights that a member of the team needs, to run on the shared database
    Grants {
        /// The PostgreSQL account of this person
        role: String,
    },
}

#[derive(Args)]
struct AddArgs {
    title: String,
    /// Heading of the board where the task goes
    #[arg(long, default_value = "")]
    group: String,
    #[arg(long, default_value = "")]
    description: String,
    /// What must be observed for the task to be done (repeatable)
    #[arg(long = "criterion")]
    criteria: Vec<String>,
    /// P0 is the most urgent
    #[arg(long, default_value = "P2")]
    priority: String,
    /// YYYY-MM-DD
    #[arg(long)]
    due: Option<String>,
    #[arg(long = "tag")]
    tags: Vec<String>,
    #[arg(long)]
    parent: Option<String>,
    #[arg(long)]
    requires: Vec<String>,
}

#[derive(Args)]
struct EditArgs {
    task: String,
    #[arg(long)]
    title: Option<String>,
    /// Heading of the board, or "none"
    #[arg(long)]
    group: Option<String>,
    #[arg(long)]
    description: Option<String>,
    #[arg(long)]
    priority: Option<String>,
    /// YYYY-MM-DD, or "none"
    #[arg(long)]
    due: Option<String>,
    /// Add a criterion (repeatable)
    #[arg(long = "criterion")]
    criteria: Vec<String>,
    #[arg(long)]
    remove_criterion: Vec<i64>,
    #[arg(long = "tag")]
    tags: Vec<String>,
    #[arg(long)]
    remove_tag: Vec<String>,
    #[arg(long)]
    requires: Vec<String>,
    #[arg(long)]
    remove_requires: Vec<String>,
    /// A task, or "none"
    #[arg(long)]
    parent: Option<String>,
    /// Git branch where the task is done, or "none"
    #[arg(long)]
    branch: Option<String>,
    /// Who validates this task; "project" follows the project
    #[arg(long, value_enum)]
    validation: Option<TaskValidation>,
    #[arg(long, default_value = "")]
    reason: String,
}

#[derive(Clone, Copy, ValueEnum)]
enum Validation {
    /// A person validates main tasks, the agent closes its subtasks
    MainTasks,
    Human,
    Agent,
}

#[derive(Clone, Copy, ValueEnum)]
enum TaskValidation {
    Project,
    Human,
    Agent,
}

/// Ce que la commande lit dans l'environnement du processus, passé explicitement pour les tests.
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub locale: Option<String>,
    pub project: Option<String>,
    pub password: Option<String>,
    pub user: Option<String>,
}

impl Env {
    pub fn from_process() -> Self {
        let first = |names: &[&str]| {
            let values = names.iter().filter_map(|name| std::env::var(name).ok());
            values.into_iter().find(|value| !value.is_empty())
        };
        Self {
            locale: first(&["LC_ALL", "LC_MESSAGES", "LANG"]),
            project: first(&["TRACKSTORM_PROJECT"]),
            password: first(&[PASSWORD_VARIABLE]),
            user: first(&["TRACKSTORM_USER", "USERNAME", "USER"]),
        }
    }
}

pub struct Terminal<'a> {
    pub input: &'a mut dyn BufRead,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

/// Une commande qui n'aboutit pas : quoi dire, et avec quel code sortir.
struct Failure {
    message: String,
    code: i32,
}

type Result<T = ()> = std::result::Result<T, Failure>;

/// Exécute la commande et rend le code de sortie.
pub fn run(args: impl IntoIterator<Item = OsString>, env: &Env, terminal: &mut Terminal) -> i32 {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(error) => {
            let text = error.render();
            // L'aide demandée n'est pas une erreur.
            let _ = if error.use_stderr() {
                write!(terminal.err, "{text}")
            } else {
                write!(terminal.out, "{text}")
            };
            return error.exit_code();
        }
    };
    let locale = cli.lang.as_deref().or(env.locale.as_deref());
    let lang = locale.and_then(Lang::from_locale).unwrap_or_default();
    let user = cli.user.clone().or_else(|| env.user.clone());
    let mut session = Session {
        lang,
        env,
        project: cli.project.clone().or_else(|| env.project.clone()),
        user: user.unwrap_or_else(|| "?".into()),
        terminal,
    };
    match session.run(cli.command) {
        Ok(()) => 0,
        Err(failure) => {
            let _ = writeln!(session.terminal.err, "{}", failure.message);
            failure.code
        }
    }
}

struct Session<'a, 'b> {
    lang: Lang,
    env: &'a Env,
    project: Option<String>,
    user: String,
    terminal: &'a mut Terminal<'b>,
}

/// L'erreur dans la langue de l'utilisateur quand elle a un remède, sinon telle quelle.
fn store_error_text(lang: Lang, error: &StoreError) -> String {
    let key = match error {
        StoreError::NotAProject => "store.not_a_project",
        StoreError::AlreadyExists => "store.already_exists",
        StoreError::NewerSchema { .. } => "store.newer",
        StoreError::OutdatedSchema { .. } => "store.outdated",
        error if error.is_busy() => "store.busy",
        error => return error.to_string(),
    };
    lang.tr(key).to_owned()
}

/// « none » retire la valeur.
fn or_none(text: String) -> String {
    if text == "none" { String::new() } else { text }
}

impl Session<'_, '_> {
    fn say(&mut self, text: impl AsRef<str>) {
        // Une sortie fermée (« | head ») n'est pas une erreur du projet.
        let _ = writeln!(self.terminal.out, "{}", text.as_ref());
    }

    fn unavailable(&self, error: &StoreError) -> Failure {
        let error = store_error_text(self.lang, error);
        Failure {
            message: self.lang.tr_with("cli.unavailable", &[("error", &error)]),
            code: UNAVAILABLE,
        }
    }

    fn usage(&self, key: &'static str, args: &[(&str, &str)]) -> Failure {
        Failure {
            message: self.lang.tr_with(key, args),
            code: USAGE,
        }
    }

    fn location(&self) -> Result<Location> {
        let project = self.project.as_deref();
        let project = project.ok_or_else(|| self.usage("cli.no_project", &[]))?;
        Location::from_argument(project, self.env.password.as_deref())
            .map_err(|e| self.unavailable(&e))
    }

    fn open(&self) -> Result<Store> {
        Store::open(&self.location()?).map_err(|e| self.unavailable(&e))
    }

    fn actor(&self) -> Actor {
        Actor::Human(self.user.clone())
    }

    fn refused(&self, project: &Project, refusal: &Refusal) -> Failure {
        let lang = self.lang;
        Failure {
            message: Phrases { lang, project }.refusal(refusal),
            code: REFUSED,
        }
    }

    fn execute(&self, store: &mut Store, command: &Command) -> Result<Executed> {
        match store.execute(&self.actor(), command, None) {
            Ok(done) => Ok(done),
            Err(ExecuteError::Refused(refusal)) => Err(self.refused(store.project(), &refusal)),
            Err(ExecuteError::Store(error)) => Err(self.unavailable(&error)),
        }
    }

    /// « SMTP-42 », « smtp-42 » ou « 42 ».
    fn task(&self, store: &Store, text: &str) -> Result<TaskId> {
        let project = store.project();
        let example = format!("{}-1", project.prefix);
        let bad = || {
            self.usage(
                "cli.bad_reference",
                &[("text", text), ("example", &example)],
            )
        };
        let number = match text.trim().rsplit_once('-') {
            Some((prefix, _)) if !prefix.eq_ignore_ascii_case(&project.prefix) => {
                let args = [("text", text), ("prefix", project.prefix.as_str())];
                return Err(self.usage("cli.wrong_project", &args));
            }
            Some((_, number)) => number,
            None => text.trim(),
        };
        let number = number.parse().map_err(|_| bad())?;
        project.task_by_number(number).map(|t| t.id).ok_or_else(bad)
    }

    fn tasks(&self, store: &Store, texts: &[String]) -> Result<Vec<TaskId>> {
        texts.iter().map(|t| self.task(store, t)).collect()
    }

    fn priority(&self, text: &str) -> Result<Priority> {
        let same = |p: &Priority| format!("{p:?}").eq_ignore_ascii_case(text);
        Priority::ALL.into_iter().find(same).ok_or_else(|| Failure {
            message: format!("--priority: P0, P1, P2, P3 ({text:?})"),
            code: USAGE,
        })
    }

    /// Exécute, puis dit où en est la tâche.
    fn act(&mut self, task: &str, command: impl FnOnce(TaskId) -> Command) -> Result {
        let mut store = self.open()?;
        let id = self.task(&store, task)?;
        let done = self.execute(&mut store, &command(id))?;
        if done.events.is_empty() {
            self.say(self.lang.tr("cli.nothing_changed"));
        } else {
            self.say_status(&store, id);
        }
        Ok(())
    }

    fn say_status(&mut self, store: &Store, id: TaskId) {
        let project = store.project();
        let Some(task) = project.task(id) else { return };
        let text = self.lang.tr_with(
            "cli.done_task",
            &[
                ("task", &project.task_ref(id)),
                ("status", status_text(self.lang, task.status)),
            ],
        );
        self.say(text);
    }

    fn run(&mut self, command: CliCommand) -> Result {
        match command {
            CliCommand::New { name, prefix, goal } => self.create(&name, &prefix, &goal),
            CliCommand::Status => self.view(|view| view.status()),
            CliCommand::List { all, words } => self.view(|view| view.list(all, &words.join(" "))),
            CliCommand::Show { task, history } => {
                let mut store = self.open()?;
                let id = self.task(&store, &task)?;
                let filter = EventFilter {
                    task: Some(id),
                    newest_first: true,
                    limit: if history { i64::MAX } else { 5 },
                    ..Default::default()
                };
                let mut events = store.events(&filter).map_err(|e| self.unavailable(&e))?;
                events.reverse();
                self.view(|view| view.task(id, &events))
            }
            CliCommand::Log { since, limit } => {
                let filter = EventFilter {
                    after: since,
                    limit,
                    ..Default::default()
                };
                let events = self.open()?.events(&filter);
                let events = events.map_err(|e| self.unavailable(&e))?;
                self.view(|view| view.events(&events))
            }
            CliCommand::Add(args) => self.add(args),
            CliCommand::Edit(args) => self.edit(args),
            CliCommand::Answer { question, text } => self.answer(&question, text),
            CliCommand::Close { task, comment } => {
                self.act(&task, |task| Command::Close { task, comment })
            }
            CliCommand::SendBack {
                task,
                reason,
                criteria,
            } => self.act(&task, |task| Command::SendBack {
                task,
                reason,
                criteria,
            }),
            CliCommand::Assign { task, to, reason } => {
                let to = self.assignee(to)?;
                self.act(&task, |task| Command::Assign { task, to, reason })
            }
            CliCommand::Note {
                task,
                text,
                next_step,
                images,
                captions,
            } => {
                let images = self.images(&images, captions)?;
                self.act(&task, |task| Command::Note {
                    task,
                    text,
                    next_step,
                    corrects: None,
                    images,
                })
            }
            CliCommand::Message { task, text } => {
                self.act(&task, |task| Command::Message { task, text })
            }
            CliCommand::Image {
                number,
                destination,
            } => self.save_image(number, destination),
            CliCommand::RemoveImage { number, reason } => self.remove_image(number, &reason),
            CliCommand::Decide { task, text } => {
                self.act(&task, |task| Command::Decide { task, text })
            }
            CliCommand::Cancel { task, reason } => {
                self.act(&task, |task| Command::Cancel { task, reason })
            }
            CliCommand::Reopen { task, reason } => {
                self.act(&task, |task| Command::Reopen { task, reason })
            }
            CliCommand::Prompt { task } => {
                let store = self.open()?;
                let id = self.task(&store, &task)?;
                self.say_prompt(&store, id);
                Ok(())
            }
            CliCommand::Configure {
                name,
                goal,
                validation,
                repository,
            } => {
                let policy = validation.map(|v| match v {
                    Validation::MainTasks => ClosingPolicy::MainTasks,
                    Validation::Human => ClosingPolicy::Human,
                    Validation::Agent => ClosingPolicy::Agent,
                });
                let mut store = self.open()?;
                if let Some(repository) = repository {
                    let repository = or_none(repository);
                    self.execute(&mut store, &Command::LinkRepository { repository })?;
                }
                let command = Command::ChangeProject {
                    name,
                    goal,
                    policy,
                    reason: String::new(),
                };
                self.execute(&mut store, &command)?;
                self.view(|view| view.project())
            }
            CliCommand::Plan { write, reason } => self.plan(write, reason),
            CliCommand::Redact { reason } => self.redact(&reason),
            CliCommand::Erase => {
                let mut store = self.open()?;
                if store.erase_freed_bytes() {
                    self.say(self.lang.tr("cli.upgraded"));
                    Ok(())
                } else {
                    Err(Failure {
                        message: self.lang.tr("cli.redact_not_erased").to_owned(),
                        code: UNAVAILABLE,
                    })
                }
            }
            CliCommand::Backup { destination } => {
                let copied = Store::backup(&self.location()?, &destination);
                copied.map_err(|e| self.unavailable(&e))?;
                self.say_place("cli.backed_up", &destination.display().to_string());
                Ok(())
            }
            CliCommand::Restore {
                backup,
                independent,
            } => self.restore(backup, independent),
            CliCommand::Grants { role } => {
                self.say(member_grants(&role).trim_end());
                Ok(())
            }
            CliCommand::Upgrade => {
                let upgraded = Store::upgrade_format(&self.location()?);
                upgraded.map_err(|e| self.unavailable(&e))?;
                self.say(self.lang.tr("cli.upgraded"));
                Ok(())
            }
        }
    }

    fn say_place(&mut self, key: &'static str, place: &str) {
        self.say(self.lang.tr_with(key, &[("place", place)]));
    }

    fn view(&mut self, show: impl FnOnce(&mut show::View) -> std::io::Result<()>) -> Result {
        let mut store = self.open()?;
        let now = store.refresh().map_err(|e| self.unavailable(&e))?;
        // Voir `say` : une sortie fermée n'est pas une erreur du projet.
        let _ = show(&mut show::View {
            phrases: Phrases {
                lang: self.lang,
                project: store.project(),
            },
            now,
            me: &self.user,
            out: self.terminal.out,
        });
        Ok(())
    }

    fn create(&mut self, name: &str, prefix: &str, goal: &str) -> Result {
        let location = self.location()?;
        match Store::create(&location, name, prefix, goal, &self.user) {
            Ok(_) => {}
            Err(ExecuteError::Store(error)) => return Err(self.unavailable(&error)),
            Err(ExecuteError::Refused(refusal)) => {
                // Aucun projet encore : ces refus ne citent ni tâche ni session.
                let (nothing, _) = create_project("-", "X", "", "", 0).expect("valid project");
                return Err(self.refused(&nothing, &refusal));
            }
        }
        let place = location.display_name();
        let args = [("name", name), ("place", place.as_str())];
        self.say(self.lang.tr_with("cli.created", &args));
        if let Some(service) = location.synchronised_folder() {
            let text = self
                .lang
                .tr_with("cli.synchronised", &[("service", service)]);
            let _ = writeln!(self.terminal.err, "{text}");
        }
        Ok(())
    }

    fn add(&mut self, args: AddArgs) -> Result {
        let mut store = self.open()?;
        let requires = self.tasks(&store, &args.requires)?;
        let parent = args.parent.map(|p| self.task(&store, &p)).transpose()?;
        let task = NewTask {
            title: args.title,
            group: args.group,
            description: args.description,
            priority: self.priority(&args.priority)?,
            due: args.due,
            tags: args.tags,
            criteria: args.criteria,
            parent: parent.map(Target::Task),
            requires: requires.into_iter().map(Target::Task).collect(),
            related: Vec::new(),
        };
        let done = self.execute(&mut store, &Command::CreateTasks(vec![task]))?;
        let created = done.created_tasks();
        let project = store.project();
        for id in &created {
            let args = [("task", project.task_ref(*id))];
            let args = args.each_ref().map(|(k, v)| (*k, v.as_str()));
            self.say(self.lang.tr_with("cli.created_task", &args));
            let title = project.task(*id).map_or("", |t| &t.title);
            for similar in project.similar_tasks(title, &created.iter().copied().collect()) {
                let reference = project.task_ref(similar.id);
                let args = [("task", reference.as_str()), ("title", &similar.title)];
                self.say(self.lang.tr_with("cli.similar", &args));
            }
        }
        Ok(())
    }

    fn edit(&mut self, args: EditArgs) -> Result {
        let mut store = self.open()?;
        let id = self.task(&store, &args.task)?;
        let none = |text: &String| text == "none";
        let parent = match &args.parent {
            None => None,
            Some(text) if none(text) => Some(None),
            Some(text) => Some(Some(self.task(&store, text)?)),
        };
        let patch = TaskPatch {
            title: args.title,
            group: args.group.map(or_none),
            branch: args.branch.map(or_none),
            description: args.description,
            priority: args.priority.map(|p| self.priority(&p)).transpose()?,
            due: args.due.map(|due| Some(due).filter(|d| !none(d))),
            parent,
            closer: args.validation.map(|v| match v {
                TaskValidation::Project => None,
                TaskValidation::Human => Some(Closer::Human),
                TaskValidation::Agent => Some(Closer::Agent),
            }),
            add_tags: args.tags,
            remove_tags: args.remove_tag,
            add_criteria: args.criteria,
            remove_criteria: args.remove_criterion,
            add_requires: self.tasks(&store, &args.requires)?,
            remove_requires: self.tasks(&store, &args.remove_requires)?,
            ..Default::default()
        };
        let command = Command::UpdateTask {
            task: id,
            patch,
            expected: store.project().task(id).map(|t| t.revision),
            reason: args.reason,
        };
        let done = self.execute(&mut store, &command)?;
        if done.events.is_empty() {
            self.say(self.lang.tr("cli.nothing_changed"));
            return Ok(());
        }
        self.view(|view| view.task(id, &done.events))
    }

    fn plan(&mut self, write: Option<PathBuf>, reason: String) -> Result {
        let Some(path) = write else {
            return self.view(|view| view.plan());
        };
        let mut bytes = Vec::new();
        let read = if path.as_os_str() == "-" {
            self.terminal.input.read_to_end(&mut bytes).map(drop)
        } else {
            std::fs::read(&path).map(|read| bytes = read)
        };
        let text = read.and_then(|()| {
            let not_text = |_| std::io::ErrorKind::InvalidData.into();
            String::from_utf8(bytes).map_err(not_text)
        });
        let text = text.map_err(|e| self.usage("cli.failed", &[("error", &e.to_string())]))?;
        let mut store = self.open()?;
        let command = Command::WritePlan {
            text,
            expected: store.project().plan.as_ref().map(|p| p.seq),
            reason,
        };
        let done = self.execute(&mut store, &command)?;
        let key = match (done.events.is_empty(), &store.project().plan) {
            (true, _) => "cli.nothing_changed",
            (false, Some(_)) => "cli.plan_written",
            (false, None) => "cli.plan_removed",
        };
        self.say(self.lang.tr(key));
        Ok(())
    }

    fn answer(&mut self, question: &str, text: String) -> Result {
        let digits = question.trim().trim_start_matches(['Q', 'q']);
        let number = digits
            .parse()
            .map_err(|_| self.usage("cli.bad_question", &[("text", question)]))?;
        let mut store = self.open()?;
        let command = Command::Answer {
            question: number,
            text,
        };
        self.execute(&mut store, &command)?;
        let text = self
            .lang
            .tr_with("cli.answered", &[("n", &number.to_string())]);
        self.say(text);
        if let Some(id) = store.project().question(number).map(|(task, _)| task.id) {
            self.say_prompt(&store, id);
        }
        Ok(())
    }

    fn say_prompt(&mut self, store: &Store, id: TaskId) {
        let phrases = Phrases {
            lang: self.lang,
            project: store.project(),
        };
        if let Some(task) = store.project().task(id) {
            self.say(phrases.resume_prompt(task));
        }
    }

    fn redact(&mut self, reason: &str) -> Result {
        let mut store = self.open()?;
        let _ = write!(self.terminal.err, "{}", self.lang.tr("cli.redact_prompt"));
        let _ = self.terminal.err.flush();
        let mut secret = String::new();
        let read = self.terminal.input.read_line(&mut secret);
        read.map_err(|e| self.usage("cli.failed", &[("error", &e.to_string())]))?;
        if secret.trim().chars().count() < MIN_REDACTED_LENGTH {
            let n = MIN_REDACTED_LENGTH.to_string();
            return Err(self.usage("cli.redact_short", &[("n", &n)]));
        }
        let done = match store.redact(&self.actor(), &secret, reason) {
            Ok(done) => done,
            Err(ExecuteError::Refused(refusal)) => {
                return Err(self.refused(store.project(), &refusal));
            }
            Err(ExecuteError::Store(error)) => return Err(self.unavailable(&error)),
        };
        if done.places == 0 {
            self.say(self.lang.tr("cli.redact_none"));
            return Ok(());
        }
        let n = done.places.to_string();
        self.say(self.lang.tr_with("cli.redacted", &[("n", &n)]));
        self.say(self.lang.tr("cli.redact_backups"));
        if !done.erased_from_storage && !store.is_shared() {
            self.say(self.lang.tr("cli.redact_not_erased"));
        }
        Ok(())
    }

    /// « S3 » est l'agent de cette session ; tout autre texte, le nom d'une personne.
    fn assignee(&self, to: String) -> Result<Actor> {
        let digits = to.trim().strip_prefix(['S', 's']);
        let Some(number) = digits.and_then(|n| n.parse().ok()) else {
            return Ok(Actor::Human(to));
        };
        let store = self.open()?;
        match store.project().session_by_number(number) {
            Some(session) => Ok(Actor::Agent(session.id)),
            // Une faute de frappe confierait la tâche à une personne qui n'existe pas.
            None => Err(self.refused(store.project(), &Refusal::UnknownSession)),
        }
    }

    fn images(&self, paths: &[PathBuf], captions: Vec<String>) -> Result<Vec<NewImage>> {
        if paths.len() != captions.len() {
            return Err(self.usage("cli.image_captions", &[]));
        }
        let load = |(path, caption): (&PathBuf, String)| {
            let prepared = trackstorm_image::load(path).map_err(|error| {
                let path = path.display().to_string();
                let error = self.lang.tr(error.key());
                self.usage("cli.image_line", &[("path", &path), ("error", error)])
            })?;
            Ok(prepared.captioned(caption))
        };
        paths.iter().zip(captions).map(load).collect()
    }

    fn save_image(&mut self, number: i64, mut destination: PathBuf) -> Result {
        let mut store = self.open()?;
        let image = store.image(number).map_err(|e| self.unavailable(&e))?;
        let Some(image) = image else {
            return Err(self.refused(store.project(), &Refusal::UnknownImage(number)));
        };
        if destination.extension().is_none() {
            destination.set_extension(match image.format {
                ImageFormat::Png => "png",
                ImageFormat::Jpeg => "jpg",
            });
        }
        let place = destination.display().to_string();
        let mut options = std::fs::OpenOptions::new();
        let file = options.write(true).create_new(true).open(&destination);
        let written = file.and_then(|mut file| file.write_all(&image.data));
        written.map_err(|error| {
            let error = error.to_string();
            Failure {
                message: self
                    .lang
                    .tr_with("cli.image_line", &[("path", &place), ("error", &error)]),
                code: UNAVAILABLE,
            }
        })?;
        let args = [("n", number.to_string()), ("place", place)];
        let args = args.each_ref().map(|(k, v)| (*k, v.as_str()));
        self.say(self.lang.tr_with("cli.image_saved", &args));
        Ok(())
    }

    fn remove_image(&mut self, number: i64, reason: &str) -> Result {
        let mut store = self.open()?;
        let done = match store.remove_image(&self.actor(), number, reason) {
            Ok(done) => done,
            Err(ExecuteError::Refused(refusal)) => {
                return Err(self.refused(store.project(), &refusal));
            }
            Err(ExecuteError::Store(error)) => return Err(self.unavailable(&error)),
        };
        let n = number.to_string();
        self.say(self.lang.tr_with("cli.image_removed", &[("n", &n)]));
        self.say(self.lang.tr("cli.image_backups"));
        if !done.erased_from_storage && !store.is_shared() {
            self.say(self.lang.tr("cli.redact_not_erased"));
        }
        Ok(())
    }

    fn restore(&mut self, backup: PathBuf, independent: bool) -> Result {
        let destination = self.location()?;
        let copied = Store::restore(&backup, &destination);
        copied.map_err(|e| self.unavailable(&e))?;
        self.say_place("cli.restored", &destination.display_name());
        if independent {
            let changed = self.open()?.make_independent();
            changed.map_err(|e| self.unavailable(&e))?;
            self.say(self.lang.tr("cli.independent"));
        }
        Ok(())
    }
}
