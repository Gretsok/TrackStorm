//! Persistance d'un projet : une base par projet, SQLite (par défaut) ou PostgreSQL.
//!
//! Une modification passe toujours par [`Store::execute`] : sous le verrou du projet, l'état est
//! relu s'il a changé, `trackstorm_core::execute` décide, puis l'état et ses événements sont écrits
//! ensemble. Les écrivains (application, ligne de commande, IA) passent donc un par un.

mod location;
mod repo;
mod schema;
mod sql;

pub use location::{Location, PASSWORD_VARIABLE, PostgresConfig};
pub use repo::{EventFilter, REDACTED, StoredImage};
pub use schema::member_grants;

/// Format des données que cette version lit et écrit. Un projet d'un format plus ancien s'ouvre
/// après [`Store::upgrade_format`] ; d'un format plus récent, il ne s'ouvre pas.
pub const FORMAT: i64 = schema::CURRENT_VERSION;

use sql::{Connection, Dialect, FileAccess, TransactionMode, corrupt};
use std::fmt;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use trackstorm_core::*;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("a file or project already exists at this location")]
    AlreadyExists,
    #[error("no TrackStorm project at this location")]
    NotAProject,
    #[error("this project was created by a newer version of TrackStorm (format {found})")]
    NewerSchema { found: i64 },
    /// Il faut le mettre à jour ([`Store::upgrade_format`]), ce que l'utilisateur doit accepter.
    #[error("this project was created by an older version of TrackStorm (format {found})")]
    OutdatedSchema { found: i64 },
    #[error("this project is open for reading only")]
    ReadOnly,
    #[error("invalid database location: {0}")]
    InvalidLocation(String),
    #[error("invalid data in database: {0}")]
    Corrupt(String),
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error("{}", readable_postgres_message(.0))]
    Postgres(#[from] postgres::Error),
    #[error(transparent)]
    Tls(#[from] native_tls::Error),
}

/// `postgres::Error` n'affiche que son enveloppe (« db error ») : le motif utile, celui que
/// l'utilisateur peut corriger, est dans sa cause.
fn readable_postgres_message(error: &postgres::Error) -> String {
    if let Some(db) = error.as_db_error() {
        return match db.hint() {
            Some(hint) => format!("{} ({hint})", db.message()),
            None => db.message().to_owned(),
        };
    }
    let mut message = error.to_string();
    let mut cause = std::error::Error::source(error);
    while let Some(c) = cause {
        message.push_str(": ");
        message.push_str(&c.to_string());
        cause = c.source();
    }
    message
}

/// Une commande n'a rien écrit : refusée par les règles, ou base en défaut.
#[derive(Debug)]
pub enum ExecuteError {
    Refused(Refusal),
    Store(StoreError),
}

impl From<StoreError> for ExecuteError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// Ce qu'une commande a écrit.
#[derive(Clone, Debug)]
pub struct Executed {
    /// Vide : il n'y avait rien à changer.
    pub events: Vec<Event>,
    /// La demande avait déjà été exécutée : voici son résultat d'alors.
    pub replayed: bool,
}

impl Executed {
    pub fn created_tasks(&self) -> Vec<TaskId> {
        let created = |e: &&Event| matches!(e.body, EventBody::TaskCreated { .. });
        let events = self.events.iter().filter(created);
        events.filter_map(|e| e.task).collect()
    }

    pub fn created_session(&self) -> Option<SessionId> {
        self.events.iter().find_map(|e| match e.body {
            EventBody::SessionRegistered { session } => Some(session),
            _ => None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Redaction {
    /// Endroits où le texte était écrit.
    pub places: i64,
    /// Le texte a aussi disparu des octets libérés du fichier. Faux si un autre programme lisait
    /// le projet à cet instant, ou sur un serveur, qui nettoie à son rythme.
    pub erased_from_storage: bool,
}

/// En dessous, on retirerait des morceaux de mots partout.
pub const MIN_REDACTED_LENGTH: usize = 4;

/// Connexion à la base d'un projet. `Send` : l'application l'utilise depuis un fil dédié.
pub struct Store {
    conn: Connection,
    /// L'état au dernier événement connu.
    project: Project,
    read_only: bool,
    /// Décalage de l'horloge, pour les tests.
    clock_shift: Millis,
}

impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store")
            .field("project", &self.project.name)
            .finish()
    }
}

fn local_time() -> Millis {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// Relit l'état si un autre a écrit depuis, et la présence des sessions dans tous les cas.
fn catch_up(c: &mut Connection, project: &mut Project, last_seq: Seq) -> Result<(), StoreError> {
    if project.last_seq == last_seq {
        repo::refresh_presence(c, project)
    } else {
        *project = repo::read_project(c)?;
        Ok(())
    }
}

impl Store {
    /// Crée un projet. `author` : la personne qui le crée. Un fichier déjà là, projet ou non,
    /// n'est jamais touché.
    pub fn create(
        location: &Location,
        name: &str,
        prefix: &str,
        goal: &str,
        author: &str,
    ) -> Result<Self, ExecuteError> {
        let created = create_project(name, prefix, goal, author, local_time());
        let (project, event) = created.map_err(ExecuteError::Refused)?;
        let conn = match location {
            Location::Sqlite(path) => Self::create_sqlite(path, &project, &event)?,
            Location::Postgres(config) => {
                let mut conn = Connection::connect_postgres(config, false)?;
                Self::initialize(&mut conn, &project, &event)?;
                conn
            }
        };
        Ok(Self::new(conn, project, false))
    }

    fn new(conn: Connection, project: Project, read_only: bool) -> Self {
        Self {
            conn,
            project,
            read_only,
            clock_shift: 0,
        }
    }

    fn create_sqlite(
        path: &Path,
        project: &Project,
        event: &Event,
    ) -> Result<Connection, StoreError> {
        // Un seul processus peut se dire créateur du fichier, donc avoir le droit de le retirer.
        let mut options = std::fs::OpenOptions::new();
        let created = options.write(true).create_new(true).open(path);
        created.map_err(|error| match error.kind() {
            std::io::ErrorKind::AlreadyExists => StoreError::AlreadyExists,
            _ => StoreError::InvalidLocation(error.to_string()),
        })?;
        let attempt = (|| {
            let mut conn = Connection::open_sqlite(path, FileAccess::Create)?;
            conn.execute_script("PRAGMA foreign_keys = ON")?;
            Self::initialize(&mut conn, project, event)?;
            conn.configure_sqlite()?;
            Ok(conn)
        })();
        if attempt.is_err() {
            let _ = std::fs::remove_file(path);
        }
        attempt
    }

    fn initialize(
        conn: &mut Connection,
        project: &Project,
        event: &Event,
    ) -> Result<(), StoreError> {
        conn.transaction(TransactionMode::Write, |c| {
            schema::create(c, FORMAT)?;
            repo::insert_project(c, project)?;
            repo::insert_event(c, event, None)
        })
    }

    /// Ouvre un projet existant. Ne crée jamais de fichier et ne migre jamais.
    pub fn open(location: &Location) -> Result<Self, StoreError> {
        Self::open_as(location, false)
    }

    /// Ouvre un projet pour le lire seulement : la base elle-même refuse d'écrire.
    pub fn open_read_only(location: &Location) -> Result<Self, StoreError> {
        Self::open_as(location, true)
    }

    fn open_as(location: &Location, read_only: bool) -> Result<Self, StoreError> {
        let (mut conn, version) = Self::connect(location, read_only)?;
        if version < FORMAT {
            return Err(StoreError::OutdatedSchema { found: version });
        }
        // Après le contrôle : un fichier étranger ne doit pas être modifié.
        if conn.dialect() == Dialect::Sqlite && !read_only {
            conn.configure_sqlite()?;
        }
        let project = conn.transaction(TransactionMode::Read, repo::read_project)?;
        Ok(Self::new(conn, project, read_only))
    }

    /// Le format d'un projet, même plus récent que [`FORMAT`], sans l'ouvrir ni rien y changer.
    pub fn read_format(location: &Location) -> Result<i64, StoreError> {
        match Self::connect(location, true) {
            Ok((_, version)) => Ok(version),
            Err(StoreError::NewerSchema { found }) => Ok(found),
            Err(error) => Err(error),
        }
    }

    /// Connexion à un projet existant et contrôlé, et version de son schéma.
    fn connect(location: &Location, read_only: bool) -> Result<(Connection, i64), StoreError> {
        let mut conn = Connection::open_existing(location, read_only)?;
        let version = match conn.dialect() {
            Dialect::Sqlite => conn.transaction(TransactionMode::Read, schema::verify_sqlite)?,
            Dialect::Postgres if !schema::project_exists(&mut conn)? => {
                return Err(StoreError::NotAProject);
            }
            Dialect::Postgres => schema::check_version(&mut conn)?,
        };
        Ok((conn, version))
    }

    /// Met le projet au format de cette version ; ne fait rien s'il y est déjà. À ne faire qu'avec
    /// l'accord de l'utilisateur, après lui avoir proposé [`Store::backup`].
    pub fn upgrade_format(location: &Location) -> Result<(), StoreError> {
        let (mut conn, version) = Self::connect(location, false)?;
        if version >= FORMAT {
            return Ok(());
        }
        conn.transaction(TransactionMode::Write, |c| {
            repo::lock(c)?;
            schema::migrate_to(c, FORMAT)
        })
    }

    /// Copie le projet dans un nouveau fichier SQLite. `dest` ne doit pas exister.
    pub fn backup(location: &Location, dest: &Path) -> Result<(), StoreError> {
        if dest.exists() {
            return Err(StoreError::AlreadyExists);
        }
        let (mut source, version) = Self::connect(location, true)?;
        match source.dialect() {
            Dialect::Sqlite => {
                let target = dest.to_str().ok_or_else(|| {
                    StoreError::InvalidLocation("backup path is not valid UTF-8".into())
                })?;
                source.execute("VACUUM INTO ?", &[target.into()])?;
                Ok(())
            }
            Dialect::Postgres => copy_to_sqlite(&mut source, version, dest),
        }
    }

    /// Copie une sauvegarde là où l'on veut travailler : un nouveau fichier, ou une base d'équipe qui
    /// n'a pas encore de projet. C'est aussi ainsi qu'un projet à soi devient celui d'une équipe :
    /// identifiants, journal et captures le suivent.
    pub fn restore(backup: &Path, location: &Location) -> Result<(), StoreError> {
        let source = Location::Sqlite(backup.into());
        match location {
            Location::Sqlite(dest) => Self::backup(&source, dest),
            Location::Postgres(team) => {
                let (mut source, version) = Self::connect(&source, true)?;
                let mut target = Connection::connect_postgres(team, false)?;
                copy_project(&mut source, &mut target, version)
            }
        }
    }

    /// Donne au projet une identité nouvelle : une copie avec laquelle on travaille à part ne doit
    /// plus être prise pour l'original.
    pub fn make_independent(&mut self) -> Result<ProjectId, StoreError> {
        let id = ProjectId::new();
        self.write(|c, project, _| {
            let mut changed = project.clone();
            changed.id = id;
            repo::update_project(c, &changed)?;
            *project = changed;
            Ok(id)
        })
    }

    /// L'état au dernier événement connu : voir [`Store::refresh`].
    pub fn project(&self) -> &Project {
        &self.project
    }

    /// Une base d'équipe (PostgreSQL), plutôt qu'un fichier à soi.
    pub fn is_shared(&self) -> bool {
        self.conn.dialect() != Dialect::Sqlite
    }

    /// Décale l'horloge de cette connexion.
    #[doc(hidden)]
    pub fn shift_clock(&mut self, by: Millis) {
        self.clock_shift += by;
    }

    /// Lit, et recommence une fois si la connexion PostgreSQL est coupée en route.
    fn read<T>(
        &mut self,
        mut f: impl FnMut(&mut Connection, &mut Project) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let project = &mut self.project;
        let mut attempt =
            |conn: &mut Connection| conn.transaction(TransactionMode::Read, |c| f(c, project));
        match attempt(&mut self.conn) {
            Err(_) if self.conn.is_lost() => attempt(&mut self.conn),
            other => other,
        }
    }

    /// Relit ce que d'autres ont écrit ; rend l'heure de la base, à laquelle se compare la présence
    /// des sessions. Rapide quand rien n'a changé.
    pub fn refresh(&mut self) -> Result<Millis, StoreError> {
        let shift = self.clock_shift;
        self.read(|c, project| {
            schema::check_version(c)?;
            let (last_seq, time) = repo::head(c)?;
            catch_up(c, project, last_seq)?;
            Ok(time.unwrap_or_else(local_time) + shift)
        })
    }

    /// Le journal, jusqu'à l'état connu et pas plus loin : ce qui s'écrit entre une relecture et cet
    /// appel arrivera avec la relecture suivante, une seule fois.
    pub fn events(&mut self, filter: &EventFilter) -> Result<Vec<Event>, StoreError> {
        self.read(|c, project| repo::read_events(c, filter, project.last_seq))
    }

    /// Une capture, par son numéro ; `None` si elle n'existe pas ou a été retirée.
    pub fn image(&mut self, number: i64) -> Result<Option<StoredImage>, StoreError> {
        self.read(|c, _| repo::read_image(c, number))
    }

    /// Transaction d'écriture : verrou pris, état à jour, puis `f` avec l'heure. Un échec laisse la
    /// base et l'état en mémoire comme ils étaient.
    fn write<T, E: From<StoreError>>(
        &mut self,
        f: impl FnOnce(&mut Connection, &mut Project, Millis) -> Result<T, E>,
    ) -> Result<T, E> {
        if self.read_only {
            return Err(StoreError::ReadOnly.into());
        }
        let (shift, mut project) = (self.clock_shift, self.project.clone());
        // `transaction` parle en `StoreError` : le refus des règles passe à côté.
        let mut refused = None;
        let result = self.conn.transaction(TransactionMode::Write, |c| {
            schema::check_version(c)?;
            let (last_seq, time) = repo::lock(c)?;
            catch_up(c, &mut project, last_seq)?;
            let now = time.unwrap_or_else(local_time) + shift;
            match f(c, &mut project, now) {
                Ok(value) => Ok(value),
                Err(error) => {
                    refused = Some(error);
                    // Annule la transaction ; ce texte n'est jamais montré.
                    Err(corrupt("refused"))
                }
            }
        });
        match (result, refused) {
            (Ok(value), _) => {
                self.project = project;
                Ok(value)
            }
            (Err(_), Some(error)) => Err(error),
            (Err(error), None) => Err(error.into()),
        }
    }

    /// Exécute une commande, tout ou rien. Rejouer la même `request` rend le premier résultat sans
    /// rien refaire : c'est ce qui permet de réessayer après une coupure, sans savoir si l'écriture
    /// avait abouti.
    pub fn execute(
        &mut self,
        actor: &Actor,
        command: &Command,
        request: Option<RequestId>,
    ) -> Result<Executed, ExecuteError> {
        let request = request.unwrap_or_else(RequestId::new);
        match self.execute_once(actor, command, request) {
            Err(ExecuteError::Store(_)) if self.conn.is_lost() => {
                self.execute_once(actor, command, request)
            }
            other => other,
        }
    }

    fn execute_once(
        &mut self,
        actor: &Actor,
        command: &Command,
        request: RequestId,
    ) -> Result<Executed, ExecuteError> {
        self.write(|c, project, now| {
            let events = repo::events_of_request(c, request)?;
            if !events.is_empty() {
                let replayed = true;
                return Ok(Executed { events, replayed });
            }
            let out = execute(project, actor, command, now).map_err(ExecuteError::Refused)?;
            if !out.events.is_empty() {
                // Un état qui brise une règle ne se rouvrirait plus : mieux vaut perdre ce geste que
                // le projet.
                out.project.check().map_err(corrupt)?;
                if let Some(session) = out.created_session.and_then(|id| out.project.session(id)) {
                    repo::insert_session(c, session)?;
                }
                for id in &out.changed_tasks {
                    if let Some(task) = out.project.task(*id) {
                        repo::write_task(c, task, project.task(*id))?;
                    }
                }
                for event in &out.events {
                    repo::insert_event(c, event, Some(request))?;
                }
                for image in &out.new_images {
                    repo::insert_image(c, image)?;
                }
                repo::update_project(c, &out.project)?;
            }
            *project = out.project;
            Ok(Executed {
                events: out.events,
                replayed: false,
            })
        })
    }

    /// Ces sessions sont là ; `active` : leur IA vient d'appeler. Hors du journal : la présence
    /// n'est pas un fait à garder.
    pub fn touch_sessions(
        &mut self,
        sessions: &[SessionId],
        active: bool,
    ) -> Result<(), StoreError> {
        self.write(|c, project, now| {
            for id in sessions {
                repo::touch_session(c, *id, now, active)?;
            }
            repo::refresh_presence(c, project)
        })
    }

    /// Ces sessions s'en vont : leurs tâches sont à reprendre tout de suite.
    pub fn end_sessions(&mut self, sessions: &[SessionId]) -> Result<(), StoreError> {
        self.write(|c, project, now| {
            for id in sessions {
                repo::end_session(c, *id, now)?;
            }
            repo::refresh_presence(c, project)
        })
    }

    /// Retire un texte (un secret, le plus souvent) partout où il est écrit : tâches, questions,
    /// journal. La trace du retrait reste, sans dire quoi. Les sauvegardes déjà faites le gardent.
    pub fn redact(
        &mut self,
        actor: &Actor,
        secret: &str,
        reason: &str,
    ) -> Result<Redaction, ExecuteError> {
        may_remove(actor, reason).map_err(ExecuteError::Refused)?;
        let secret = secret.trim();
        if secret.chars().count() < MIN_REDACTED_LENGTH {
            let refusal = Refusal::Empty(TextField::Note);
            return Err(ExecuteError::Refused(refusal));
        }
        let places = self.write(|c, project, now| -> Result<i64, StoreError> {
            let places = repo::redact(c, secret)?;
            if places == 0 {
                return Ok(0);
            }
            *project = repo::read_project(c)?;
            let reason = reason.replace(secret, REDACTED).trim().to_owned();
            let body = EventBody::Redacted { places, reason };
            record_removal(c, project, actor, now, None, body)?;
            Ok(places)
        })?;
        Ok(Redaction {
            places,
            erased_from_storage: places > 0 && self.erase_freed_bytes(),
        })
    }

    /// Retire une capture : ses octets disparaissent, sa légende et la trace du retrait restent.
    pub fn remove_image(
        &mut self,
        actor: &Actor,
        number: i64,
        reason: &str,
    ) -> Result<Redaction, ExecuteError> {
        may_remove(actor, reason).map_err(ExecuteError::Refused)?;
        self.write(|c, project, now| {
            let Some(task) = repo::remove_image(c, number)? else {
                return Err(ExecuteError::Refused(Refusal::UnknownImage(number)));
            };
            let reason = reason.trim().to_owned();
            let body = EventBody::ImageRemoved { number, reason };
            Ok(record_removal(c, project, actor, now, Some(task), body)?)
        })?;
        Ok(Redaction {
            places: 1,
            erased_from_storage: self.erase_freed_bytes(),
        })
    }

    /// Réécrit le fichier et vide le journal d'écriture de SQLite, où l'ancien texte est encore.
    pub fn erase_freed_bytes(&mut self) -> bool {
        if self.conn.dialect() != Dialect::Sqlite {
            return false;
        }
        let vacuumed = self.conn.execute_script("VACUUM").is_ok();
        let checkpoint = self.conn.query("PRAGMA wal_checkpoint(TRUNCATE)", &[]);
        // Première colonne : 1 si un lecteur a empêché d'aller au bout.
        let done =
            checkpoint.is_ok_and(|rows| rows.first().is_some_and(|r| r.int(0).ok() == Some(0)));
        vacuumed && done
    }
}

/// Un retrait est un geste humain, et ne passe pas par `core`, qui ne connaît pas ce qui est écrit.
fn may_remove(actor: &Actor, reason: &str) -> Result<(), Refusal> {
    if !matches!(actor, Actor::Human(_)) {
        return Err(Refusal::HumanOnly(HumanGesture::Redact));
    }
    let field = TextField::Reason;
    let (max, actual) = (field.max_length(), reason.chars().count());
    if actual > max {
        return Err(Refusal::TooLong { field, max, actual });
    }
    Ok(())
}

fn record_removal(
    c: &mut Connection,
    project: &mut Project,
    actor: &Actor,
    now: Millis,
    task: Option<TaskId>,
    body: EventBody,
) -> Result<(), StoreError> {
    project.last_seq += 1;
    let event = Event {
        seq: project.last_seq,
        at: now,
        by: actor.into(),
        task,
        body,
    };
    repo::insert_event(c, &event, None)?;
    repo::update_project(c, project)
}

/// Sert pour PostgreSQL ; marche depuis n'importe quel moteur.
fn copy_to_sqlite(source: &mut Connection, version: i64, dest: &Path) -> Result<(), StoreError> {
    let mut options = std::fs::OpenOptions::new();
    options
        .write(true)
        .create_new(true)
        .open(dest)
        .map_err(|_| StoreError::AlreadyExists)?;
    let attempt = (|| -> Result<(), StoreError> {
        let mut target = Connection::open_sqlite(dest, FileAccess::Create)?;
        copy_project(source, &mut target, version)?;
        target.configure_sqlite()
    })();
    if attempt.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    attempt
}

/// Recrée dans `target`, qui n'a pas encore de projet, le format `version`, puis y copie chaque
/// table, d'un seul instantané : tout ou rien.
fn copy_project(
    source: &mut Connection,
    target: &mut Connection,
    version: i64,
) -> Result<(), StoreError> {
    source.transaction(TransactionMode::Read, |from| {
        target.transaction(TransactionMode::Write, |to| {
            schema::create(to, version)?;
            for (table, columns) in schema::data_tables(to)? {
                copy_table(from, to, table, &columns)?;
            }
            Ok(())
        })
    })
}

/// Lignes envoyées ensemble : une base lointaine demande un aller-retour par envoi.
const ROWS_AT_ONCE: usize = 100;

fn copy_table(
    from: &mut Connection,
    to: &mut Connection,
    table: &str,
    columns: &[schema::Column],
) -> Result<(), StoreError> {
    // Noms tirés de notre propre schéma, jamais de la source.
    let names: Vec<_> = columns.iter().map(|c| c.name.as_str()).collect();
    let list = names.join(", ");
    let marks = format!("({})", vec!["?"; columns.len()].join(", "));
    let mut insert = |rows: &[sql::Row]| -> Result<(), StoreError> {
        let mut values = Vec::with_capacity(rows.len() * columns.len());
        for row in rows {
            values.extend(row.values().iter().zip(columns).map(|(v, c)| match v {
                sql::Value::Null if c.is_integer => sql::Value::NullInt,
                other => other.clone(),
            }));
        }
        let marks = vec![marks.as_str(); rows.len()].join(", ");
        to.execute(
            &format!("INSERT INTO {table} ({list}) VALUES {marks}"),
            &values,
        )?;
        Ok(())
    };
    if table != "images" {
        let rows = from.query(&format!("SELECT {list} FROM {table}"), &[])?;
        return rows.chunks(ROWS_AT_ONCE).try_for_each(insert);
    }
    // Une par une : toutes les captures d'un projet ne tiennent pas forcément en mémoire.
    for number in from.query("SELECT number FROM images ORDER BY number", &[])? {
        let one = format!("SELECT {list} FROM images WHERE number = ?");
        insert(&from.query(&one, number.values())?)?;
    }
    Ok(())
}
