//! L'affichage au terminal.

use std::io::{Result, Write};
use trackstorm_core::*;
use trackstorm_text::{Phrases, policy_text, presence_text, relative_time, role_text, status_text};

pub struct View<'a> {
    pub phrases: Phrases<'a>,
    pub now: Millis,
    pub me: &'a str,
    pub out: &'a mut dyn Write,
}

impl View<'_> {
    fn tr(&self, key: &'static str) -> &'static str {
        self.phrases.lang.tr(key)
    }

    fn colon(&self) -> &'static str {
        self.phrases.lang.colon()
    }

    fn ago(&self, then: Millis) -> String {
        relative_time(self.phrases.lang, self.now, then)
    }

    pub fn project(&mut self) -> Result<()> {
        let project = self.phrases.project;
        writeln!(self.out, "{} ({})", project.name, project.prefix)?;
        if !project.goal.is_empty() {
            writeln!(self.out, "{}", project.goal)?;
        }
        let policy = policy_text(self.phrases.lang, project.policy);
        let (name, colon) = (self.tr("field.policy"), self.colon());
        writeln!(self.out, "{name}{colon}{policy}")?;
        self.field("field.repository", project.repository().unwrap_or_default())
    }

    pub fn plan(&mut self) -> Result<()> {
        let Some(plan) = &self.phrases.project.plan else {
            return writeln!(self.out, "{}", self.tr("cli.plan_none"));
        };
        let by = self.phrases.author(&plan.by);
        writeln!(self.out, "{}\n\n{by}, {}", plan.text, self.ago(plan.at))
    }

    pub fn status(&mut self) -> Result<()> {
        self.project()?;
        let project = self.phrases.project;
        let count = |status| project.all_tasks().filter(|t| t.status == status).count();
        let counters = [
            ("todo", count(Status::Todo).to_string()),
            ("in_progress", count(Status::InProgress).to_string()),
            ("in_review", count(Status::InReview).to_string()),
            ("done", count(Status::Done).to_string()),
        ];
        let counters = counters.each_ref().map(|(k, v)| (*k, v.as_str()));
        let text = self.phrases.lang.tr_with("cli.counters", &counters);
        writeln!(self.out, "{text}")?;

        writeln!(self.out, "\n{}", self.tr("cli.inbox"))?;
        let inbox = project.inbox(self.me, self.now);
        if inbox.is_empty() {
            writeln!(self.out, "  {}", self.tr("cli.nothing"))?;
        }
        for item in inbox {
            let expected = match item.expected {
                Expected::Answer(n) => {
                    let n = n.to_string();
                    self.phrases.lang.tr_with("cli.answer", &[("n", &n)])
                }
                Expected::Review => self.tr("cli.review").into(),
                Expected::FixPrerequisite => self.tr("cli.fix_prerequisite").into(),
                Expected::DoIt => self.tr("cli.do_it").into(),
                Expected::Resume => self.tr("cli.resume").into(),
            };
            let since = self.ago(item.since);
            let task = project.task_ref(item.task.id);
            writeln!(
                self.out,
                "  {task}  {} — {expected} ({since})",
                item.task.title
            )?;
            if let Expected::Answer(n) = item.expected
                && let Some((_, question)) = project.question(n)
            {
                writeln!(self.out, "      {}", indented(&question.asked.text))?;
                for option in &question.options {
                    writeln!(self.out, "      • {option}")?;
                }
            }
        }

        let running: Vec<_> = project
            .all_tasks()
            .filter(|t| t.status == Status::InProgress)
            .collect();
        if !running.is_empty() {
            writeln!(self.out, "\n{}", self.tr("cli.running"))?;
            for task in running {
                self.line(task)?;
            }
        }
        Ok(())
    }

    /// Statut montré : « Bloquée » et « À reprendre » l'emportent sur « En cours ».
    fn shown_status(&self, task: &Task) -> &'static str {
        if task.is_blocked() {
            self.tr("status.blocked")
        } else if self.phrases.project.needs_resuming(task, self.now) {
            self.tr("status.to_resume")
        } else {
            status_text(self.phrases.lang, task.status)
        }
    }

    /// Le responsable ; une fois la tâche soumise, celui qui l'a menée jusque-là.
    fn owner(&self, task: &Task) -> String {
        let Some(owner) = task.owner() else {
            let mut owners = task.participations.iter().rev();
            let last = owners.find(|p| p.role == Role::Owner);
            return match last.filter(|_| matches!(task.status, Status::InReview | Status::Done)) {
                Some(last) => self.phrases.author(&last.who),
                None => self.tr("cli.no_owner").into(),
            };
        };
        let name = self.phrases.author(&owner.who);
        match self.phrases.project.owner_presence(task, self.now) {
            Some(presence) if matches!(owner.who, Author::Agent(_)) => {
                format!("{name}, {}", presence_text(self.phrases.lang, presence))
            }
            _ => name,
        }
    }

    fn line(&mut self, task: &Task) -> Result<()> {
        let reference = self.phrases.project.task_ref(task.id);
        let (status, owner) = (self.shown_status(task), self.owner(task));
        writeln!(
            self.out,
            "  {reference}  {:?}  [{status}] {} — {owner}",
            task.priority, task.title
        )
    }

    pub fn list(&mut self, all: bool, words: &str) -> Result<()> {
        let words = fold(words);
        let project = self.phrases.project;
        let mut tasks: Vec<_> = project
            .all_tasks()
            .filter(|t| all || t.status.is_open())
            .filter(|t| {
                let group = project.group_of(t);
                let text = fold(&format!("{} {group} {}", t.title, t.description));
                words.split_whitespace().all(|w| text.contains(w))
            })
            .collect();
        tasks.sort_by_key(|t| (t.priority, t.number));
        if tasks.is_empty() {
            writeln!(self.out, "{}", self.tr("cli.no_task"))?;
        }
        // Les groupes dans l'ordre où ils sont apparus ; ce qui n'en a pas, à la fin.
        let mut groups: Vec<(i64, &str)> = Vec::new();
        for task in &tasks {
            let group = project.group_of(task);
            match groups.iter_mut().find(|(_, name)| *name == group) {
                Some((first, _)) => *first = task.number.min(*first),
                None => groups.push((task.number, group)),
            }
        }
        groups.sort_by_key(|(first, name)| (name.is_empty(), *first));
        let titled = groups.iter().any(|(_, name)| !name.is_empty());
        for (_, group) in groups {
            if titled {
                let none = self.tr("cli.no_group");
                let title = if group.is_empty() { none } else { group };
                writeln!(self.out, "{title}")?;
            }
            for task in tasks.iter().filter(|t| project.group_of(t) == group) {
                self.line(task)?;
            }
        }
        Ok(())
    }

    fn field(&mut self, key: &'static str, text: &str) -> Result<()> {
        if text.is_empty() {
            return Ok(());
        }
        let (name, colon) = (self.tr(key), self.colon());
        writeln!(self.out, "{name}{colon}{}", indented(text))
    }

    pub fn task(&mut self, id: TaskId, events: &[Event]) -> Result<()> {
        let project = self.phrases.project;
        let Some(task) = project.task(id) else {
            return Ok(());
        };
        writeln!(self.out, "{}  {}", project.task_ref(id), task.title)?;
        let status = self.shown_status(task);
        writeln!(
            self.out,
            "{status} · {:?} · {}",
            task.priority,
            self.owner(task)
        )?;
        self.field("field.group", project.group_of(task))?;
        self.field("field.description", &task.description)?;
        if let Some(parent) = task.parent {
            self.field("field.parent", &self.named(parent))?;
        }
        self.field("field.due", task.due.as_deref().unwrap_or_default())?;
        let tags: Vec<_> = task.tags.iter().map(String::as_str).collect();
        self.field("field.tag", &tags.join(", "))?;
        if project.repository().is_some() {
            self.field("field.branch", project.branch_of(task))?;
        }
        for id in &task.requires {
            self.field("field.requires", &self.named(*id))?;
        }
        for child in project.children(id) {
            self.field("field.children", &self.named(child.id))?;
        }
        for id in &task.related {
            self.field("field.related", &self.named(*id))?;
        }

        for question in task.open_questions() {
            writeln!(
                self.out,
                "\nQ{} — {}{}{}",
                question.number,
                self.phrases.author(&question.asked.by),
                self.phrases.lang.colon(),
                indented(&question.asked.text)
            )?;
            for option in &question.options {
                writeln!(self.out, "  • {option}")?;
            }
        }
        if let Some(decision) = &task.last_decision {
            writeln!(self.out)?;
            let by = self.phrases.author(&decision.by);
            let text = format!("{} ({by}, {})", decision.text, self.ago(decision.at));
            self.field("field.last_decision", &text)?;
        }
        if let Some(point) = task.next_step() {
            self.field("field.resume_point", &point.text)?;
        }
        if let Some(summary) = &task.summary {
            self.field("field.summary", &summary.text)?;
        }

        if !task.criteria.is_empty() {
            writeln!(self.out, "\n{}", self.tr("field.criteria"))?;
        }
        for criterion in &task.criteria {
            let mark = if criterion.evidence.is_some() {
                "x"
            } else {
                " "
            };
            writeln!(
                self.out,
                "  [{mark}] {}. {}",
                criterion.number, criterion.text
            )?;
            let Some(evidence) = &criterion.evidence else {
                writeln!(self.out, "      {}", self.tr("cli.unproven"))?;
                continue;
            };
            let author = self.phrases.author(&evidence.by);
            let lang = self.phrases.lang;
            let declared = lang.tr_with("cli.declared", &[("author", &author)]);
            writeln!(
                self.out,
                "      {} ({declared})",
                indented(&evidence.observed)
            )?;
            for (key, text) in [
                ("field.limits", &evidence.limits),
                ("field.link", &evidence.link),
            ] {
                if !text.is_empty() {
                    let (name, colon) = (self.tr(key), self.colon());
                    writeln!(self.out, "      {name}{colon}{text}")?;
                }
            }
        }
        self.participants(task)?;
        writeln!(self.out, "\n{}", self.tr("field.recent"))?;
        self.events(events)
    }

    fn participants(&mut self, task: &Task) -> Result<()> {
        // Chacun une fois, avec son dernier rôle : celui qui valide veut savoir qui a travaillé,
        // même parti.
        let mut participants: Vec<&Participation> = Vec::new();
        for participation in &task.participations {
            participants.retain(|p| p.who != participation.who);
            participants.push(participation);
        }
        if participants.is_empty() {
            return Ok(());
        }
        writeln!(self.out, "\n{}", self.tr("field.participants"))?;
        for participation in participants {
            let who = self.phrases.author(&participation.who);
            let role = role_text(self.phrases.lang, participation.role);
            write!(self.out, "  {who}, {role}")?;
            if !participation.scope.is_empty() {
                let colon = self.colon();
                write!(self.out, "{colon}{}", participation.scope)?;
            }
            if let Author::Agent(id) = participation.who
                && let Some(session) = self.phrases.project.session(id)
            {
                let not_given = self.tr("cli.not_given");
                let shown = |value: &Option<String>| value.clone().unwrap_or(not_given.into());
                let (client, model) = (shown(&session.client), shown(&session.model));
                write!(self.out, " ({client}, {model}, {})", shown(&session.effort))?;
            }
            if let Some((at, _)) = participation.ended {
                let at = self.ago(at);
                let ended = self.phrases.lang.tr_with("cli.ended", &[("when", &at)]);
                write!(self.out, " — {ended}")?;
            }
            writeln!(self.out)?;
        }
        Ok(())
    }

    fn named(&self, id: TaskId) -> String {
        let project = self.phrases.project;
        let Some(task) = project.task(id) else {
            return String::new();
        };
        let status = self.shown_status(task);
        format!("{} [{status}] {}", project.task_ref(id), task.title)
    }

    pub fn events(&mut self, events: &[Event]) -> Result<()> {
        for event in events {
            let text = self.phrases.event(&event.body);
            let author = self.phrases.author(&event.by);
            let task = event.task.map(|id| self.phrases.project.task_ref(id));
            let task = task.map_or_else(String::new, |t| format!(" {t}"));
            writeln!(
                self.out,
                "  {}{task} · {author} {} ({})",
                event.seq,
                text.headline,
                self.ago(event.at)
            )?;
            for (name, text) in &text.details {
                let colon = self.phrases.lang.colon();
                writeln!(self.out, "      {name}{colon}{}", indented(text))?;
            }
        }
        Ok(())
    }
}

/// Les lignes suivantes d'un texte restent sous la première.
fn indented(text: &str) -> String {
    text.replace('\n', "\n        ")
}
