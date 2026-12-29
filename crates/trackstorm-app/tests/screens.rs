//! Captures de référence des écrans. À régénérer avec `UPDATE_SNAPSHOTS=1`, puis à regarder.

mod common;

use common::{App, FakeLauncher, Options};
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use std::sync::Arc;
use trackstorm_app::settings::ThemeChoice;
use trackstorm_i18n::Lang;

fn dark() -> Options {
    Options {
        theme: ThemeChoice::Dark,
        ..Options::default()
    }
}

fn small() -> Options {
    Options {
        size: [860.0, 620.0],
        ..Options::default()
    }
}

fn speaking(lang: Lang) -> Options {
    Options {
        lang,
        ..Options::default()
    }
}

/// La tâche `title`, ouverte depuis la feuille.
fn card(options: Options, title: &str) -> App {
    let mut app = App::new(options);
    app.click(title);
    app
}

#[test]
fn sheet_light() {
    App::new(Options::default()).snapshot("sheet_light");
}

#[test]
fn sheet_dark() {
    App::new(dark()).snapshot("sheet_dark");
}

#[test]
fn sheet_small() {
    App::new(small()).snapshot("sheet_small");
}

#[test]
fn card_with_a_question() {
    card(Options::default(), "Panier et paiement").snapshot("card_question");
}

#[test]
fn card_to_review() {
    card(dark(), "Refaire la page d’accueil").snapshot("card_review_dark");
}

#[test]
fn card_over_a_small_sheet() {
    card(small(), "Refaire la page d’accueil").snapshot("card_small");
}

#[test]
fn board() {
    let mut app = App::new(Options::default());
    app.click("Vues du projet : Kanban");
    app.snapshot("board");
}

#[test]
fn feed() {
    let mut app = App::new(Options::default());
    app.click("Vues du projet : Activité");
    // Ce qui est arrivé depuis la dernière visite se détache du reste.
    let seen = app.last_event().seq - 3;
    app.harness.state_mut().mark_visited(seen);
    app.settle();
    app.snapshot("feed");
}

#[test]
fn inbox() {
    let mut app = App::new(Options::default());
    app.click("Ce qui t’attend : 3");
    app.snapshot("inbox");
}

/// Une réponse plus longue que le champ : elle va à la ligne sans toucher le cadre.
#[test]
fn inbox_answer() {
    let mut app = App::new(Options::default());
    app.click("Ce qui t’attend : 3");
    app.click("Autre réponse");
    let answer = "Je préfère celui de ma banque, mais demande-lui d’abord ses délais : on ouvre \
                  dans dix jours et je ne veux pas attendre.";
    app.write("Ta réponse", answer);
    app.snapshot("inbox_answer");
}

#[test]
fn filter_menu() {
    let mut app = App::new(Options::default());
    app.click("Filtrer");
    app.click("À valider");
    app.click("Question");
    app.snapshot("filter_menu");
}

#[test]
fn due_menu() {
    let mut app = App::new(Options {
        size: [1500.0, 820.0],
        ..Options::default()
    });
    app.click("Échéance de « Panier et paiement » : 30 déc.");
    app.snapshot("due_menu");
}

#[test]
fn settings() {
    let mut app = App::new(dark());
    app.click("Réglages");
    app.snapshot("settings_dark");
}

#[test]
fn zoom() {
    let mut app = card(Options::default(), "Refaire la page d’accueil");
    app.reach("Agrandir : La même page sur un téléphone");
    app.snapshot("timeline");
    app.click("Agrandir : La même page sur un téléphone");
    app.snapshot("zoom");
}

#[test]
fn home() {
    App::new(Options {
        demo: false,
        ..Options::default()
    })
    .snapshot("home");
}

#[test]
fn german() {
    card(speaking(Lang::De), "Basket and payment").snapshot("german");
}

#[test]
fn spanish() {
    let mut app = App::new(speaking(Lang::Es));
    app.click("Vistas del proyecto: Kanban");
    app.snapshot("spanish");
}

#[test]
fn italian() {
    let mut app = App::new(speaking(Lang::It));
    app.click("Impostazioni");
    app.snapshot("italian");
}

#[test]
fn english() {
    let mut app = App::new(speaking(Lang::En));
    app.click("Waiting for you: 3");
    app.snapshot("english");
}

/// Une carte tenue à la souris : les colonnes où elle peut aller s'éclairent.
#[test]
fn board_held() {
    let mut app = App::new(Options::default());
    app.click("Vues du projet : Kanban");
    let card = app
        .harness
        .get_by_role_and_label(Role::Button, "Refaire la page d’accueil");
    let from = card.rect().center();
    let lane = app.harness.get_by_label("Terminé : 1").rect().center();
    app.carry(from, lane + egui::vec2(-30.0, 300.0));
    app.snapshot("board_held");
}

fn after_a_crash(options: Options) -> Options {
    Options {
        crash: Some(trackstorm_app::journal::Crash {
            journal: "/journaux/trackstorm-1.txt".into(),
            version: "0.1.0".into(),
            place: "crates/trackstorm-app/src/sheet.rs:12:9".into(),
        }),
        ..options
    }
}

#[test]
fn crash() {
    App::new(after_a_crash(Options::default())).snapshot("crash_light");
}

#[test]
fn crash_dark() {
    App::new(after_a_crash(dark())).snapshot("crash_dark");
}

/// Les textes les plus longs, dans la plus petite fenêtre.
#[test]
fn crash_german() {
    let options = Options {
        size: [760.0, 520.0],
        ..speaking(Lang::De)
    };
    App::new(after_a_crash(options)).snapshot("crash_german");
}

/// Trois versions installées, dont celle-ci, et de quoi en installer d'autres.
fn with_launcher(options: Options) -> Options {
    let published = ["1.0.0-beta.1", "0.2.1", "0.2.0", "0.1.0", "0.0.9"];
    let launcher = FakeLauncher::new(&["0.0.8", "0.0.9", "0.1.0"], &published);
    Options {
        launcher: Some(Arc::new(launcher)),
        ..options
    }
}

#[test]
fn version_offer() {
    App::new(with_launcher(Options::default())).snapshot("version_offer");
}

/// Les textes les plus longs, dans la plus petite fenêtre.
#[test]
fn version_offer_german() {
    let options = Options {
        size: [760.0, 520.0],
        ..speaking(Lang::De)
    };
    App::new(with_launcher(options)).snapshot("version_offer_german");
}

fn versions_window(options: Options, menu: &str, title: &str) -> App {
    let mut app = App::new(with_launcher(options));
    app.click(menu);
    app.reach(title);
    app.click(title);
    app
}

#[test]
fn versions_dark() {
    versions_window(dark(), "Réglages", "Versions de TrackStorm").snapshot("versions_dark");
}

#[test]
fn versions_german() {
    let options = Options {
        size: [760.0, 520.0],
        ..speaking(Lang::De)
    };
    versions_window(options, "Einstellungen", "Versionen von TrackStorm")
        .snapshot("versions_german");
}
