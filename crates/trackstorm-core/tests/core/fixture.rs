//! Un projet, une horloge et des gestes courts. L'état est contrôlé après chaque commande.

use trackstorm_core::*;

pub struct World {
    pub project: Project,
    pub journal: Vec<Event>,
    pub now: Millis,
}

pub fn human() -> Actor {
    Actor::Human("Léa".into())
}

impl World {
    pub fn new() -> Self {
        let now = 9 * 60 * MINUTE;
        let (project, event) = create_project("Relais SMTP", "SMTP", "", "Léa", now).unwrap();
        Self {
            project,
            journal: vec![event],
            now,
        }
    }

    pub fn attempt(&mut self, actor: &Actor, command: Command) -> Result<Outcome, Refusal> {
        let before = self.project.clone();
        let out = execute(&self.project, actor, &command, self.now)?;
        out.project.check().unwrap();
        let expected = before.last_seq + out.events.len() as i64;
        assert_eq!(out.project.last_seq, expected);
        assert_eq!(out.events.is_empty(), out.project == before, "{command:?}");
        self.journal.extend(out.events.iter().cloned());
        self.project = out.project.clone();
        Ok(out)
    }

    #[track_caller]
    pub fn run(&mut self, actor: &Actor, command: Command) -> Outcome {
        self.attempt(actor, command).unwrap()
    }

    #[track_caller]
    pub fn refused(&mut self, actor: &Actor, command: Command) -> Refusal {
        self.attempt(actor, command).unwrap_err()
    }

    pub fn session(&mut self, label: &str) -> Actor {
        let new = NewSession {
            label: label.into(),
            ..Default::default()
        };
        let out = self.run(&human(), Command::RegisterSession(new));
        Actor::Agent(out.created_session.unwrap())
    }

    pub fn create(&mut self, actor: &Actor, new: NewTask) -> TaskId {
        self.run(actor, Command::CreateTasks(vec![new]))
            .created_tasks[0]
    }

    /// Tâche principale avec un critère.
    pub fn main_task(&mut self, actor: &Actor, title: &str) -> TaskId {
        self.create(actor, titled(title))
    }

    pub fn child(&mut self, actor: &Actor, title: &str, parent: TaskId) -> TaskId {
        let new = NewTask {
            parent: Some(Target::Task(parent)),
            ..titled(title)
        };
        self.create(actor, new)
    }

    pub fn task(&self, id: TaskId) -> &Task {
        self.project.task(id).unwrap()
    }

    pub fn status(&self, id: TaskId) -> Status {
        self.task(id).status
    }

    /// Les processus de ces sessions donnent signe de vie, et l'IA travaille.
    pub fn alive(&mut self, sessions: &[&Actor], active: bool) {
        for actor in sessions {
            let Actor::Agent(id) = actor else { continue };
            let session = self.project.sessions.get_mut(id).unwrap();
            let session = std::sync::Arc::make_mut(session);
            session.last_seen = self.now;
            if active {
                session.last_active = self.now;
            }
        }
    }

    pub fn kinds(&self, id: TaskId) -> Vec<&'static str> {
        let of_task = self.journal.iter().filter(|e| e.task == Some(id));
        of_task.map(|e| e.body.kind()).collect()
    }
}

pub fn titled(title: &str) -> NewTask {
    NewTask {
        title: title.into(),
        criteria: vec!["Ça marche".into()],
        ..Default::default()
    }
}

pub fn claim(task: TaskId) -> Command {
    Command::Claim {
        task,
        scope: String::new(),
        reason: String::new(),
        branch: String::new(),
    }
}

pub fn release(task: TaskId, handoff: &str) -> Command {
    Command::Release {
        task,
        handoff: handoff.into(),
    }
}

pub fn note(task: TaskId, text: &str, next_step: &str) -> Command {
    Command::Note {
        task,
        text: text.into(),
        next_step: next_step.into(),
        corrects: None,
        images: Vec::new(),
    }
}

pub fn ask(task: TaskId, text: &str, blocking: bool) -> Command {
    Command::Ask {
        task,
        text: text.into(),
        options: Vec::new(),
        blocking,
    }
}

pub fn proof(criterion: i64, observed: &str) -> NewEvidence {
    NewEvidence {
        criterion,
        observed: observed.into(),
        ..Default::default()
    }
}

pub fn submit(task: TaskId) -> Command {
    Command::Submit {
        task,
        summary: "Fait".into(),
        evidence: vec![proof(1, "Vu de mes yeux")],
    }
}

pub fn close(task: TaskId) -> Command {
    Command::Close {
        task,
        comment: String::new(),
    }
}

pub fn send_back(task: TaskId, criteria: &[i64]) -> Command {
    Command::SendBack {
        task,
        reason: "À revoir".into(),
        criteria: criteria.to_vec(),
    }
}

pub fn cancel(task: TaskId) -> Command {
    Command::Cancel {
        task,
        reason: "Doublon".into(),
    }
}

pub fn update(task: TaskId, patch: TaskPatch) -> Command {
    Command::UpdateTask {
        task,
        patch,
        expected: None,
        reason: String::new(),
    }
}
