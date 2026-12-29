//! Application de bureau TrackStorm.
//!
//! Les écrans lisent l'état et poussent des actions ; [`app::TrackStorm`] les traite après chaque
//! image. Les bases appartiennent au fil des projets ([`worker`]).

pub mod app;
mod ask;
mod board;
mod card;
mod crash;
mod dialogs;
mod effects;
mod feed;
pub mod files;
mod git;
pub mod github;
mod header;
mod home;
pub mod icons;
mod inbox;
pub mod journal;
mod markdown;
mod menus;
mod motion;
mod notices;
mod pictures;
mod plan;
pub mod rows;
mod said;
pub mod settings;
mod sheet;
mod sidebar;
pub mod snapshot;
mod state;
pub mod theme;
pub mod versions;
mod versions_view;
pub mod when;
mod widgets;
pub mod worker;
mod zoom;

use app::{Services, TrackStorm};
use journal::{Crash, Journal};
use settings::Settings;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// La première fois : toutes les colonnes du tableau y tiennent.
pub const WINDOW: [f32; 2] = [1480.0, 900.0];

/// Ouvre la fenêtre, éventuellement sur un projet, et rend la main à sa fermeture.
pub fn run(project: Option<PathBuf>) -> eframe::Result {
    let mut services = Services::default();
    let started = start_journal((services.clock)());
    let (journal, crash) = started.map_or((None, None), |(journal, crash)| (Some(journal), crash));
    let folder = journal.as_ref().and_then(|j| j.path().parent());
    services.journals = folder.map(Path::to_owned);
    services.crash = crash;
    services.server = versions::launcher_server();
    let versions = versions::LauncherVersions::from_env();
    services.versions = versions.map(|v| Arc::new(v) as Arc<dyn versions::VersionSource>);
    let settings = services.settings_path.as_deref().map(Settings::load);
    let settings = settings.unwrap_or_default();
    let lang = settings.lang();
    let result = window(settings.window.unwrap_or(WINDOW), move |ctx| {
        TrackStorm::new(ctx, services, project.as_deref())
    });
    if let Err(error) = &result {
        log::error!("la fenêtre ne s'ouvre pas : {error}");
        // Sans console ni fenêtre, l'application disparaîtrait sans un mot.
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("TrackStorm")
            .set_description(lang.tr_with("crash.no_window", &[("reason", &error.to_string())]))
            .show();
    }
    if let Some(journal) = journal {
        journal.close();
    }
    result
}

/// Sans journal, on travaille quand même.
fn start_journal(now: trackstorm_core::Millis) -> Option<(Journal, Option<Crash>)> {
    let folder = journal::user_folder()?;
    let (journal, crash) = Journal::start(&folder, now)
        .inspect_err(|e| eprintln!("trackstorm: {e}"))
        .ok()?;
    journal.install();
    Some((journal, crash))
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
        Box::new(move |cc| {
            Journal::note_graphics(cc);
            Ok(Box::new(app(&cc.egui_ctx)))
        }),
    )
}
