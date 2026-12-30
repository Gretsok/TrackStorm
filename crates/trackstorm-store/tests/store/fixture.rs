//! Un projet neuf par test, sur chaque moteur disponible. PostgreSQL demande une adresse
//! d'administration dans `TRACKSTORM_TEST_POSTGRES` : chaque test y crée sa propre base.

use std::sync::atomic::{AtomicU32, Ordering};
use trackstorm_core::*;
use trackstorm_store::{ExecuteError, Executed, Location, Store};

pub struct Place {
    pub location: Location,
    pub url: String,
    _dir: tempfile::TempDir,
}

pub fn sqlite() -> Place {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("projet.trackstorm");
    Place {
        url: path.to_str().unwrap().to_owned(),
        location: Location::Sqlite(path),
        _dir: dir,
    }
}

fn postgres(admin: &str) -> Place {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let name = format!("trackstorm_test_{}_{count}", std::process::id());
    let mut client = postgres::Client::connect(admin, postgres::NoTls).unwrap();
    client
        .batch_execute(&format!("DROP DATABASE IF EXISTS {name}"))
        .unwrap();
    client
        .batch_execute(&format!("CREATE DATABASE {name}"))
        .unwrap();
    let url = format!("{}/{name}", admin.rsplit_once('/').unwrap().0);
    Place {
        location: Location::from_argument(&url, None).unwrap(),
        url,
        _dir: tempfile::tempdir().unwrap(),
    }
}

pub fn places() -> Vec<Place> {
    let mut all = vec![sqlite()];
    if let Ok(admin) = std::env::var("TRACKSTORM_TEST_POSTGRES") {
        all.push(postgres(&admin));
    }
    all
}

pub fn lea() -> Actor {
    Actor::Human("Léa".into())
}

pub fn create(place: &Place) -> Store {
    Store::create(&place.location, "Relais SMTP", "smtp", "", "Léa").unwrap()
}

pub fn run(store: &mut Store, actor: &Actor, command: Command) -> Executed {
    store.execute(actor, &command, None).unwrap()
}

pub fn refused(store: &mut Store, actor: &Actor, command: Command) -> Refusal {
    match store.execute(actor, &command, None) {
        Err(ExecuteError::Refused(refusal)) => refusal,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

pub fn register(store: &mut Store, label: &str) -> Actor {
    let new = NewSession {
        label: label.into(),
        model: Some("modele-exemple".into()),
        ..Default::default()
    };
    let done = run(store, &lea(), Command::RegisterSession(new));
    Actor::Agent(done.created_session().unwrap())
}

pub fn new_task(title: &str) -> NewTask {
    NewTask {
        title: title.into(),
        criteria: vec!["Ça marche".into()],
        ..Default::default()
    }
}

pub fn create_task(store: &mut Store, actor: &Actor, new: NewTask) -> TaskId {
    run(store, actor, Command::CreateTasks(vec![new])).created_tasks()[0]
}

pub fn claim(task: TaskId) -> Command {
    Command::Claim {
        task,
        scope: "Tout".into(),
        reason: String::new(),
        branch: String::new(),
    }
}

pub fn note(task: TaskId, text: &str) -> Command {
    Command::Note {
        task,
        text: text.into(),
        next_step: "La suite".into(),
        corrects: None,
        images: Vec::new(),
    }
}

/// Un compte rendu avec une capture. Pour le magasin, ce ne sont que des octets.
pub fn report(task: TaskId, caption: &str, data: &[u8]) -> Command {
    Command::Note {
        task,
        text: "Voici l'écran".into(),
        next_step: String::new(),
        corrects: None,
        images: vec![NewImage {
            caption: caption.into(),
            format: ImageFormat::Jpeg,
            width: 1600,
            height: 900,
            data: data.into(),
        }],
    }
}
