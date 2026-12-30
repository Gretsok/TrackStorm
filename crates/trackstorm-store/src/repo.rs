//! Lecture et écriture de l'état et du journal. Un seul SQL pour les deux moteurs.

use crate::sql::{Connection, Dialect, Result, Row, Value, corrupt};
use serde::{Serialize, de::DeserializeOwned};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use trackstorm_core::*;
use uuid::Uuid;

// --- Valeurs ---

/// Le nom stable d'une valeur énumérée : celui que `serde` lui donne.
fn name<T: Serialize>(value: &T) -> Value {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name.into(),
        _ => unreachable!("only unit variants are stored by name"),
    }
}

fn from_name<T: DeserializeOwned>(name: String) -> Result<T> {
    serde_json::from_value(serde_json::Value::String(name))
        .map_err(|e| corrupt(format!("unknown value: {e}")))
}

fn json<T: Serialize>(value: &T) -> Value {
    serde_json::to_string(value)
        .expect("our own types always serialise")
        .into()
}

fn from_json<T: DeserializeOwned>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|e| corrupt(format!("unreadable content: {e}")))
}

fn opt_json<T: Serialize>(value: Option<&T>) -> Value {
    value.map_or(Value::Null, json)
}

fn opt_from_json<T: DeserializeOwned>(text: Option<String>) -> Result<Option<T>> {
    text.map(|t| from_json(&t)).transpose()
}

fn author(author: &Author) -> Value {
    match author {
        Author::Human(name) => format!("human:{name}").into(),
        Author::Agent(session) => format!("agent:{session}").into(),
        Author::System => "system".into(),
    }
}

fn from_author(text: &str) -> Result<Author> {
    if text == "system" {
        return Ok(Author::System);
    }
    match text.split_once(':') {
        Some(("human", name)) => Ok(Author::Human(name.to_owned())),
        Some(("agent", id)) => Uuid::parse_str(id)
            .map(|id| Author::Agent(SessionId(id)))
            .map_err(|_| corrupt("invalid session in an author")),
        _ => Err(corrupt("unknown author")),
    }
}

// --- État ---

/// Prend le verrou d'écriture du projet ; rend le dernier événement et l'heure de la base.
/// SQLite : `BEGIN IMMEDIATE` tient déjà le verrou, et l'heure est celle du poste (`None`).
pub(crate) fn lock(c: &mut Connection) -> Result<(Seq, Option<Millis>)> {
    if c.dialect() == Dialect::Postgres {
        c.query("SELECT id FROM project WHERE id = 1 FOR UPDATE", &[])?;
    }
    head(c)
}

/// Dernier événement et heure de la base partagée, commune à tous les postes.
pub(crate) fn head(c: &mut Connection) -> Result<(Seq, Option<Millis>)> {
    match c.dialect() {
        Dialect::Sqlite => {
            let sql = "SELECT last_seq FROM project WHERE id = 1";
            Ok((c.query_single_row(sql, &[], "project")?.int(0)?, None))
        }
        Dialect::Postgres => {
            let sql = "SELECT last_seq, \
                       CAST(floor(extract(epoch FROM clock_timestamp()) * 1000) AS BIGINT) \
                       FROM project WHERE id = 1";
            let row = c.query_single_row(sql, &[], "project")?;
            Ok((row.int(0)?, Some(row.int(1)?)))
        }
    }
}

pub(crate) fn read_project(c: &mut Connection) -> Result<Project> {
    let row = c.query_single_row(
        "SELECT uuid, name, prefix, goal, policy, created_at, next_task, next_question, \
         next_session, last_seq, next_image, plan, repository FROM project WHERE id = 1",
        &[],
        "project",
    )?;
    let mut project = Project {
        id: ProjectId(row.uuid(0)?),
        name: row.text(1)?,
        prefix: row.text(2)?,
        goal: row.text(3)?,
        policy: from_name(row.text(4)?)?,
        created_at: row.int(5)?,
        next_task: row.int(6)?,
        next_question: row.int(7)?,
        next_session: row.int(8)?,
        last_seq: row.int(9)?,
        next_image: row.int(10)?,
        plan: opt_from_json(row.opt_text(11)?)?,
        repository: row.opt_text(12)?,
        tasks: BTreeMap::new(),
        sessions: BTreeMap::new(),
    };
    let sessions = c.query(
        "SELECT id, number, label, client, provider, model, effort, external_id, opened_by, \
         created_at, last_seen, last_active, ended_at FROM sessions",
        &[],
    )?;
    for row in &sessions {
        let session = read_session(row)?;
        project.sessions.insert(session.id, Arc::new(session));
    }
    for task in read_tasks(c)?.into_values() {
        project.tasks.insert(task.id, Arc::new(task));
    }
    project.check().map_err(corrupt)?;
    Ok(project)
}

fn read_session(row: &Row) -> Result<Session> {
    Ok(Session {
        id: SessionId(row.uuid(0)?),
        number: row.int(1)?,
        label: row.text(2)?,
        client: row.opt_text(3)?,
        provider: row.opt_text(4)?,
        model: row.opt_text(5)?,
        effort: row.opt_text(6)?,
        external_id: row.opt_text(7)?,
        opened_by: row.text(8)?,
        created_at: row.int(9)?,
        last_seen: row.int(10)?,
        last_active: row.int(11)?,
        ended_at: row.opt_int(12)?,
    })
}

type Tasks = BTreeMap<Uuid, Task>;

fn read_tasks(c: &mut Connection) -> Result<Tasks> {
    let rows = c.query(
        "SELECT id, number, parent_id, title, description, status, priority, due, closer, \
         next_criterion, created_by, created_at, updated_at, closed_at, revision, \
         touched_by_others, last_decision, resume_point, summary, group_name, last_report, \
         branch FROM tasks",
        &[],
    )?;
    let mut tasks = Tasks::new();
    for row in &rows {
        let task = Task {
            id: TaskId(row.uuid(0)?),
            number: row.int(1)?,
            parent: row.opt_uuid(2)?.map(TaskId),
            title: row.text(3)?,
            description: row.text(4)?,
            status: from_name(row.text(5)?)?,
            priority: from_name(row.text(6)?)?,
            tags: BTreeSet::new(),
            due: row.opt_text(7)?,
            closer: row.opt_text(8)?.map(from_name).transpose()?,
            criteria: Vec::new(),
            next_criterion: row.int(9)?,
            requires: BTreeSet::new(),
            related: BTreeSet::new(),
            participations: Vec::new(),
            questions: Vec::new(),
            created_by: from_author(&row.text(10)?)?,
            created_at: row.int(11)?,
            updated_at: row.int(12)?,
            closed_at: row.opt_int(13)?,
            revision: row.int(14)?,
            touched_by_others: row.boolean(15)?,
            last_decision: opt_from_json(row.opt_text(16)?)?,
            resume_point: opt_from_json(row.opt_text(17)?)?,
            summary: opt_from_json(row.opt_text(18)?)?,
            group: row.text(19)?,
            last_report: opt_from_json(row.opt_text(20)?)?,
            branch: row.text(21)?,
        };
        tasks.insert(task.id.0, task);
    }
    let mut each = |sql: &str, add: &dyn Fn(&mut Task, &Row) -> Result<()>| -> Result<()> {
        for row in &c.query(sql, &[])? {
            let task = tasks.get_mut(&row.uuid(0)?);
            add(task.ok_or_else(|| corrupt("row of an unknown task"))?, row)?;
        }
        Ok(())
    };
    each(
        "SELECT task_id, id, number, text, evidence FROM criteria ORDER BY task_id, position",
        &|task, row| {
            task.criteria.push(Criterion {
                id: CriterionId(row.uuid(1)?),
                number: row.int(2)?,
                text: row.text(3)?,
                evidence: opt_from_json(row.opt_text(4)?)?,
            });
            Ok(())
        },
    )?;
    each(
        "SELECT task_id, target_id, relation FROM task_links",
        &|task, row| {
            let target = TaskId(row.uuid(1)?);
            match row.text(2)?.as_str() {
                "requires" => task.requires.insert(target),
                "related" => task.related.insert(target),
                _ => return Err(corrupt("unknown relation")),
            };
            Ok(())
        },
    )?;
    each("SELECT task_id, tag FROM task_tags", &|task, row| {
        task.tags.insert(row.text(1)?);
        Ok(())
    })?;
    each(
        "SELECT task_id, id, who, role, scope, started_at, ended_at, ending \
         FROM participations ORDER BY task_id, position",
        &|task, row| {
            let ending: Option<Ending> = opt_from_json(row.opt_text(7)?)?;
            task.participations.push(Participation {
                id: ParticipationId(row.uuid(1)?),
                who: from_author(&row.text(2)?)?,
                role: from_name(row.text(3)?)?,
                scope: row.text(4)?,
                started_at: row.int(5)?,
                ended: row.opt_int(6)?.zip(ending),
            });
            Ok(())
        },
    )?;
    each(
        "SELECT task_id, id, number, asked, options, blocking, outcome, resolution \
         FROM questions ORDER BY number",
        &|task, row| {
            let resolution: Option<Stamped> = opt_from_json(row.opt_text(7)?)?;
            let outcome = match (row.opt_text(6)?.as_deref(), resolution) {
                (None, None) => None,
                (Some("answered"), Some(text)) => Some(QuestionOutcome::Answered(text)),
                (Some("withdrawn"), Some(text)) => Some(QuestionOutcome::Withdrawn(text)),
                _ => return Err(corrupt("unknown question outcome")),
            };
            task.questions.push(Question {
                id: QuestionId(row.uuid(1)?),
                number: row.int(2)?,
                asked: from_json(&row.text(3)?)?,
                options: from_json(&row.text(4)?)?,
                blocking: row.boolean(5)?,
                outcome,
            });
            Ok(())
        },
    )?;
    Ok(tasks)
}

/// La présence change sans événement : elle se relit à chaque fois.
pub(crate) fn refresh_presence(c: &mut Connection, project: &mut Project) -> Result<()> {
    for row in &c.query(
        "SELECT id, last_seen, last_active, ended_at FROM sessions",
        &[],
    )? {
        let Some(session) = project.sessions.get_mut(&SessionId(row.uuid(0)?)) else {
            continue;
        };
        let fresh = (row.int(1)?, row.int(2)?, row.opt_int(3)?);
        if (session.last_seen, session.last_active, session.ended_at) != fresh {
            let session = Arc::make_mut(session);
            (session.last_seen, session.last_active, session.ended_at) = fresh;
        }
    }
    Ok(())
}

fn insert(c: &mut Connection, table: &str, columns: &str, values: &[Value]) -> Result<()> {
    let marks = vec!["?"; values.len()].join(", ");
    let sql = format!("INSERT INTO {table} ({columns}) VALUES ({marks})");
    c.execute(&sql, values)?;
    Ok(())
}

pub(crate) fn insert_project(c: &mut Connection, p: &Project) -> Result<()> {
    insert(
        c,
        "project",
        "id, uuid, name, prefix, goal, policy, created_at, next_task, next_question, \
         next_session, last_seq, next_image, plan, repository",
        &[
            1_i64.into(),
            p.id.0.into(),
            p.name.as_str().into(),
            p.prefix.as_str().into(),
            p.goal.as_str().into(),
            name(&p.policy),
            p.created_at.into(),
            p.next_task.into(),
            p.next_question.into(),
            p.next_session.into(),
            p.last_seq.into(),
            p.next_image.into(),
            opt_json(p.plan.as_ref()),
            p.repository.clone().into(),
        ],
    )
}

pub(crate) fn update_project(c: &mut Connection, p: &Project) -> Result<()> {
    c.execute(
        "UPDATE project SET uuid = ?, name = ?, goal = ?, policy = ?, next_task = ?, \
         next_question = ?, next_session = ?, last_seq = ?, next_image = ?, plan = ?, \
         repository = ? WHERE id = 1",
        &[
            p.id.0.into(),
            p.name.as_str().into(),
            p.goal.as_str().into(),
            name(&p.policy),
            p.next_task.into(),
            p.next_question.into(),
            p.next_session.into(),
            p.last_seq.into(),
            p.next_image.into(),
            opt_json(p.plan.as_ref()),
            p.repository.clone().into(),
        ],
    )?;
    Ok(())
}

pub(crate) fn insert_session(c: &mut Connection, s: &Session) -> Result<()> {
    insert(
        c,
        "sessions",
        "id, number, label, client, provider, model, effort, external_id, opened_by, \
         created_at, last_seen, last_active, ended_at",
        &[
            s.id.0.into(),
            s.number.into(),
            s.label.as_str().into(),
            s.client.clone().into(),
            s.provider.clone().into(),
            s.model.clone().into(),
            s.effort.clone().into(),
            s.external_id.clone().into(),
            s.opened_by.as_str().into(),
            s.created_at.into(),
            s.last_seen.into(),
            s.last_active.into(),
            Value::from_optional_int(s.ended_at),
        ],
    )
}

/// Une session qui se manifeste est de nouveau là, même après un départ annoncé.
pub(crate) fn touch_session(
    c: &mut Connection,
    id: SessionId,
    now: Millis,
    active: bool,
) -> Result<()> {
    let sql = if active {
        "UPDATE sessions SET last_seen = ?, last_active = ?, ended_at = NULL WHERE id = ?"
    } else {
        "UPDATE sessions SET last_seen = ?, ended_at = NULL WHERE id = ?"
    };
    let mut values = vec![now.into()];
    if active {
        values.push(now.into());
    }
    values.push(id.0.into());
    c.execute(sql, &values)?;
    Ok(())
}

pub(crate) fn end_session(c: &mut Connection, id: SessionId, now: Millis) -> Result<()> {
    c.execute(
        "UPDATE sessions SET ended_at = ? WHERE id = ?",
        &[now.into(), id.0.into()],
    )?;
    Ok(())
}

/// Écrit ce qui a changé dans une tâche. `before` : `None` pour une nouvelle tâche.
pub(crate) fn write_task(c: &mut Connection, task: &Task, before: Option<&Task>) -> Result<()> {
    let id = Value::from(task.id.0);
    let columns = [
        ("parent_id", Value::from(task.parent.map(|p| p.0))),
        ("title", task.title.as_str().into()),
        ("group_name", task.group.as_str().into()),
        ("description", task.description.as_str().into()),
        ("status", name(&task.status)),
        ("priority", name(&task.priority)),
        ("due", task.due.clone().into()),
        ("closer", task.closer.as_ref().map_or(Value::Null, name)),
        ("next_criterion", task.next_criterion.into()),
        ("updated_at", task.updated_at.into()),
        ("closed_at", Value::from_optional_int(task.closed_at)),
        ("revision", task.revision.into()),
        ("touched_by_others", task.touched_by_others.into()),
        ("last_decision", opt_json(task.last_decision.as_ref())),
        ("resume_point", opt_json(task.resume_point.as_ref())),
        ("summary", opt_json(task.summary.as_ref())),
        ("last_report", opt_json(task.last_report.as_ref())),
        ("branch", task.branch.as_str().into()),
    ];
    let (names, mut values): (Vec<_>, Vec<_>) = columns.into_iter().unzip();
    if before.is_some() {
        let set: Vec<_> = names.iter().map(|n| format!("{n} = ?")).collect();
        values.push(id.clone());
        let sql = format!("UPDATE tasks SET {} WHERE id = ?", set.join(", "));
        c.execute(&sql, &values)?;
    } else {
        values.extend([
            id.clone(),
            task.number.into(),
            author(&task.created_by),
            task.created_at.into(),
        ]);
        let columns = format!("{}, id, number, created_by, created_at", names.join(", "));
        insert(c, "tasks", &columns, &values)?;
    }

    // Listes courtes : réécrites entières dès qu'elles changent.
    let mut rewrite = |table: &str, changed: bool, columns: &str, rows: Vec<Vec<Value>>| {
        if !changed {
            return Ok(());
        }
        if before.is_some() {
            let sql = format!("DELETE FROM {table} WHERE task_id = ?");
            c.execute(&sql, std::slice::from_ref(&id))?;
        }
        for mut row in rows {
            row.push(id.clone());
            insert(c, table, &format!("{columns}, task_id"), &row)?;
        }
        Ok(())
    };
    rewrite(
        "criteria",
        before.is_none_or(|b| b.criteria != task.criteria),
        "id, position, number, text, evidence",
        (0_i64..)
            .zip(&task.criteria)
            .map(|(position, criterion)| {
                vec![
                    criterion.id.0.into(),
                    position.into(),
                    criterion.number.into(),
                    criterion.text.as_str().into(),
                    opt_json(criterion.evidence.as_ref()),
                ]
            })
            .collect(),
    )?;
    let requires = task.requires.iter().map(|t| (t, "requires"));
    let related = task.related.iter().map(|t| (t, "related"));
    rewrite(
        "task_links",
        before.is_none_or(|b| b.requires != task.requires || b.related != task.related),
        "target_id, relation",
        requires
            .chain(related)
            .map(|(target, relation)| vec![target.0.into(), relation.into()])
            .collect(),
    )?;
    rewrite(
        "task_tags",
        before.is_none_or(|b| b.tags != task.tags),
        "tag",
        task.tags.iter().map(|t| vec![t.as_str().into()]).collect(),
    )?;
    rewrite(
        "participations",
        before.is_none_or(|b| b.participations != task.participations),
        "id, position, who, role, scope, started_at, ended_at, ending",
        (0_i64..)
            .zip(&task.participations)
            .map(|(position, p)| {
                let ended = p.ended.as_ref();
                vec![
                    p.id.0.into(),
                    position.into(),
                    author(&p.who),
                    name(&p.role),
                    p.scope.as_str().into(),
                    p.started_at.into(),
                    Value::from_optional_int(ended.map(|(at, _)| *at)),
                    opt_json(ended.map(|(_, ending)| ending)),
                ]
            })
            .collect(),
    )?;
    rewrite(
        "questions",
        before.is_none_or(|b| b.questions != task.questions),
        "id, number, asked, options, blocking, outcome, resolution",
        task.questions
            .iter()
            .map(|q| {
                let (outcome, resolution) = match &q.outcome {
                    None => (Value::Null, Value::Null),
                    Some(QuestionOutcome::Answered(text)) => ("answered".into(), json(text)),
                    Some(QuestionOutcome::Withdrawn(text)) => ("withdrawn".into(), json(text)),
                };
                vec![
                    q.id.0.into(),
                    q.number.into(),
                    json(&q.asked),
                    json(&q.options),
                    q.blocking.into(),
                    outcome,
                    resolution,
                ]
            })
            .collect(),
    )
}

// --- Journal ---

pub(crate) fn insert_event(
    c: &mut Connection,
    event: &Event,
    request: Option<RequestId>,
) -> Result<()> {
    insert(
        c,
        "events",
        "seq, at, author, task_id, kind, content, request_id",
        &[
            event.seq.into(),
            event.at.into(),
            author(&event.by),
            event.task.map(|t| t.0).into(),
            event.body.kind().into(),
            json(&event.body),
            request.map(|r| r.0).into(),
        ],
    )
}

fn read_event(row: &Row) -> Result<Event> {
    let body: EventBody = from_json(&row.text(4)?)?;
    Ok(Event {
        seq: row.int(0)?,
        at: row.int(1)?,
        by: from_author(&row.text(2)?)?,
        task: row.opt_uuid(3)?.map(TaskId),
        body,
    })
}

const EVENT_COLUMNS: &str = "seq, at, author, task_id, content";

/// Ce qu'on veut lire du journal.
#[derive(Clone, Debug, Default)]
pub struct EventFilter {
    pub task: Option<TaskId>,
    pub after: Option<Seq>,
    pub before: Option<Seq>,
    /// Voir [`EventBody::KINDS`]. Vide : tous.
    pub kinds: Vec<String>,
    /// Du plus récent au plus ancien.
    pub newest_first: bool,
    pub limit: i64,
}

/// Le journal, jusqu'à `last_seq` compris.
pub(crate) fn read_events(
    c: &mut Connection,
    filter: &EventFilter,
    last_seq: Seq,
) -> Result<Vec<Event>> {
    let (mut conditions, mut values) = (vec!["seq <= ?".to_owned()], vec![last_seq.into()]);
    let mut add = |condition: &str, value: Value| {
        conditions.push(condition.to_owned());
        values.push(value);
    };
    if let Some(task) = filter.task {
        add("task_id = ?", task.0.into());
    }
    if let Some(after) = filter.after {
        add("seq > ?", after.into());
    }
    if let Some(before) = filter.before {
        add("seq < ?", before.into());
    }
    if !filter.kinds.is_empty() {
        let marks = vec!["?"; filter.kinds.len()].join(", ");
        conditions.push(format!("kind IN ({marks})"));
        values.extend(filter.kinds.iter().map(|k| Value::from(k.as_str())));
    }
    values.push(filter.limit.into());
    let order = if filter.newest_first { "DESC" } else { "ASC" };
    let sql = format!(
        "SELECT {EVENT_COLUMNS} FROM events WHERE {} ORDER BY seq {order} LIMIT ?",
        conditions.join(" AND ")
    );
    c.query(&sql, &values)?.iter().map(read_event).collect()
}

/// Les événements qu'une demande a déjà produits.
pub(crate) fn events_of_request(c: &mut Connection, request: RequestId) -> Result<Vec<Event>> {
    let sql = format!("SELECT {EVENT_COLUMNS} FROM events WHERE request_id = ? ORDER BY seq");
    let rows = c.query(&sql, &[request.0.into()])?;
    rows.iter().map(read_event).collect()
}

// --- Captures ---

/// Une capture rangée dans le projet.
#[derive(Clone, PartialEq, Eq)]
pub struct StoredImage {
    pub format: ImageFormat,
    pub data: Vec<u8>,
}

impl std::fmt::Debug for StoredImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "StoredImage({:?}, {} bytes)",
            self.format,
            self.data.len()
        )
    }
}

pub(crate) fn insert_image(c: &mut Connection, image: &ImageData) -> Result<()> {
    insert(
        c,
        "images",
        "number, task_id, seq, format, data",
        &[
            image.number.into(),
            image.task.0.into(),
            image.seq.into(),
            name(&image.format),
            Value::Bytes(image.data.to_vec()),
        ],
    )
}

pub(crate) fn read_image(c: &mut Connection, number: i64) -> Result<Option<StoredImage>> {
    let sql = "SELECT format, data FROM images WHERE number = ?";
    let Some(row) = c.query(sql, &[number.into()])?.into_iter().next() else {
        return Ok(None);
    };
    let (format, data) = (from_name(row.text(0)?)?, row.bytes(1)?);
    // Un fichier venu d'ailleurs ne doit pas faire lire n'importe quoi à l'affichage.
    if data.len() > MAX_IMAGE_BYTES {
        return Err(corrupt("oversized image"));
    }
    Ok(Some(StoredImage { format, data }))
}

/// Efface les octets d'une capture et le dit dans son événement ; rend la tâche, ou `None` si la
/// capture n'existe pas ou plus.
pub(crate) fn remove_image(c: &mut Connection, number: i64) -> Result<Option<TaskId>> {
    let sql = "SELECT i.task_id, e.seq, e.content FROM images i JOIN events e ON e.seq = i.seq \
               WHERE i.number = ?";
    let rows = c.query(sql, &[number.into()])?;
    let Some(row) = rows.first() else {
        return Ok(None);
    };
    let mut body: EventBody = from_json(&row.text(2)?)?;
    if let EventBody::Progress { images, .. } = &mut body {
        for image in images.iter_mut().filter(|i| i.number == number) {
            image.removed = true;
        }
    }
    let sql = "UPDATE events SET content = ? WHERE seq = ?";
    c.execute(sql, &[json(&body), row.int(1)?.into()])?;
    c.execute("DELETE FROM images WHERE number = ?", &[number.into()])?;
    Ok(Some(TaskId(row.uuid(0)?)))
}

// --- Retrait d'un texte ---

/// Ce qui remplace un texte retiré. Le même dans toutes les langues.
pub const REDACTED: &str = "████";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Text {
    Plain,
    Json,
    /// Un nom qui doit rester valide : retiré en entier.
    Name,
}
use Text::{Json, Name, Plain};

/// Colonnes qui portent du texte libre : clé primaire, colonne, et ce qu'elle contient.
const TEXT_COLUMNS: [(&str, &str, &str, Text); 26] = [
    ("project", "id", "name", Plain),
    ("project", "id", "goal", Plain),
    ("project", "id", "plan", Json),
    ("project", "id", "repository", Name),
    ("sessions", "id", "label", Plain),
    ("sessions", "id", "client", Plain),
    ("sessions", "id", "provider", Plain),
    ("sessions", "id", "model", Plain),
    ("sessions", "id", "effort", Plain),
    ("sessions", "id", "external_id", Plain),
    ("tasks", "id", "title", Plain),
    ("tasks", "id", "group_name", Plain),
    ("tasks", "id", "description", Plain),
    ("tasks", "id", "last_decision", Json),
    ("tasks", "id", "resume_point", Json),
    ("tasks", "id", "summary", Json),
    ("tasks", "id", "last_report", Json),
    ("tasks", "id", "branch", Name),
    ("criteria", "id", "text", Plain),
    ("criteria", "id", "evidence", Json),
    ("task_tags", "task_id", "tag", Plain),
    ("participations", "id", "scope", Plain),
    ("questions", "id", "asked", Json),
    ("questions", "id", "options", Json),
    ("questions", "id", "resolution", Json),
    ("events", "seq", "content", Json),
];

/// Clés dont la valeur est un nom du format ou un auteur, pas un texte libre.
const STRUCTURAL_KEYS: [&str; 8] = [
    "kind", "field", "role", "by", "from", "to", "session", "format",
];

fn redact_json(value: &mut serde_json::Value, secret: &str) {
    match value {
        serde_json::Value::String(text) => *text = text.replace(secret, REDACTED),
        serde_json::Value::Array(all) => all.iter_mut().for_each(|v| redact_json(v, secret)),
        serde_json::Value::Object(fields) => {
            let field = fields.get("field");
            let is_name = field.is_some_and(|f| f == "branch" || f == "repository");
            for (key, value) in fields {
                match value {
                    _ if STRUCTURAL_KEYS.contains(&key.as_str()) => {}
                    serde_json::Value::String(name) if is_name || key == "branch" => {
                        if name_tells(name, secret) {
                            name.clear();
                        }
                    }
                    _ => redact_json(value, secret),
                }
            }
        }
        _ => {}
    }
}

/// Remplace `secret` partout où il est écrit ; rend le nombre d'endroits.
pub(crate) fn redact(c: &mut Connection, secret: &str) -> Result<i64> {
    let mut places = 0;
    for (table, key, column, kind) in TEXT_COLUMNS {
        let sql = format!("SELECT {key}, {column} FROM {table} WHERE {column} IS NOT NULL");
        for row in &c.query(&sql, &[])? {
            let old = row.text(1)?;
            let new = match kind {
                Json => {
                    let mut value: serde_json::Value = from_json(&old)?;
                    redact_json(&mut value, secret);
                    value.to_string()
                }
                Name if name_tells(&old, secret) => String::new(),
                Name => old.clone(),
                Plain => old.replace(secret, REDACTED),
            };
            // En JSON, l'ordre des clés et les échappements peuvent changer sans rien changer.
            let same = new == old
                || kind == Json
                    && from_json::<serde_json::Value>(&new)?
                        == from_json::<serde_json::Value>(&old)?;
            if same {
                continue;
            }
            let sql = format!("UPDATE {table} SET {column} = ? WHERE {key} = ? AND {column} = ?");
            let key = row.values()[0].clone();
            c.execute(&sql, &[new.into(), key, old.into()])?;
            places += 1;
        }
    }
    Ok(places)
}
