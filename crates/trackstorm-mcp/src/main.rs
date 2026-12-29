//! Serveur MCP de TrackStorm : des IA suivent un ou plusieurs projets. stdout est réservé au
//! protocole ; tout message va sur stderr.

mod args;
mod hook;
mod projects;
mod schema;
mod server;
mod tools;
mod view;

use clap::Parser;
use projects::Projects;
use rmcp::ServiceExt;
use std::{
    error::Error,
    io::{Read, stdin},
    process::ExitCode,
    sync::{Arc, Mutex, PoisonError, mpsc},
    time::Duration,
};
use trackstorm_store::{Location, PASSWORD_VARIABLE};

/// Trois fois par période de présence : un signe perdu ne fait pas passer une session pour partie.
const SIGN_OF_LIFE: Duration = Duration::from_secs(60);

/// MCP server that lets AI agents follow TrackStorm projects, over stdio.
#[derive(Parser)]
#[command(name = "trackstorm-mcp", version)]
struct Args {
    /// Project files (.trackstorm) or postgres://user@host/database. The password can be given by
    /// the TRACKSTORM_PGPASSWORD environment variable instead of the URL.
    // Jamais de valeur dans l'aide ou les erreurs : l'adresse peut contenir un mot de passe.
    #[arg(required = true)]
    projects: Vec<String>,
    /// Name of the person whose computer this is. Default: TRACKSTORM_USER, then the system user
    /// name.
    #[arg(long)]
    user: Option<String>,
    /// Instead of serving, answer this hook of Claude Code (its JSON on the standard input).
    #[arg(long, value_enum)]
    hook: Option<hook::Hook>,
}

fn user_name() -> String {
    let names = ["TRACKSTORM_USER", "USERNAME", "USER"];
    let mut values = names.iter().filter_map(|name| std::env::var(name).ok());
    values.find(|value| !value.is_empty()).unwrap_or_default()
}

fn answer_hook(hook: hook::Hook, locations: &[Location]) -> Result<(), Box<dyn Error>> {
    let mut input = String::new();
    stdin().read_to_string(&mut input)?;
    if let Some(answer) = hook::run(hook, &input, locations)? {
        println!("{answer}");
    }
    Ok(())
}

fn serve(locations: Vec<Location>, user: String) -> Result<(), Box<dyn Error>> {
    let projects = Projects::open(locations, user);
    // Un projet injoignable n'empêche pas de démarrer : l'IA l'apprend, et on réessaie.
    for problem in projects.problems() {
        eprintln!("trackstorm-mcp: {problem}");
    }
    // Gardés ici jusqu'à la fin : le client PostgreSQL ne doit pas être libéré dans le contexte
    // asynchrone, il y paniquerait.
    let projects = Arc::new(Mutex::new(projects));
    let server = server::Server::new(Arc::clone(&projects))?;

    let (stop, stopped) = mpsc::channel::<()>();
    let watched = Arc::clone(&projects);
    let presence = std::thread::spawn(move || {
        while stopped.recv_timeout(SIGN_OF_LIFE) == Err(mpsc::RecvTimeoutError::Timeout) {
            let mut projects = watched.lock().unwrap_or_else(PoisonError::into_inner);
            projects.keep_alive();
        }
    });

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let served = runtime.block_on(async {
        let running = server.serve(rmcp::transport::stdio()).await?;
        running.waiting().await?;
        Ok::<_, Box<dyn Error>>(())
    });
    // Le départ d'abord : certains clients n'attendent que 300 ms avant de tuer le processus.
    projects
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .leave();
    drop(stop);
    let _ = presence.join();
    // Une lecture de stdin peut rester bloquée : ne pas l'attendre.
    runtime.shutdown_background();
    served
}

fn run(args: Args) -> Result<(), Box<dyn Error>> {
    let password = std::env::var(PASSWORD_VARIABLE).ok();
    let locations = args.projects.iter();
    let locations = locations.map(|p| Location::from_argument(p, password.as_deref()));
    let locations: Vec<_> = locations.collect::<Result<_, _>>()?;
    match args.hook {
        Some(hook) => answer_hook(hook, &locations),
        None => serve(locations, args.user.unwrap_or_else(user_name)),
    }
}

fn main() -> ExitCode {
    let args = match Args::try_parse() {
        Ok(args) => args,
        Err(error) => {
            let _ = error.print();
            // Jamais 2, le code de clap : pour un hook, il empêcherait Claude de s'arrêter.
            return ExitCode::from(u8::from(error.use_stderr()));
        }
    };
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("trackstorm-mcp: {e}");
            ExitCode::FAILURE
        }
    }
}
