//! Application de bureau TrackStorm.
//!
//! Les écrans lisent l'état et poussent des actions ; [`app::TrackStorm`] les traite après chaque
//! image. Les bases appartiennent au fil des projets ([`worker`]).

pub mod app;
mod ask;
mod board;
mod card;
mod dialogs;
mod effects;
mod feed;
pub mod files;
mod header;
mod home;
pub mod icons;
mod inbox;
mod menus;
mod motion;
mod notices;
mod pictures;
pub mod rows;
mod said;
pub mod settings;
mod sheet;
mod sidebar;
pub mod snapshot;
mod state;
pub mod theme;
pub mod when;
mod widgets;
pub mod worker;
mod zoom;

use app::{Services, TrackStorm};
use settings::Settings;
use std::path::PathBuf;

/// La première fois : toutes les colonnes du tableau y tiennent.
pub const WINDOW: [f32; 2] = [1480.0, 900.0];

/// Ouvre la fenêtre, éventuellement sur un projet, et rend la main à sa fermeture.
pub fn run(project: Option<PathBuf>) -> eframe::Result {
    let services = Services::default();
    let settings = services.settings_path.as_deref().map(Settings::load);
    let size = settings.and_then(|s| s.window).unwrap_or(WINDOW);
    window(size, move |ctx| {
        TrackStorm::new(ctx, services, project.as_deref())
    })
}

/// La fenêtre de TrackStorm, avec ce qu'on veut dedans : l'application, ou la démonstration.
#[doc(hidden)]
pub fn window<A: eframe::App + 'static>(
    size: [f32; 2],
    app: impl FnOnce(&egui::Context) -> A + 'static,
) -> eframe::Result {
    let viewport = egui::ViewportBuilder::default()
        .with_title("TrackStorm")
        .with_app_id("trackstorm")
        .with_icon(icons::window_icon())
        .with_inner_size(size)
        .with_min_inner_size([760.0, 520.0]);
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "trackstorm",
        options,
        Box::new(move |cc| Ok(Box::new(app(&cc.egui_ctx)))),
    )
}
