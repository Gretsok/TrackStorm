// Pas de console derrière la fenêtre sous Windows ; en développement, elle montre les paniques.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

/// `trackstorm [projet.trackstorm]`
fn main() -> eframe::Result {
    trackstorm_app::run(std::env::args_os().nth(1).map(PathBuf::from))
}
