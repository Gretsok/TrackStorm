//! La seule porte d'entrée des modifications : une commande, son auteur et l'heure donnent un
//! nouvel état et ses événements, ou un refus expliqué. Rien n'est modifié en cas de refus.

use crate::{command::*, event::*, id::*, model::*, refusal::*, repository::*};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

type Result<T = ()> = std::result::Result<T, Refusal>;

/// Tâches créées en une fois, critères et étiquettes d'une tâche, options d'une question.
pub const MAX_BATCH: usize = 50;
pub const MAX_CRITERIA: usize = 30;
pub const MAX_TAGS: usize = 20;
pub const MAX_OPTIONS: usize = 6;
/// Captures d'un compte rendu, et poids de chacune : le projet reste un fichier qu'on copie.
pub const MAX_IMAGES: usize = 4;
pub const MAX_IMAGE_BYTES: usize = 1024 * 1024;

/// Les octets d'une capture, à écrire avec son événement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageData {
    pub number: i64,
    pub task: TaskId,
    pub seq: Seq,
    pub format: ImageFormat,
    pub data: Arc<[u8]>,
}

/// L'état obtenu et ce qu'il faut en écrire.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub project: Project,
    /// Vide : la commande n'avait rien à changer.
    pub events: Vec<Event>,
    pub changed_tasks: BTreeSet<TaskId>,
    pub created_tasks: Vec<TaskId>,
    pub created_session: Option<SessionId>,
    pub new_images: Vec<ImageData>,
}

/// Crée un projet : son état et son premier événement.
pub fn create_project(
    name: &str,
    prefix: &str,
    goal: &str,
    author: &str,
    now: Millis,
) -> Result<(Project, Event)> {
    let name = required(TextField::Name, name)?;
    let prefix = prefix.trim().to_uppercase();
    let valid = prefix.starts_with(|c: char| c.is_ascii_uppercase())
        && prefix.chars().all(|c| c.is_ascii_alphanumeric())
        && prefix.len() <= TextField::Prefix.max_length();
    if !valid {
        return Err(Refusal::InvalidPrefix);
    }
    let project = Project {
        id: ProjectId::new(),
        name: name.clone(),
        prefix,
        goal: optional(TextField::Goal, goal)?,
        plan: None,
        repository: None,
        policy: ClosingPolicy::default(),
        created_at: now,
        next_task: 1,
        next_question: 1,
        next_session: 1,
        next_image: 1,
        last_seq: 1,
        tasks: BTreeMap::new(),
        sessions: BTreeMap::new(),
    };
    let event = Event {
        seq: 1,
        at: now,
        by: Author::Human(author.to_owned()),
        task: None,
        body: EventBody::ProjectCreated { name },
    };
    Ok((project, event))
}

pub fn execute(
    project: &Project,
    actor: &Actor,
    command: &Command,
    now: Millis,
) -> Result<Outcome> {
    if let Actor::Agent(session) = actor
        && project.session(*session).is_none()
        && !matches!(command, Command::RegisterSession(_))
    {
        return Err(Refusal::UnknownSession);
    }
    let mut edit = Edit {
        actor: actor.clone(),
        me: actor.into(),
        now,
        out: Outcome {
            project: project.clone(),
            events: Vec::new(),
            changed_tasks: BTreeSet::new(),
            created_tasks: Vec::new(),
            created_session: None,
            new_images: Vec::new(),
        },
    };
    edit.run(command)?;
    Ok(edit.out)
}

/// Texte nettoyé : sans blancs autour, sans caractères de contrôle (PostgreSQL refuse le nul).
fn optional(field: TextField, text: &str) -> Result<String> {
    let kept = |c: &char| !c.is_control() || matches!(c, '\n' | '\t');
    let text: String = text.replace("\r\n", "\n").chars().filter(kept).collect();
    let text = text.trim();
    let (max, actual) = (field.max_length(), text.chars().count());
    if actual > max {
        return Err(Refusal::TooLong { field, max, actual });
    }
    Ok(text.to_owned())
}

fn required(field: TextField, text: &str) -> Result<String> {
    let text = optional(field, text)?;
    if text.is_empty() {
        return Err(Refusal::Empty(field));
    }
    Ok(text)
}

/// Un titre de rubrique s'écrit d'une seule façon, sans blancs en trop : sinon deux groupes
/// d'apparence identique partageraient le tableau.
fn group_name(text: &str) -> Result<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    optional(TextField::Group, &text)
}

fn branch_name(text: &str) -> Result<String> {
    let text = text.trim();
    let name = text.strip_prefix("refs/heads/").unwrap_or(text);
    // Avant tout nettoyage : un nom changé en silence désignerait une autre branche.
    if !name.is_empty() && !valid_branch(name) {
        return Err(Refusal::InvalidBranch);
    }
    optional(TextField::Branch, name)
}

fn at_most(count: usize, max: usize) -> Result {
    if count > max {
        return Err(Refusal::TooMany { max });
    }
    Ok(())
}

fn valid_date(date: &str) -> Result<String> {
    let invalid = || Refusal::InvalidDate(date.to_owned());
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(invalid());
    }
    let part = |range: std::ops::Range<usize>| {
        let digits = &date.get(range)?;
        digits
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| digits.parse::<u32>().ok())?
    };
    let (Some(year), Some(month), Some(day)) = (part(0..4), part(5..7), part(8..10)) else {
        return Err(invalid());
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    if !(1..=last).contains(&day) {
        return Err(invalid());
    }
    Ok(date.to_owned())
}

/// Une étiquette s'écrit d'une seule façon : « Base de données » et « base  de données » sont
/// la même.
pub fn normalize_tag(tag: &str) -> String {
    tag.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

struct Edit {
    actor: Actor,
    /// Le même, comme auteur.
    me: Author,
    now: Millis,
    out: Outcome,
}

impl Edit {
    fn run(&mut self, command: &Command) -> Result {
        match command {
            Command::RegisterSession(new) => self.register_session(new),
            Command::ChangeProject {
                name,
                goal,
                policy,
                reason,
            } => self.change_project(name.as_deref(), goal.as_deref(), *policy, reason),
            Command::WritePlan {
                text,
                expected,
                reason,
            } => self.write_plan(text, *expected, reason),
            Command::LinkRepository { repository } => self.link_repository(repository),
            Command::CreateTasks(tasks) => self.create_tasks(tasks),
            Command::UpdateTask {
                task,
                patch,
                expected,
                reason,
            } => self.update_task(*task, patch, *expected, reason),
            Command::Claim {
                task,
                scope,
                reason,
                branch,
            } => self.claim(*task, scope, reason, branch),
            Command::Join { task, scope } => self.join(*task, scope),
            Command::Assign { task, to, reason } => self.assign(*task, to, reason),
            Command::Release { task, handoff } => self.release(*task, handoff),
            Command::Note {
                task,
                text,
                next_step,
                corrects,
                images,
            } => self.note(*task, text, next_step, *corrects, images),
            Command::Message { task, text } => self.message(*task, text),
            Command::Decide { task, text } => self.decide(*task, text),
            Command::Verify { task, evidence } => {
                self.enter(*task)?;
                self.record_evidence(*task, evidence)
            }
            Command::Ask {
                task,
                text,
                options,
                blocking,
            } => self.ask(*task, text, options, *blocking),
            Command::Answer { question, text } => self.answer(*question, text),
            Command::WithdrawQuestion { question, reason } => {
                self.withdraw_question(*question, reason)
            }
            Command::Submit {
                task,
                summary,
                evidence,
            } => self.submit(*task, summary, evidence),
            Command::Close { task, comment } => self.close(*task, comment),
            Command::SendBack {
                task,
                reason,
                criteria,
            } => self.send_back(*task, reason, criteria),
            Command::Cancel { task, reason } => {
                let reason = required(TextField::Reason, reason)?;
                self.cancel(*task, &reason)
            }
            Command::Reopen { task, reason } => self.reopen(*task, reason),
        }
    }

    // --- Outils communs ---

    fn project(&self) -> &Project {
        &self.out.project
    }

    fn task(&self, id: TaskId) -> Result<&Task> {
        self.project().task(id).ok_or(Refusal::UnknownTask)
    }

    fn is_human(&self) -> bool {
        matches!(self.actor, Actor::Human(_))
    }

    fn human_only(&self, gesture: HumanGesture) -> Result {
        if self.is_human() {
            Ok(())
        } else {
            Err(Refusal::HumanOnly(gesture))
        }
    }

    /// Une IA dit pourquoi ; une personne peut s'en passer.
    fn reason_from_agent(&self, reason: &str) -> Result<String> {
        let reason = optional(TextField::Reason, reason)?;
        if reason.is_empty() && !self.is_human() {
            return Err(Refusal::ReasonRequired);
        }
        Ok(reason)
    }

    /// Modifie une tâche déjà contrôlée.
    fn change<T>(&mut self, id: TaskId, f: impl FnOnce(&mut Task) -> T) -> T {
        let (now, me) = (self.now, self.me.clone());
        let task = self.out.project.tasks.get_mut(&id);
        let task = Arc::make_mut(task.expect("the task was checked by the caller"));
        task.updated_at = now;
        task.touched_by_others |= me != task.created_by;
        self.out.changed_tasks.insert(id);
        f(task)
    }

    fn next_seq(&self) -> Seq {
        self.project().last_seq + 1
    }

    fn record_by(&mut self, by: Author, task: Option<TaskId>, body: EventBody) -> Seq {
        let seq = self.next_seq();
        self.out.project.last_seq = seq;
        self.out.events.push(Event {
            seq,
            at: self.now,
            by,
            task,
            body,
        });
        seq
    }

    fn record(&mut self, task: TaskId, body: EventBody) -> Seq {
        self.record_by(self.me.clone(), Some(task), body)
    }

    /// Le texte, signé et daté, de l'événement qu'on va écrire.
    fn stamp(&self, text: String) -> Stamped {
        Stamped {
            text,
            by: self.me.clone(),
            at: self.now,
            seq: self.next_seq(),
        }
    }

    // --- Projet et sessions ---

    fn register_session(&mut self, new: &NewSession) -> Result {
        let label = required(TextField::Label, &new.label)?;
        let declared = |value: &Option<String>| -> Result<Option<String>> {
            let text = value.as_deref().unwrap_or_default();
            Ok(Some(optional(TextField::Label, text)?).filter(|t| !t.is_empty()))
        };
        let session = Session {
            id: SessionId::new(),
            number: self.project().next_session,
            label,
            client: declared(&new.client)?,
            provider: declared(&new.provider)?,
            model: declared(&new.model)?,
            effort: declared(&new.effort)?,
            external_id: declared(&new.external_id)?,
            opened_by: optional(TextField::Label, &new.opened_by)?,
            created_at: self.now,
            last_seen: self.now,
            last_active: self.now,
            ended_at: None,
        };
        let id = session.id;
        self.out.project.next_session += 1;
        self.out.project.sessions.insert(id, Arc::new(session));
        self.out.created_session = Some(id);
        let body = EventBody::SessionRegistered { session: id };
        self.record_by(Author::Agent(id), None, body);
        Ok(())
    }

    fn change_project(
        &mut self,
        name: Option<&str>,
        goal: Option<&str>,
        policy: Option<ClosingPolicy>,
        reason: &str,
    ) -> Result {
        self.human_only(HumanGesture::ChangeProject)?;
        let reason = optional(TextField::Reason, reason)?;
        let mut changes = Changes::default();
        let project = &mut self.out.project;
        if let Some(name) = name {
            let name = required(TextField::Name, name)?;
            changes.replace(Field::Name, &mut project.name, name);
        }
        if let Some(goal) = goal {
            let goal = optional(TextField::Goal, goal)?;
            changes.replace(Field::Goal, &mut project.goal, goal);
        }
        if let Some(policy) = policy {
            let (before, after) = (policy_name(project.policy), policy_name(policy));
            changes.add(Field::Policy, before, after);
            project.policy = policy;
        }
        if !changes.0.is_empty() {
            let body = EventBody::ProjectChanged {
                changes: changes.0,
                reason,
            };
            self.record_by(self.me.clone(), None, body);
        }
        Ok(())
    }

    fn write_plan(&mut self, text: &str, expected: Option<Seq>, reason: &str) -> Result {
        let text = optional(TextField::Plan, text)?;
        // Une personne peut le retirer ; une IA qui n'a rien à écrire s'est trompée.
        if text.is_empty() && !self.is_human() {
            return Err(Refusal::Empty(TextField::Plan));
        }
        let plan = self.project().plan.as_ref();
        let current = plan.map_or(0, |p| p.seq);
        match expected {
            Some(read) if read != current => return Err(Refusal::RevisionConflict { current }),
            None if plan.is_some() => return Err(Refusal::RevisionRequired { current }),
            _ => {}
        }
        if plan.map_or("", |p| &p.text) == text {
            return Ok(());
        }
        let reason = if plan.is_some() {
            self.reason_from_agent(reason)?
        } else {
            optional(TextField::Reason, reason)?
        };
        let written = self.stamp(text.clone());
        self.out.project.plan = Some(written).filter(|p| !p.text.is_empty());
        self.record_by(
            self.me.clone(),
            None,
            EventBody::PlanWritten { text, reason },
        );
        Ok(())
    }

    /// Une IA dit quel est le dépôt tant que personne ne l'a fait ; ensuite, il est aux personnes.
    fn link_repository(&mut self, repository: &str) -> Result {
        let repository = normalize_repository(repository).ok_or(Refusal::InvalidRepository)?;
        let repository = optional(TextField::Link, &repository)?;
        let known = self.project().repository.clone();
        if known.is_some() || repository.is_empty() {
            self.human_only(HumanGesture::ChangeProject)?;
        }
        if known.as_ref() == Some(&repository) {
            return Ok(());
        }
        self.out.project.repository = Some(repository.clone());
        let body = EventBody::ProjectChanged {
            changes: vec![FieldChange {
                field: Field::Repository,
                number: None,
                before: known.unwrap_or_default(),
                after: repository,
            }],
            reason: String::new(),
        };
        self.record_by(self.me.clone(), None, body);
        Ok(())
    }

    // --- Tâches ---

    fn create_tasks(&mut self, tasks: &[NewTask]) -> Result {
        at_most(tasks.len(), MAX_BATCH)?;
        for new in tasks {
            self.create_task(new)?;
        }
        // Une fois tout le lot en place : un lien peut citer une tâche créée après.
        for (index, new) in tasks.iter().enumerate() {
            let id = self.out.created_tasks[index];
            if let Some(parent) = new.parent {
                let parent = self.batch_target(parent)?;
                self.check_parent(id, parent)?;
                self.change(id, |t| t.parent = Some(parent));
            }
            for target in &new.requires {
                let target = self.batch_target(*target)?;
                self.check_requires(id, target)?;
                self.change(id, |t| t.requires.insert(target));
            }
            for target in &new.related {
                let target = self.batch_target(*target)?;
                self.add_related(id, target)?;
            }
        }
        Ok(())
    }

    fn batch_target(&self, target: Target) -> Result<TaskId> {
        let id = match target {
            Target::Task(id) => id,
            Target::InBatch(index) => {
                let created = self.out.created_tasks.get(index);
                *created.ok_or(Refusal::UnknownTask)?
            }
        };
        self.task(id)?;
        Ok(id)
    }

    fn create_task(&mut self, new: &NewTask) -> Result {
        at_most(new.criteria.len(), MAX_CRITERIA)?;
        at_most(new.tags.len(), MAX_TAGS)?;
        let title = required(TextField::Title, &new.title)?;
        let mut criteria = Vec::new();
        for (text, number) in new.criteria.iter().zip(1..) {
            criteria.push(new_criterion(number, text)?);
        }
        let mut tags = BTreeSet::new();
        for tag in &new.tags {
            tags.insert(normalize_tag(&required(TextField::Tag, tag)?));
        }
        let task = Task {
            id: TaskId::new(),
            number: self.project().next_task,
            parent: None,
            title: title.clone(),
            group: group_name(&new.group)?,
            description: optional(TextField::Description, &new.description)?,
            status: Status::Todo,
            priority: new.priority,
            tags,
            due: new.due.as_deref().map(valid_date).transpose()?,
            closer: None,
            next_criterion: criteria.len() as i64 + 1,
            criteria,
            requires: BTreeSet::new(),
            related: BTreeSet::new(),
            participations: Vec::new(),
            questions: Vec::new(),
            created_by: self.me.clone(),
            created_at: self.now,
            updated_at: self.now,
            closed_at: None,
            revision: 1,
            touched_by_others: false,
            last_decision: None,
            resume_point: None,
            summary: None,
            last_report: None,
            branch: String::new(),
        };
        let id = task.id;
        self.out.project.next_task += 1;
        self.out.project.tasks.insert(id, Arc::new(task));
        self.out.changed_tasks.insert(id);
        self.out.created_tasks.push(id);
        self.record(id, EventBody::TaskCreated { title });
        Ok(())
    }

    /// `from` ne peut-elle finir qu'après `to` ? Une tâche attend ses prérequis et ses enfants : une
    /// boucle mêlant les deux bloquerait toutes ses tâches pour toujours.
    fn waits_for(&self, from: TaskId, to: TaskId) -> bool {
        let mut children: BTreeMap<TaskId, Vec<TaskId>> = BTreeMap::new();
        for task in self.project().all_tasks() {
            if let Some(parent) = task.parent {
                children.entry(parent).or_default().push(task.id);
            }
        }
        let (mut seen, mut stack) = (BTreeSet::new(), vec![from]);
        while let Some(id) = stack.pop() {
            if id == to {
                return true;
            }
            if seen.insert(id) {
                stack.extend(children.get(&id).into_iter().flatten());
                stack.extend(self.project().task(id).iter().flat_map(|t| &t.requires));
            }
        }
        false
    }

    /// `parent` peut-il devenir celui de `task` ?
    fn check_parent(&self, task: TaskId, parent: TaskId) -> Result {
        let status = self.task(parent)?.status;
        if !status.is_open() {
            return Err(Refusal::WrongStatus(status));
        }
        if self.waits_for(task, parent) {
            return Err(Refusal::Cycle(parent));
        }
        Ok(())
    }

    fn check_requires(&self, task: TaskId, target: TaskId) -> Result {
        let status = self.task(target)?.status;
        if status == Status::Cancelled {
            return Err(Refusal::WrongStatus(status));
        }
        if self.waits_for(target, task) {
            return Err(Refusal::Cycle(target));
        }
        Ok(())
    }

    /// Le lien « voir aussi » se lit des deux côtés.
    fn add_related(&mut self, id: TaskId, target: TaskId) -> Result<bool> {
        self.task(target)?;
        if id == target {
            return Err(Refusal::Cycle(target));
        }
        if self.task(id)?.related.contains(&target) {
            return Ok(false);
        }
        self.change(id, |t| t.related.insert(target));
        self.change(target, |t| t.related.insert(id));
        Ok(true)
    }

    /// Une tâche commencée est à son responsable ; à faire, chacun peut encore la préparer.
    fn can_edit(&self, task: &Task) -> Result {
        if self.is_human() {
            return if task.status.is_open() {
                Ok(())
            } else {
                Err(Refusal::WrongStatus(task.status))
            };
        }
        match (task.status, task.owner()) {
            (Status::Todo | Status::InProgress, Some(owner)) if owner.who == self.me => Ok(()),
            (Status::Todo, None) => Ok(()),
            (Status::Todo | Status::InProgress, owner) => Err(self.not_owner(task, owner)),
            (status, _) => Err(Refusal::WrongStatus(status)),
        }
    }

    fn not_owner(&self, task: &Task, owner: Option<&Participation>) -> Refusal {
        if let Some(by) = self.taken_over_by(task) {
            return Refusal::ParticipationLost { by };
        }
        Refusal::NotOwner {
            owner: owner.map(|p| p.who.clone()),
        }
    }

    /// Celui qui a repris la tâche à l'auteur de la commande, s'il n'y est pas revenu depuis.
    fn taken_over_by(&self, task: &Task) -> Option<Author> {
        let last = task.participations.iter().rfind(|p| p.who == self.me)?;
        match &last.ended {
            Some((_, Ending::TakenOver(by))) => Some(by.clone()),
            _ => None,
        }
    }

    fn update_task(
        &mut self,
        id: TaskId,
        patch: &TaskPatch,
        expected: Option<i64>,
        reason: &str,
    ) -> Result {
        let before = self.task(id)?.clone();
        self.can_edit(&before)?;
        let current = before.revision;
        match expected {
            Some(read) if read != current => return Err(Refusal::RevisionConflict { current }),
            None if patch.replaces_text() => return Err(Refusal::RevisionRequired { current }),
            _ => {}
        }
        let mut task = before.clone();
        let mut changes = Changes::default();
        if let Some(title) = &patch.title {
            let title = required(TextField::Title, title)?;
            changes.replace(Field::Title, &mut task.title, title);
        }
        if let Some(text) = &patch.description {
            let text = optional(TextField::Description, text)?;
            changes.replace(Field::Description, &mut task.description, text);
        }
        self.edit_criteria(&mut task, patch, &mut changes)?;
        if !changes.0.is_empty() {
            task.revision += 1;
        }
        // Un critère ajouté n'efface rien : il se passe d'explication.
        let texts_replaced = !changes.0.is_empty() && patch.replaces_text();
        if let Some(group) = &patch.group {
            let group = group_name(group)?;
            changes.replace(Field::Group, &mut task.group, group);
        }
        if let Some(priority) = patch.priority {
            let name = |p: Priority| format!("{p:?}");
            changes.add(Field::Priority, &name(task.priority), &name(priority));
            task.priority = priority;
        }
        if let Some(branch) = &patch.branch {
            let branch = branch_name(branch)?;
            changes.replace(Field::Branch, &mut task.branch, branch);
        }
        let priority_changed = task.priority != before.priority;
        if let Some(due) = &patch.due {
            let due = due.as_deref().map(valid_date).transpose()?;
            let text = |d: &Option<String>| d.clone().unwrap_or_default();
            changes.add(Field::Due, &text(&task.due), &text(&due));
            task.due = due;
        }
        for tag in &patch.add_tags {
            let tag = normalize_tag(&required(TextField::Tag, tag)?);
            if task.tags.insert(tag.clone()) {
                changes.add(Field::Tag, "", &tag);
            }
        }
        for tag in &patch.remove_tags {
            let tag = normalize_tag(tag);
            if task.tags.remove(&tag) {
                changes.add(Field::Tag, &tag, "");
            }
        }
        at_most(task.tags.len(), MAX_TAGS)?;
        self.edit_closer_and_parent(&mut task, patch, &mut changes)?;
        let reason = if texts_replaced || priority_changed || !patch.remove_requires.is_empty() {
            self.reason_from_agent(reason)?
        } else {
            optional(TextField::Reason, reason)?
        };
        if !changes.0.is_empty() {
            self.change(id, |t| {
                // Ces deux champs viennent d'être posés par `change`, pas par la copie.
                task.updated_at = t.updated_at;
                task.touched_by_others = t.touched_by_others;
                *t = task;
            });
        }
        // Après : une boucle se cherche avec le nouveau parent en place.
        self.edit_links(id, patch, &mut changes)?;
        if changes.0.is_empty() {
            return Ok(());
        }
        self.record(
            id,
            EventBody::TaskChanged {
                changes: changes.0,
                reason,
            },
        );
        Ok(())
    }

    fn edit_criteria(&self, task: &mut Task, patch: &TaskPatch, changes: &mut Changes) -> Result {
        for (number, text) in &patch.edit_criteria {
            let text = required(TextField::Criterion, text)?;
            let criterion = task.criteria.iter_mut().find(|c| c.number == *number);
            let criterion = criterion.ok_or(Refusal::UnknownCriterion(*number))?;
            if criterion.text != text {
                let before = std::mem::replace(&mut criterion.text, text.clone());
                changes.criterion(*number, before, text);
                // La preuve portait sur l'ancien texte.
                criterion.evidence = None;
            }
        }
        for number in &patch.remove_criteria {
            let index = task.criteria.iter().position(|c| c.number == *number);
            let index = index.ok_or(Refusal::UnknownCriterion(*number))?;
            let removed = task.criteria.remove(index);
            changes.criterion(*number, removed.text, String::new());
        }
        for text in &patch.add_criteria {
            let criterion = new_criterion(task.next_criterion, text)?;
            task.next_criterion += 1;
            changes.criterion(criterion.number, String::new(), criterion.text.clone());
            task.criteria.push(criterion);
        }
        at_most(task.criteria.len(), MAX_CRITERIA)
    }

    fn edit_closer_and_parent(
        &self,
        task: &mut Task,
        patch: &TaskPatch,
        changes: &mut Changes,
    ) -> Result {
        if let Some(closer) = patch.closer {
            self.human_only(HumanGesture::ChangeCloser)?;
            changes.add(Field::Closer, closer_name(task.closer), closer_name(closer));
            task.closer = closer;
        }
        if let Some(parent) = patch.parent
            && parent != task.parent
        {
            if let Some(parent) = parent {
                self.check_parent(task.id, parent)?;
            }
            let project = self.project();
            let weaker = project.closer(task) == Closer::Human
                && project.closer_with_parent(task, parent) == Closer::Agent;
            if weaker && !self.can_reclassify(task) {
                return Err(Refusal::HumanOnly(HumanGesture::WeakenCloser));
            }
            let name = |p: Option<TaskId>| p.map_or_else(String::new, |p| project.task_ref(p));
            changes.add(Field::Parent, &name(task.parent), &name(parent));
            task.parent = parent;
        }
        Ok(())
    }

    /// Une IA range librement ce qu'elle vient de créer. Au-delà, faire d'une tâche principale une
    /// sous-tâche lui permettrait de la clore à la place d'un humain.
    fn can_reclassify(&self, task: &Task) -> bool {
        self.is_human()
            || (task.created_by == self.me
                && !task.touched_by_others
                && task.status == Status::Todo)
    }

    fn edit_links(&mut self, id: TaskId, patch: &TaskPatch, changes: &mut Changes) -> Result {
        for target in &patch.remove_requires {
            if self.task(id)?.requires.contains(target) {
                self.change(id, |t| t.requires.remove(target));
                changes.add(Field::Requires, &self.project().task_ref(*target), "");
            }
        }
        for target in &patch.add_requires {
            self.check_requires(id, *target)?;
            if !self.task(id)?.requires.contains(target) {
                self.change(id, |t| t.requires.insert(*target));
                changes.add(Field::Requires, "", &self.project().task_ref(*target));
            }
        }
        for target in &patch.remove_related {
            if self.task(id)?.related.contains(target) {
                self.change(id, |t| t.related.remove(target));
                self.change(*target, |t| t.related.remove(&id));
                changes.add(Field::Related, &self.project().task_ref(*target), "");
            }
        }
        for target in &patch.add_related {
            if self.add_related(id, *target)? {
                changes.add(Field::Related, "", &self.project().task_ref(*target));
            }
        }
        Ok(())
    }

    // --- Participation ---

    fn start_participation(&mut self, id: TaskId, who: Author, role: Role, scope: String) {
        let participation = Participation {
            id: ParticipationId::new(),
            who,
            role,
            scope,
            started_at: self.now,
            ended: None,
        };
        self.change(id, |t| t.participations.push(participation));
    }

    fn end_participation(&mut self, id: TaskId, who: &Author, ending: Ending) {
        let now = self.now;
        self.change(id, |t| {
            let active = t.participations.iter_mut();
            for p in active.filter(|p| p.ended.is_none() && p.who == *who) {
                p.ended = Some((now, ending.clone()));
            }
        });
    }

    fn end_all_participations(&mut self, id: TaskId) {
        let now = self.now;
        self.change(id, |t| {
            let active = t.participations.iter_mut();
            for p in active.filter(|p| p.ended.is_none()) {
                p.ended = Some((now, Ending::TaskEnded));
            }
        });
    }

    fn claim(&mut self, id: TaskId, scope: &str, reason: &str, branch: &str) -> Result {
        let task = self.task(id)?.clone();
        let branch = branch_name(branch)?;
        let scope = optional(TextField::Scope, scope)?;
        let mut reason = optional(TextField::Reason, reason)?;
        match task.status {
            Status::Todo => {
                let obstacles = self.project().obstacles_to_start(&task);
                if !obstacles.is_empty() {
                    return Err(Refusal::NotReady(obstacles));
                }
            }
            Status::InProgress => {}
            status => return Err(Refusal::WrongStatus(status)),
        }
        let from = task.owner().map(|p| p.who.clone());
        if from.as_ref() == Some(&self.me) {
            if task.status == Status::InProgress {
                let patch = TaskPatch {
                    branch: Some(branch).filter(|b| !b.is_empty()),
                    ..TaskPatch::default()
                };
                return self.update_task(id, &patch, None, "");
            }
            // Confiée à cette personne, qui la démarre : rien à reprendre.
        } else if let Some(owner) = task.owner() {
            let presence = self.project().owner_presence(&task, self.now);
            let presence = presence.unwrap_or(Presence::Gone);
            if presence == Presence::Active && !self.is_human() {
                return Err(Refusal::AlreadyClaimed {
                    owner: owner.who.clone(),
                    scope: owner.scope.clone(),
                    presence,
                });
            }
            if presence == Presence::Silent {
                reason = self.reason_from_agent(&reason)?;
            }
            // Retirer son travail à quelqu'un de présent se justifie, même entre humains.
            if presence == Presence::Active && reason.is_empty() {
                return Err(Refusal::ReasonRequired);
            }
            let taken_over = Ending::TakenOver(self.me.clone());
            self.end_participation(id, &owner.who.clone(), taken_over);
        }
        let me = self.me.clone();
        if from.as_ref() == Some(&me) {
            // Le travail commence maintenant, pas quand on l'a confié.
            let (now, scope) = (self.now, scope.clone());
            self.change(id, |t| {
                let mine = |p: &&mut Participation| p.ended.is_none() && p.who == me;
                for participation in t.participations.iter_mut().filter(mine) {
                    participation.started_at = now;
                    participation.scope = scope.clone();
                }
            });
        } else {
            self.end_participation(id, &me, Ending::Promoted);
            self.start_participation(id, me.clone(), Role::Owner, scope.clone());
        }
        let branch = self.branch_to_start(&task, branch);
        self.change(id, |t| {
            t.status = Status::InProgress;
            if !branch.is_empty() {
                t.branch.clone_from(&branch);
            }
        });
        let from = from.filter(|f| *f != self.me);
        self.record(
            id,
            EventBody::Claimed {
                scope,
                from,
                reason,
                branch,
            },
        );
        Ok(())
    }

    /// La branche à noter en prenant `task` ; vide si elle en a déjà une qui convient.
    fn branch_to_start(&self, task: &Task, given: String) -> String {
        let project = self.project();
        match project.branch_of(task) {
            "" if given.is_empty() && project.repository().is_some() => {
                suggested_branch(&project.prefix, task.number, &task.title)
            }
            known if given == known => String::new(),
            _ => given,
        }
    }

    fn join(&mut self, id: TaskId, scope: &str) -> Result {
        let task = self.task(id)?;
        let scope = optional(TextField::Scope, scope)?;
        if !task.status.is_open() {
            return Err(Refusal::WrongStatus(task.status));
        }
        if task.participation_of(&self.me).is_some() {
            return Ok(());
        }
        self.start_participation(id, self.me.clone(), Role::Contributor, scope.clone());
        self.record(id, EventBody::Joined { scope });
        Ok(())
    }

    /// Avant d'écrire dans une tâche. Une session y entre d'elle-même comme contributrice ; un
    /// humain écrit où il veut sans participer. Qui ajoute un mot à un travail déjà rendu n'y revient
    /// pas : le responsable passerait pour un simple contributeur.
    fn enter(&mut self, id: TaskId) -> Result {
        let task = self.task(id)?;
        if self.is_human() {
            return Ok(());
        }
        if let Some(by) = self.taken_over_by(task) {
            return Err(Refusal::ParticipationLost { by });
        }
        let handed_in = !matches!(task.status, Status::Todo | Status::InProgress);
        if handed_in && task.participations.iter().any(|p| p.who == self.me) {
            return Ok(());
        }
        self.join(id, "")
    }

    fn assign(&mut self, id: TaskId, to: &Actor, reason: &str) -> Result {
        self.human_only(HumanGesture::Assign)?;
        let to = match to {
            Actor::Human(name) => Author::Human(required(TextField::Name, name)?),
            Actor::Agent(session) => {
                let session = self.project().session(*session);
                let session = session.ok_or(Refusal::UnknownSession)?;
                if session.presence(self.now) == Presence::Gone {
                    return Err(Refusal::AgentGone);
                }
                Author::Agent(session.id)
            }
        };
        let reason = optional(TextField::Reason, reason)?;
        let task = self.task(id)?;
        if !matches!(task.status, Status::Todo | Status::InProgress) {
            return Err(Refusal::WrongStatus(task.status));
        }
        let from = task.owner().map(|p| p.who.clone());
        if from.as_ref() == Some(&to) {
            return Ok(());
        }
        if let Some(from) = &from {
            self.end_participation(id, from, Ending::TakenOver(to.clone()));
        }
        self.end_participation(id, &to, Ending::Promoted);
        self.start_participation(id, to.clone(), Role::Owner, String::new());
        self.record(id, EventBody::Assigned { to, from, reason });
        Ok(())
    }

    fn release(&mut self, id: TaskId, handoff: &str) -> Result {
        let task = self.task(id)?.clone();
        let handoff = optional(TextField::NextStep, handoff)?;
        let Some(mine) = task.participation_of(&self.me) else {
            return Err(self.not_owner(&task, task.owner()));
        };
        let role = mine.role;
        let started = task.status == Status::InProgress;
        if role == Role::Owner && started && handoff.is_empty() {
            return Err(Refusal::HandoffRequired);
        }
        self.end_participation(id, &self.me.clone(), Ending::Left);
        if !handoff.is_empty() {
            let point = self.stamp(handoff.clone());
            self.change(id, |t| t.resume_point = Some(point));
        }
        if role == Role::Owner && started {
            self.change(id, |t| t.status = Status::Todo);
        }
        self.record(id, EventBody::Left { role, handoff });
        Ok(())
    }

    // --- Notes, questions, décisions ---

    fn note(
        &mut self,
        id: TaskId,
        text: &str,
        next_step: &str,
        corrects: Option<Seq>,
        images: &[NewImage],
    ) -> Result {
        let text = required(TextField::Note, text)?;
        let next_step = optional(TextField::NextStep, next_step)?;
        at_most(images.len(), MAX_IMAGES)?;
        self.enter(id)?;
        let images = images
            .iter()
            .map(|new| self.add_image(id, new))
            .collect::<Result<Vec<_>>>()?;
        if !next_step.is_empty() {
            let point = self.stamp(next_step.clone());
            self.change(id, |t| t.resume_point = Some(point));
        }
        let report = self.stamp(text.clone());
        self.change(id, |t| t.last_report = Some(report));
        self.record(
            id,
            EventBody::Progress {
                text,
                next_step,
                corrects,
                images,
            },
        );
        Ok(())
    }

    /// Numérote une capture du prochain événement.
    fn add_image(&mut self, task: TaskId, new: &NewImage) -> Result<Image> {
        let caption = required(TextField::Caption, &new.caption)?;
        let bytes = new.data.len();
        if bytes == 0 || bytes > MAX_IMAGE_BYTES || new.width < 1 || new.height < 1 {
            return Err(Refusal::InvalidImage);
        }
        let number = self.project().next_image;
        self.out.project.next_image += 1;
        self.out.new_images.push(ImageData {
            number,
            task,
            seq: self.next_seq(),
            format: new.format,
            data: Arc::clone(&new.data),
        });
        Ok(Image {
            number,
            caption,
            format: new.format,
            width: new.width,
            height: new.height,
            bytes: bytes as i64,
            removed: false,
        })
    }

    fn message(&mut self, id: TaskId, text: &str) -> Result {
        self.human_only(HumanGesture::Message)?;
        let text = required(TextField::Message, text)?;
        let status = self.task(id)?.status;
        if !status.is_open() {
            return Err(Refusal::WrongStatus(status));
        }
        self.change(id, |_| ());
        self.record(id, EventBody::Message { text });
        Ok(())
    }

    fn decide(&mut self, id: TaskId, text: &str) -> Result {
        let text = required(TextField::Decision, text)?;
        self.enter(id)?;
        let decision = self.stamp(text.clone());
        self.change(id, |t| t.last_decision = Some(decision));
        self.record(
            id,
            EventBody::Decision {
                text,
                question: None,
            },
        );
        Ok(())
    }

    fn record_evidence(&mut self, id: TaskId, evidence: &[NewEvidence]) -> Result {
        for new in evidence {
            let number = new.criterion;
            if self.task(id)?.criterion(number).is_none() {
                return Err(Refusal::UnknownCriterion(number));
            }
            let evidence = Evidence {
                observed: required(TextField::Observed, &new.observed)?,
                limits: optional(TextField::Limits, &new.limits)?,
                link: optional(TextField::Link, &new.link)?,
                by: self.me.clone(),
                at: self.now,
                seq: self.next_seq(),
            };
            let body = EventBody::Verified {
                criterion: number,
                observed: evidence.observed.clone(),
                limits: evidence.limits.clone(),
                link: evidence.link.clone(),
            };
            self.change(id, |t| {
                for criterion in t.criteria.iter_mut().filter(|c| c.number == number) {
                    criterion.evidence = Some(evidence.clone());
                }
            });
            self.record(id, body);
        }
        Ok(())
    }

    fn ask(&mut self, id: TaskId, text: &str, options: &[String], blocking: bool) -> Result {
        let text = required(TextField::Question, text)?;
        at_most(options.len(), MAX_OPTIONS)?;
        let options = options
            .iter()
            .map(|o| required(TextField::Option, o))
            .collect::<Result<Vec<_>>>()?;
        let status = self.task(id)?.status;
        if !status.is_open() {
            return Err(Refusal::WrongStatus(status));
        }
        self.enter(id)?;
        let number = self.project().next_question;
        self.out.project.next_question += 1;
        let question = Question {
            id: QuestionId::new(),
            number,
            asked: self.stamp(text.clone()),
            options: options.clone(),
            blocking,
            outcome: None,
        };
        self.change(id, |t| t.questions.push(question));
        self.record(
            id,
            EventBody::QuestionAsked {
                number,
                text,
                options,
                blocking,
            },
        );
        Ok(())
    }

    /// La tâche d'une question encore ouverte, et son auteur.
    fn open_question(&self, number: i64) -> Result<(TaskId, Author)> {
        let found = self.project().question(number);
        let (task, question) = found.ok_or(Refusal::UnknownQuestion(number))?;
        if !question.is_open() {
            return Err(Refusal::QuestionClosed(number));
        }
        Ok((task.id, question.asked.by.clone()))
    }

    fn close_question(&mut self, task: TaskId, number: i64, outcome: QuestionOutcome) {
        self.change(task, |t| {
            for question in t.questions.iter_mut().filter(|q| q.number == number) {
                question.outcome = Some(outcome.clone());
            }
        });
    }

    fn answer(&mut self, number: i64, text: &str) -> Result {
        self.human_only(HumanGesture::Answer)?;
        let text = required(TextField::Answer, text)?;
        let (task, _) = self.open_question(number)?;
        let answer = self.stamp(text.clone());
        self.close_question(task, number, QuestionOutcome::Answered(answer.clone()));
        self.change(task, |t| t.last_decision = Some(answer));
        self.record(
            task,
            EventBody::Decision {
                text,
                question: Some(number),
            },
        );
        Ok(())
    }

    fn withdraw_question(&mut self, number: i64, reason: &str) -> Result {
        let (task, author) = self.open_question(number)?;
        if author != self.me {
            self.human_only(HumanGesture::WithdrawOthersQuestion)?;
        }
        let reason = self.reason_from_agent(reason)?;
        let withdrawn = QuestionOutcome::Withdrawn(self.stamp(reason.clone()));
        self.close_question(task, number, withdrawn);
        self.record(task, EventBody::QuestionWithdrawn { number, reason });
        Ok(())
    }

    // --- Fin de tâche ---

    fn submit(&mut self, id: TaskId, summary: &str, evidence: &[NewEvidence]) -> Result {
        let summary = required(TextField::Summary, summary)?;
        let task = self.task(id)?.clone();
        if task.status != Status::InProgress {
            return Err(match self.taken_over_by(&task) {
                Some(by) => Refusal::ParticipationLost { by },
                None => Refusal::WrongStatus(task.status),
            });
        }
        if !self.is_human() && task.owner().is_none_or(|p| p.who != self.me) {
            return Err(self.not_owner(&task, task.owner()));
        }
        let proven = evidence.iter().map(|e| e.criterion).collect();
        let obstacles = self.project().obstacles_to_submit(&task, &proven);
        if !obstacles.is_empty() {
            return Err(Refusal::NotReady(obstacles));
        }
        self.record_evidence(id, evidence)?;
        let stamped = self.stamp(summary.clone());
        self.change(id, |t| {
            t.status = Status::InReview;
            t.summary = Some(stamped);
        });
        self.end_all_participations(id);
        self.record(id, EventBody::Submitted { summary });
        self.close_if_possible(id);
        Ok(())
    }

    /// Clôt une tâche soumise dont la règle n'attend pas d'humain, puis celles qui n'attendaient
    /// qu'elle.
    fn close_if_possible(&mut self, id: TaskId) {
        let mut waiting = vec![id];
        while let Some(id) = waiting.pop() {
            let Some(task) = self.project().task(id) else {
                continue;
            };
            let closes_itself = task.status == Status::InReview
                && self.project().closer(task) == Closer::Agent
                && self.project().obstacles_to_close(task).is_empty();
            if closes_itself {
                let by = task
                    .summary
                    .as_ref()
                    .map_or(Author::System, |s| s.by.clone());
                self.mark_closed(id, Status::Done);
                let comment = String::new();
                self.record_by(by, Some(id), EventBody::Closed { comment });
                waiting.extend(self.project().dependents(id).map(|t| t.id));
            }
        }
    }

    fn mark_closed(&mut self, id: TaskId, status: Status) {
        let now = self.now;
        self.change(id, |t| {
            t.status = status;
            t.closed_at = Some(now);
        });
        self.end_all_participations(id);
    }

    fn close(&mut self, id: TaskId, comment: &str) -> Result {
        self.human_only(HumanGesture::Close)?;
        let comment = optional(TextField::Comment, comment)?;
        let task = self.task(id)?.clone();
        if !task.status.is_open() {
            return Err(Refusal::WrongStatus(task.status));
        }
        // Sans soumission, le commentaire est la seule trace de ce qui a été fait.
        if task.status != Status::InReview && comment.is_empty() {
            return Err(Refusal::ReasonRequired);
        }
        let obstacles = self.project().obstacles_to_close(&task);
        if !obstacles.is_empty() {
            return Err(Refusal::NotReady(obstacles));
        }
        if task.status != Status::InReview {
            let stamped = self.stamp(comment.clone());
            self.change(id, |t| t.summary = Some(stamped));
        }
        self.mark_closed(id, Status::Done);
        self.record(id, EventBody::Closed { comment });
        let dependents: Vec<_> = self.project().dependents(id).map(|t| t.id).collect();
        for dependent in dependents {
            self.close_if_possible(dependent);
        }
        Ok(())
    }

    fn send_back(&mut self, id: TaskId, reason: &str, criteria: &[i64]) -> Result {
        self.human_only(HumanGesture::SendBack)?;
        let reason = required(TextField::Reason, reason)?;
        let task = self.task(id)?;
        if task.status != Status::InReview {
            return Err(Refusal::WrongStatus(task.status));
        }
        if let Some(unknown) = criteria.iter().find(|n| task.criterion(**n).is_none()) {
            return Err(Refusal::UnknownCriterion(*unknown));
        }
        let refused = |c: &Criterion| criteria.is_empty() || criteria.contains(&c.number);
        let point = self.stamp(reason.clone());
        self.change(id, |t| {
            t.status = Status::InProgress;
            // Une preuve refusée ne doit pas repasser sans être refaite.
            for criterion in t.criteria.iter_mut().filter(|c| refused(c)) {
                criterion.evidence = None;
            }
            t.resume_point = Some(point);
        });
        self.return_to_author(id);
        let criteria = criteria.to_vec();
        self.record(id, EventBody::SentBack { reason, criteria });
        Ok(())
    }

    /// Qui a fait le travail le corrige, s'il est encore là. Parti, la tâche est à reprendre.
    fn return_to_author(&mut self, id: TaskId) {
        let task = self.project().task(id);
        let mut owners = task.iter().flat_map(|t| t.participations.iter().rev());
        let last = owners.find(|p| p.role == Role::Owner).cloned();
        let Some(last) = last.filter(|p| p.ended.is_some()) else {
            return;
        };
        let present = match &last.who {
            Author::Agent(session) => {
                let session = self.project().session(*session);
                session.is_some_and(|s| s.presence(self.now) == Presence::Active)
            }
            _ => true,
        };
        if present {
            // Il a pu rejoindre la tâche pendant qu'elle attendait la validation.
            self.end_participation(id, &last.who, Ending::Promoted);
            self.start_participation(id, last.who, Role::Owner, last.scope);
        }
    }

    fn cancel(&mut self, id: TaskId, reason: &str) -> Result {
        let task = self.task(id)?;
        if !task.status.is_open() {
            return Err(Refusal::WrongStatus(task.status));
        }
        if !self.is_human() && !self.is_only_mine(task) {
            return Err(Refusal::HumanOnly(HumanGesture::Cancel));
        }
        let open_children: Vec<_> = self
            .project()
            .children(id)
            .filter(|c| c.status.is_open())
            .map(|c| c.id)
            .collect();
        for child in open_children {
            self.cancel(child, reason)?;
        }
        self.mark_closed(id, Status::Cancelled);
        let reason = reason.to_owned();
        self.record(id, EventBody::Cancelled { reason });
        Ok(())
    }

    /// Créée par l'auteur de la commande, et personne d'autre n'y a touché.
    fn is_only_mine(&self, task: &Task) -> bool {
        task.created_by == self.me && !task.touched_by_others
    }

    fn reopen(&mut self, id: TaskId, reason: &str) -> Result {
        self.human_only(HumanGesture::Reopen)?;
        let reason = required(TextField::Reason, reason)?;
        let task = self.task(id)?;
        if task.status.is_open() {
            return Err(Refusal::WrongStatus(task.status));
        }
        // Un parent clos avec un enfant ouvert serait un mensonge.
        if let Some(parent) = task.parent
            && let status = self.task(parent)?.status
            && !status.is_open()
        {
            return Err(Refusal::WrongStatus(status));
        }
        let point = self.stamp(reason.clone());
        self.change(id, |t| {
            t.status = Status::Todo;
            t.closed_at = None;
            t.resume_point = Some(point);
            for criterion in &mut t.criteria {
                criterion.evidence = None;
            }
        });
        self.record(id, EventBody::Reopened { reason });
        Ok(())
    }
}

fn new_criterion(number: i64, text: &str) -> Result<Criterion> {
    Ok(Criterion {
        id: CriterionId::new(),
        number,
        text: required(TextField::Criterion, text)?,
        evidence: None,
    })
}

fn policy_name(policy: ClosingPolicy) -> &'static str {
    match policy {
        ClosingPolicy::MainTasks => "main_tasks",
        ClosingPolicy::Human => "human",
        ClosingPolicy::Agent => "agent",
    }
}

fn closer_name(closer: Option<Closer>) -> &'static str {
    match closer {
        None => "",
        Some(Closer::Human) => "human",
        Some(Closer::Agent) => "agent",
    }
}

#[derive(Default)]
struct Changes(Vec<FieldChange>);

impl Changes {
    /// Note le changement, s'il y en a un.
    fn add(&mut self, field: Field, before: &str, after: &str) {
        if before != after {
            self.0.push(FieldChange {
                field,
                number: None,
                before: before.to_owned(),
                after: after.to_owned(),
            });
        }
    }

    fn replace(&mut self, field: Field, current: &mut String, after: String) {
        self.add(field, current, &after);
        *current = after;
    }

    fn criterion(&mut self, number: i64, before: String, after: String) {
        self.0.push(FieldChange {
            field: Field::Criterion,
            number: Some(number),
            before,
            after,
        });
    }
}
