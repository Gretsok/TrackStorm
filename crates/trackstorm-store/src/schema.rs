//! Schéma et migrations versionnées. Le même DDL sert aux deux moteurs ; les booléens sont des
//! `BIGINT` 0/1, et les petits objets toujours lus d'un bloc sont en JSON.

use crate::StoreError;
use crate::sql::{Connection, Dialect, Result, Value, corrupt};

/// Migrations dans l'ordre : l'indice + 1 est le numéro de version. Chaque script doit laisser
/// `schema_version.version` égal à son numéro (le premier crée la table et la ligne).
///
/// Ce numéro est le **format** des données ([`crate::FORMAT`]) : tout changement que des versions
/// plus anciennes comprendraient mal ajoute une migration, même s'il ne touche à aucune table (un
/// nouveau genre d'événement, une règle qui change le sens d'un champ).
pub(crate) const MIGRATIONS: &[&str] = &[V1, V2, V3];

pub(crate) const CURRENT_VERSION: i64 = MIGRATIONS.len() as i64;

// Un auteur s'écrit `human:<nom>`, `agent:<session>` ou `system`.
const V1: &str = "
CREATE TABLE schema_version (
    id BIGINT NOT NULL PRIMARY KEY CHECK (id = 1),
    version BIGINT NOT NULL
);
INSERT INTO schema_version (id, version) VALUES (1, 1);

CREATE TABLE project (
    id BIGINT NOT NULL PRIMARY KEY CHECK (id = 1),
    uuid TEXT NOT NULL,
    name TEXT NOT NULL,
    prefix TEXT NOT NULL,
    goal TEXT NOT NULL,
    policy TEXT NOT NULL CHECK (policy IN ('main_tasks', 'human', 'agent')),
    created_at BIGINT NOT NULL,
    next_task BIGINT NOT NULL,
    next_question BIGINT NOT NULL,
    next_session BIGINT NOT NULL,
    last_seq BIGINT NOT NULL
);

CREATE TABLE sessions (
    id TEXT NOT NULL PRIMARY KEY,
    number BIGINT NOT NULL UNIQUE,
    label TEXT NOT NULL,
    client TEXT,
    provider TEXT,
    model TEXT,
    effort TEXT,
    external_id TEXT,
    opened_by TEXT NOT NULL,
    created_at BIGINT NOT NULL,
    last_seen BIGINT NOT NULL,
    last_active BIGINT NOT NULL,
    ended_at BIGINT
);

CREATE TABLE tasks (
    id TEXT NOT NULL PRIMARY KEY,
    number BIGINT NOT NULL UNIQUE,
    parent_id TEXT REFERENCES tasks (id) DEFERRABLE INITIALLY DEFERRED,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    status TEXT NOT NULL
        CHECK (status IN ('todo', 'in_progress', 'in_review', 'done', 'cancelled')),
    priority TEXT NOT NULL CHECK (priority IN ('P0', 'P1', 'P2', 'P3')),
    due TEXT,
    closer TEXT CHECK (closer IN ('human', 'agent')),
    next_criterion BIGINT NOT NULL,
    created_by TEXT NOT NULL,
    created_at BIGINT NOT NULL,
    updated_at BIGINT NOT NULL,
    closed_at BIGINT,
    revision BIGINT NOT NULL,
    touched_by_others BIGINT NOT NULL CHECK (touched_by_others IN (0, 1)),
    last_decision TEXT,
    resume_point TEXT,
    summary TEXT
);
CREATE INDEX tasks_status ON tasks (status, priority);

CREATE TABLE criteria (
    id TEXT NOT NULL PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks (id) DEFERRABLE INITIALLY DEFERRED,
    position BIGINT NOT NULL,
    number BIGINT NOT NULL,
    text TEXT NOT NULL,
    evidence TEXT,
    UNIQUE (task_id, number)
);

CREATE TABLE task_links (
    task_id TEXT NOT NULL REFERENCES tasks (id) DEFERRABLE INITIALLY DEFERRED,
    target_id TEXT NOT NULL REFERENCES tasks (id) DEFERRABLE INITIALLY DEFERRED,
    relation TEXT NOT NULL CHECK (relation IN ('requires', 'related')),
    PRIMARY KEY (task_id, target_id, relation),
    CHECK (task_id <> target_id)
);

CREATE TABLE task_tags (
    task_id TEXT NOT NULL REFERENCES tasks (id) DEFERRABLE INITIALLY DEFERRED,
    tag TEXT NOT NULL,
    PRIMARY KEY (task_id, tag)
);

CREATE TABLE participations (
    id TEXT NOT NULL PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks (id) DEFERRABLE INITIALLY DEFERRED,
    position BIGINT NOT NULL,
    who TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('owner', 'contributor')),
    scope TEXT NOT NULL,
    started_at BIGINT NOT NULL,
    ended_at BIGINT,
    ending TEXT,
    CHECK ((ended_at IS NULL) = (ending IS NULL))
);
CREATE INDEX participations_task ON participations (task_id);
CREATE UNIQUE INDEX participations_one_owner ON participations (task_id)
    WHERE role = 'owner' AND ended_at IS NULL;

CREATE TABLE questions (
    id TEXT NOT NULL PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks (id) DEFERRABLE INITIALLY DEFERRED,
    number BIGINT NOT NULL UNIQUE,
    asked TEXT NOT NULL,
    options TEXT NOT NULL,
    blocking BIGINT NOT NULL CHECK (blocking IN (0, 1)),
    outcome TEXT CHECK (outcome IN ('answered', 'withdrawn')),
    resolution TEXT,
    CHECK ((outcome IS NULL) = (resolution IS NULL))
);
CREATE INDEX questions_task ON questions (task_id);

CREATE TABLE events (
    seq BIGINT NOT NULL PRIMARY KEY,
    at BIGINT NOT NULL,
    author TEXT NOT NULL,
    task_id TEXT REFERENCES tasks (id) DEFERRABLE INITIALLY DEFERRED,
    kind TEXT NOT NULL,
    content TEXT NOT NULL,
    request_id TEXT
);
CREATE INDEX events_task ON events (task_id, seq);
CREATE INDEX events_request ON events (request_id);
";

// Groupes, dernier compte rendu, messages et captures. `BYTEA` est le type de PostgreSQL ; SQLite
// l'accepte et y garde les octets tels quels.
const V2: &str = "
ALTER TABLE project ADD COLUMN next_image BIGINT NOT NULL DEFAULT 1;
ALTER TABLE tasks ADD COLUMN group_name TEXT NOT NULL DEFAULT '';
ALTER TABLE tasks ADD COLUMN last_report TEXT;

CREATE TABLE images (
    number BIGINT NOT NULL PRIMARY KEY,
    task_id TEXT NOT NULL REFERENCES tasks (id) DEFERRABLE INITIALLY DEFERRED,
    seq BIGINT NOT NULL REFERENCES events (seq) DEFERRABLE INITIALLY DEFERRED,
    format TEXT NOT NULL CHECK (format IN ('png', 'jpeg')),
    data BYTEA NOT NULL
);

UPDATE schema_version SET version = 2;
";

// Plan partagé, dépôt Git et branche de chaque tâche. Un dépôt `NULL` n'a jamais été dit ; vide, une
// personne a dit qu'il n'y en a pas.
const V3: &str = "
ALTER TABLE project ADD COLUMN plan TEXT;
ALTER TABLE project ADD COLUMN repository TEXT;
ALTER TABLE tasks ADD COLUMN branch TEXT NOT NULL DEFAULT '';

UPDATE schema_version SET version = 3;
";

/// La base contient-elle un projet TrackStorm (table `schema_version`) ?
pub(crate) fn project_exists(conn: &mut Connection) -> Result<bool> {
    let sql = match conn.dialect() {
        Dialect::Sqlite => {
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'schema_version'"
        }
        Dialect::Postgres => {
            "SELECT count(*) FROM information_schema.tables \
             WHERE table_schema = current_schema() AND table_name = 'schema_version'"
        }
    };
    Ok(conn.query_single_row(sql, &[], "count")?.int(0)? > 0)
}

/// Contrôle un fichier SQLite avant d'en lire le contenu, et rend la version de son schéma.
///
/// Le schéma doit être exactement celui d'une version connue : une vue à la place d'une table, une
/// colonne calculée ou un déclencheur pourrait mentir, boucler ou réécrire les données. Sans table
/// `schema_version` à nous, le fichier n'est pas un projet ([`StoreError::NotAProject`]) ; avec elle
/// mais un schéma inattendu, il est [`StoreError::Corrupt`].
pub(crate) fn verify_sqlite(conn: &mut Connection) -> Result<i64> {
    let found = schema_objects(conn).map_err(StoreError::or_not_a_project)?;
    let mut reference = Connection::sqlite_in_memory()?;
    let mut matching = None;
    for (script, version) in MIGRATIONS.iter().zip(1..) {
        reference.execute_script(script)?;
        let expected = schema_objects(&mut reference)?;
        let marker = expected.iter().find(|o| o[1] == "schema_version");
        if marker.is_none_or(|marker| !found.contains(marker)) {
            return Err(StoreError::NotAProject);
        }
        if found == expected {
            matching = Some(version);
        }
    }
    let version = check_version(conn)?;
    if matching != Some(version) {
        return Err(corrupt("unexpected database schema"));
    }
    Ok(version)
}

/// Contenu de `sqlite_master` : type, nom, table, définition (aux espaces près).
fn schema_objects(conn: &mut Connection) -> Result<Vec<[String; 4]>> {
    // Statistiques que SQLite ajoute lui-même (`ANALYZE`, `PRAGMA optimize`).
    let rows = conn.query(
        "SELECT type, name, tbl_name, coalesce(sql, '') FROM sqlite_master \
         WHERE NOT (type = 'table' AND name IN ('sqlite_stat1', 'sqlite_stat4'))",
        &[],
    )?;
    let mut all = rows
        .iter()
        .map(|r| {
            let sql = r.text(3)?;
            let sql = sql.split_whitespace().collect::<Vec<_>>().join(" ");
            Ok([r.text(0)?, r.text(1)?, r.text(2)?, sql])
        })
        .collect::<Result<Vec<_>>>()?;
    all.sort();
    Ok(all)
}

/// Clé du verrou consultatif PostgreSQL qui sérialise les créations concurrentes (« TRACKSTO »).
const CREATE_LOCK_KEY: i64 = 0x5452_4143_4B53_544F;

/// Crée les tables du format `version` là où il n'y a pas encore de projet. À appeler dans une
/// transaction d'écriture.
pub(crate) fn create(conn: &mut Connection, version: i64) -> Result<()> {
    if conn.dialect() == Dialect::Postgres {
        conn.execute(
            "SELECT pg_advisory_xact_lock(?)",
            &[Value::Int(CREATE_LOCK_KEY)],
        )?;
    }
    if project_exists(conn)? {
        return Err(StoreError::AlreadyExists);
    }
    migrate_to(conn, version)
}

pub(crate) struct Column {
    pub(crate) name: String,
    /// PostgreSQL type les paramètres, y compris les `NULL`.
    pub(crate) is_integer: bool,
}

/// Les tables de données de cette base et leurs colonnes : un format ancien en a moins.
pub(crate) fn data_tables(conn: &mut Connection) -> Result<Vec<(&'static str, Vec<Column>)>> {
    let mut all = Vec::new();
    for table in DATA_TABLES {
        let found = match conn.dialect() {
            Dialect::Sqlite => conn.query(
                "SELECT name, type FROM pragma_table_info(?) ORDER BY cid",
                &[table.into()],
            )?,
            Dialect::Postgres => conn.query(
                "SELECT column_name::text, data_type::text FROM information_schema.columns \
                 WHERE table_schema = current_schema() AND table_name::text = ? ORDER BY ordinal_position",
                &[table.into()],
            )?,
        };
        let columns = found.iter().map(|column| {
            let is_integer = column.text(1)?.eq_ignore_ascii_case("bigint");
            Ok(Column {
                name: column.text(0)?,
                is_integer,
            })
        });
        let columns = columns.collect::<Result<Vec<_>>>()?;
        if !columns.is_empty() {
            all.push((table, columns));
        }
    }
    Ok(all)
}

/// Ce que les membres d'une équipe lisent et écrivent.
const DATA_TABLES: [&str; 10] = [
    "project",
    "sessions",
    "tasks",
    "criteria",
    "task_links",
    "task_tags",
    "participations",
    "questions",
    "events",
    "images",
];

/// Les `GRANT` PostgreSQL qui font de `role` un membre de l'équipe : il lit et écrit le projet, mais
/// ne peut pas en changer le format. Les tables appartiennent à qui a créé le projet.
pub fn member_grants(role: &str) -> String {
    let role = format!("\"{}\"", role.replace('"', "\"\""));
    format!(
        "GRANT SELECT, INSERT, UPDATE, DELETE ON {} TO {role};\nGRANT SELECT ON schema_version TO \
         {role};\n",
        DATA_TABLES.join(", "),
    )
}

pub(crate) fn read_version(conn: &mut Connection) -> Result<i64> {
    conn.query_single_row(
        "SELECT version FROM schema_version WHERE id = 1",
        &[],
        "schema_version",
    )?
    .int(0)
}

/// Refuse une base écrite par une version plus récente.
pub(crate) fn check_version(conn: &mut Connection) -> Result<i64> {
    let found = read_version(conn)?;
    if found > CURRENT_VERSION {
        return Err(StoreError::NewerSchema { found });
    }
    Ok(found)
}

/// Amène le schéma au format `target`. À appeler dans une transaction d'écriture ; sur une base
/// vide (sans `schema_version`) applique toutes les migrations depuis la première.
pub(crate) fn migrate_to(conn: &mut Connection, target: i64) -> Result<()> {
    let from = if project_exists(conn)? {
        check_version(conn)?
    } else {
        0
    };
    for (script, version) in MIGRATIONS.iter().zip(1..=target).skip(from as usize) {
        conn.execute_script(script)?;
        if read_version(conn)? != version {
            return Err(corrupt(format!(
                "migration {version} left the wrong schema version"
            )));
        }
    }
    conn.forget_prepared_statements();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une table oubliée priverait l'équipe d'une partie du projet.
    #[test]
    fn grants_cover_every_table() {
        let mut created: Vec<&str> = MIGRATIONS
            .iter()
            .flat_map(|script| script.split("CREATE TABLE ").skip(1))
            .map(|table| table.split_whitespace().next().unwrap())
            .filter(|table| *table != "schema_version")
            .collect();
        let mut granted = DATA_TABLES;
        created.sort_unstable();
        granted.sort_unstable();
        assert_eq!(created, granted);
    }

    #[test]
    fn grants_quote_the_role() {
        let sql = member_grants("a\"b");
        assert_eq!(sql.matches("TO \"a\"\"b\";").count(), 2, "{sql}");
    }
}
