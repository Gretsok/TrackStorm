//! Fabrique un gros projet en passant par les vraies règles, puis mesure ce qu'il coûte.
//!
//! `cargo run --release -p trackstorm-store --example big_project -- gros.trackstorm [tâches] [événements]`
//!
//! Le fichier est gardé : on peut l'ouvrir ensuite dans l'application ou le donner au serveur MCP.

use std::time::Instant;
use trackstorm_core::{Actor, Command, NewSession, NewTask, TaskId};
use trackstorm_store::{EventFilter, ExecuteError, Executed, Location, Store};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("donner le fichier à créer")?;
    let tasks: usize = args.next().map_or(Ok(5_000), |n| n.parse())?;
    let events: i64 = args.next().map_or(Ok(100_000), |n| n.parse())?;
    let location = Location::Sqlite(path.into());

    let start = Instant::now();
    let mut store =
        Store::create(&location, "Gros projet", "GROS", "Mesurer", "Ana").map_err(told)?;
    fill(&mut store, tasks, events)?;
    println!(
        "{} tâches et {} événements écrits en {:.0} s",
        store.project().tasks.len(),
        store.project().last_seq,
        start.elapsed().as_secs_f64()
    );
    measure(&location)
}

fn fill(store: &mut Store, tasks: usize, events: i64) -> Result<()> {
    let ana = Actor::Human("Ana".into());
    let mut agents = Vec::new();
    for n in 1..=20 {
        let session = NewSession {
            label: format!("Agent {n}"),
            ..Default::default()
        };
        let done = run(store, &ana, &Command::RegisterSession(session))?;
        agents.extend(done.created_session().map(Actor::Agent));
    }
    let mut ids: Vec<TaskId> = Vec::new();
    while ids.len() < tasks {
        let lot = (ids.len()..tasks.min(ids.len() + 50)).map(|n| NewTask {
            title: format!("Tâche numéro {n}"),
            group: format!("Groupe {}", n / 100),
            description: "Une description de longueur ordinaire, sur une ou deux lignes.".into(),
            criteria: vec!["Le résultat se voit à l'écran".into()],
            ..Default::default()
        });
        let done = run(store, &ana, &Command::CreateTasks(lot.collect()))?;
        ids.extend(done.created_tasks());
    }
    let mut n = 0;
    while store.project().last_seq < events {
        let note = Command::Note {
            task: ids[n * 7 % ids.len()],
            text: format!("Étape {n} faite, et regardée à l'écran sur deux tailles de fenêtre."),
            next_step: "Essayer la suite.".into(),
            corrects: None,
            images: Vec::new(),
        };
        run(store, &agents[n % agents.len()], &note)?;
        n += 1;
    }
    Ok(())
}

/// Un refus des règles n'est pas une erreur du système : il n'a pas de texte à lui.
fn told(error: ExecuteError) -> String {
    format!("{error:?}")
}

fn run(store: &mut Store, by: &Actor, command: &Command) -> Result<Executed> {
    Ok(store.execute(by, command, None).map_err(told)?)
}

/// Médiane de vingt essais, en millisecondes.
fn time<T>(name: &str, mut f: impl FnMut() -> Result<T>) -> Result<()> {
    let mut times = Vec::new();
    for _ in 0..20 {
        let start = Instant::now();
        f()?;
        times.push(start.elapsed().as_secs_f64() * 1e3);
    }
    times.sort_by(f64::total_cmp);
    println!(
        "{name:<44} médiane {:>7.2} ms   pire {:>7.2} ms",
        times[10], times[19]
    );
    Ok(())
}

fn measure(location: &Location) -> Result<()> {
    let ana = Actor::Human("Ana".into());
    time("ouvrir le projet", || Ok(Store::open(location)?))?;
    let (mut mine, mut theirs) = (Store::open(location)?, Store::open(location)?);
    let task = mine
        .project()
        .tasks
        .keys()
        .next()
        .copied()
        .ok_or("projet vide")?;
    let note = |text: &str| Command::Note {
        task,
        text: text.into(),
        next_step: String::new(),
        corrects: None,
        images: Vec::new(),
    };
    time("relire quand rien n'a changé", || Ok(mine.refresh()?))?;
    time("écrire une note", || run(&mut mine, &ana, &note("Vu.")))?;
    theirs.refresh()?;
    time("un autre écrit, puis on relit", || {
        run(&mut mine, &ana, &note("Vu aussi."))?;
        Ok(theirs.refresh()?)
    })?;
    let filter = |task, limit| EventFilter {
        task,
        newest_first: true,
        limit,
        ..Default::default()
    };
    time("lire le journal d'une tâche", || {
        Ok(mine.events(&filter(Some(task), 50))?)
    })?;
    time("lire les 30 derniers événements", || {
        Ok(mine.events(&filter(None, 30))?)
    })?;
    time("lire tout le journal", || {
        Ok(mine.events(&filter(None, i64::MAX))?)
    })
}
