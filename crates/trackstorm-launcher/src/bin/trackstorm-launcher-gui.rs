//! Le lanceur sans console, copié sous le nom `trackstorm` : il démarre l'application. Le même
//! programme que `trackstorm-launcher` ; seul le sous-système Windows change, pour qu'aucune
//! console ne s'ouvre derrière la fenêtre.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> std::process::ExitCode {
    trackstorm_launcher::main()
}
