//! Les images du README, en anglais et en français. À refaire quand l'interface change :
//! `UPDATE_SNAPSHOTS=1 cargo test -p trackstorm-app --test readme -- --ignored`

mod common;

use common::{App, Options};
use egui::{Event, Key, Modifiers};
use egui_kittest::{SnapshotOptions, SnapshotResults};
use trackstorm_app::settings::ThemeChoice;
use trackstorm_i18n::Lang;

fn app(lang: Lang, theme: ThemeChoice, size: [f32; 2]) -> App {
    App::new(Options {
        lang,
        theme,
        size,
        scale: 2.0,
        git: Some(Ok(())),
        ..Options::default()
    })
}

fn save(results: &mut SnapshotResults, mut app: App, lang: Lang, name: &str) {
    app.harness.event(Event::PointerGone);
    app.settle();
    let folder = format!("../../docs/images/{}", lang.code());
    let options = SnapshotOptions::new().output_path(folder);
    app.harness.snapshot_options(name, &options);
    results.extend(app.harness.take_snapshot_results());
}

fn images(lang: Lang) {
    let t = |fr, en| if lang == Lang::Fr { fr } else { en };
    let mut results = SnapshotResults::new();
    let light = |size| app(lang, ThemeChoice::Light, size);

    let sheet = light([1500.0, 760.0]);
    save(&mut results, sheet, lang, "table");

    let mut review = light([1500.0, 860.0]);
    review.click(t("Refaire la page d’accueil", "Redesign the home page"));
    review.reach(t(
        "Agrandir : La même page sur un téléphone",
        "Enlarge: The same page on a phone",
    ));
    save(&mut results, review, lang, "timeline");

    let mut waiting = light([1100.0, 640.0]);
    waiting.click(t("Ce qui t’attend : 3", "Waiting for you: 3"));
    save(&mut results, waiting, lang, "waiting");

    let board = app(lang, ThemeChoice::Dark, [1300.0, 740.0]);
    let command = Modifiers::COMMAND;
    board.harness.key_press_modifiers(command, Key::Num2);
    save(&mut results, board, lang, "board");

    let mut plan = light([1100.0, 720.0]);
    plan.click(t("Vues du projet : Plan", "Project views: Plan"));
    save(&mut results, plan, lang, "plan");
}

#[test]
#[ignore = "images du README, à refaire à la main"]
fn english() {
    images(Lang::En);
}

#[test]
#[ignore = "images du README, à refaire à la main"]
fn french() {
    images(Lang::Fr);
}
