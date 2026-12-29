//! Combien coûte une image sur un gros projet. Lancé à la main, en release :
//! `cargo test --release -p trackstorm-app --test performance -- --ignored --nocapture`

mod common;

use common::{App, Options};
use egui::{Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, TouchPhase, vec2};
use std::time::{Duration, Instant};

const TASKS: usize = 10_000;

/// Médiane, 95 % et pire image, en millisecondes.
fn report(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize].as_secs_f64() * 1e3;
    println!(
        "{name:<34} médiane {:>6.2}   95 % {:>6.2}   pire {:>6.2}",
        at(0.5),
        at(0.95),
        at(1.0)
    );
}

fn frames(app: &mut App, count: usize, mut before: impl FnMut(&mut App, usize)) -> Vec<Duration> {
    let one = |i| {
        before(app, i);
        let start = Instant::now();
        app.harness.step();
        start.elapsed()
    };
    (0..count).map(one).collect()
}

fn wheel(app: &mut App, dy: f32) {
    app.harness.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, dy),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
}

#[test]
#[ignore = "mesure, à lancer en release"]
fn a_big_project_stays_smooth() {
    measure(TASKS, 0);
}

#[test]
#[ignore = "mesure, à lancer en release ; deux minutes pour écrire le projet"]
fn a_long_journal_stays_smooth() {
    measure(5_000, 100_000);
}

fn measure(extra: usize, journal: i64) {
    let start = Instant::now();
    let mut app = App::new(Options {
        size: [1600.0, 1000.0],
        extra,
        journal,
        ..Options::default()
    });
    println!(
        "projet écrit et ouvert en {:.1} s",
        start.elapsed().as_secs_f32()
    );
    app.harness
        .event(Event::PointerMoved(egui::pos2(800.0, 500.0)));

    report("tableau immobile", frames(&mut app, 200, |_, _| {}));
    report(
        "tableau qui défile",
        frames(&mut app, 300, |app, _| wheel(app, -180.0)),
    );

    app.harness
        .key_press_modifiers(Modifiers::COMMAND, Key::Num2);
    report("Kanban : ouverture", frames(&mut app, 3, |_, _| {}));
    report("Kanban", frames(&mut app, 100, |_, _| {}));
    app.harness
        .key_press_modifiers(Modifiers::COMMAND, Key::Num3);
    report("activité : ouverture", frames(&mut app, 3, |_, _| {}));
    report(
        "activité qui défile",
        frames(&mut app, 100, |app, _| wheel(app, -120.0)),
    );
    app.harness
        .key_press_modifiers(Modifiers::COMMAND, Key::Num1);
    app.settle();

    app.node("Rechercher une tâche").focus();
    app.harness.step();
    let letters: Vec<_> = "numéro 99".chars().map(String::from).collect();
    let typed = frames(&mut app, letters.len(), |app, i| {
        app.harness.event(Event::Text(letters[i].clone()));
    });
    report("recherche : une lettre", typed);
    app.settle();
    app.click("Effacer la recherche");

    app.node("Trier par Priorité").click();
    report("tri", frames(&mut app, 4, |_, _| {}));
    app.settle();

    let name = "Tâche numéro 3 du lot 0";
    app.write("Rechercher une tâche", name);
    app.node(name).click();
    report("ouverture d'une fiche", frames(&mut app, 30, |_, _| {}));
    app.settle();

    let order = app.stored();
    let order = order
        .all_tasks()
        .find(|t| t.title.starts_with("Prendre"))
        .unwrap()
        .id;
    app.click("Effacer la recherche");
    let start = Instant::now();
    app.agent(
        "Vitrine",
        &trackstorm_core::Command::Note {
            task: order,
            text: "Une nouvelle au milieu de toutes les autres.".into(),
            next_step: String::new(),
            corrects: None,
            images: vec![],
        },
    );
    println!(
        "un agent écrit en {:.0} ms",
        start.elapsed().as_secs_f64() * 1e3
    );
    let mut arrival = Vec::new();
    let start = Instant::now();
    while !app.has("Ce qui t’attend") || start.elapsed() < Duration::from_millis(700) {
        arrival.extend(frames(&mut app, 1, |_, _| {}));
        std::thread::sleep(Duration::from_millis(5));
    }
    report("arrivée d'une nouvelle", arrival);
}
