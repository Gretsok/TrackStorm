//! La vraie fenêtre, sur un projet d'exemple neuf. Ni tes projets ni tes réglages ne sont touchés.
//!
//! ```text
//! cargo run --release -p trackstorm-app --example demo -- [--lang en] [--dark] [--tasks 10000]
//!     [--open projet.trackstorm] [--git | --no-github] [--measure] [--shot image.png [--wait 10]]
//! ```
//!
//! `--open` montre ce projet-ci au lieu de l'exemple : de quoi regarder une IA y écrire.
//! `--git` donne un dépôt à l'exemple ; `--no-github` aussi, mais sans accès à GitHub.
//! `--measure` fait défiler le tableau quelques secondes et dit combien coûte une image.
//! `--shot` enregistre ce que la carte graphique a vraiment dessiné après `--wait` secondes, 3 sans
//! cette option, puis ferme. Ces deux-là se taisent.

#[path = "../tests/common/demo.rs"]
mod demo;

use eframe::egui::{self, ViewportCommand};
use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use trackstorm_app::{
    app::{Services, TrackStorm},
    github::Git,
    settings::{Settings, SoundChoice, ThemeChoice},
};
use trackstorm_git::Access;
use trackstorm_i18n::Lang;

struct Demo {
    app: TrackStorm,
    start: Instant,
    measure: bool,
    shot: Option<PathBuf>,
    wait: Duration,
    asked: bool,
    last: Option<Instant>,
    /// Entre deux images, puis le travail du processeur pour une image, en millisecondes.
    between: Vec<f32>,
    work: Vec<f32>,
}

impl eframe::App for Demo {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.app.logic(ctx, frame);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
        let ctx = ui.ctx().clone();
        let age = self.start.elapsed();
        if self.measure {
            ctx.request_repaint();
            let now = Instant::now();
            // La première seconde ouvre le projet et prépare les polices.
            if age > Duration::from_secs(1) {
                let last = self.last.map(|l| (now - l).as_secs_f32() * 1e3);
                self.between.extend(last);
                self.work.extend(frame.info().cpu_usage.map(|s| s * 1e3));
            }
            self.last = Some(now);
            if age > Duration::from_secs(6) {
                report("entre deux images", &mut self.between);
                report("travail par image", &mut self.work);
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        if let Some(path) = &self.shot {
            ctx.request_repaint_after(Duration::from_millis(50));
            if age > self.wait && !self.asked {
                self.asked = true;
                let (path, close) = (path.clone(), ctx.clone());
                ctx.request_screenshot(move |shot| {
                    let [width, height] = shot.resolution().map(|n| n as u32);
                    let kind = image::ColorType::Rgba8;
                    match image::save_buffer(&path, shot.as_raw(), width, height, kind) {
                        Ok(()) => println!("{} : {width} × {height}", path.display()),
                        Err(error) => eprintln!("{error}"),
                    }
                    close.send_viewport_cmd(ViewportCommand::Close);
                });
            }
        }
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.app.raw_input_hook(ctx, input);
        if self.measure {
            let middle = input.screen_rect.map(|r| r.center());
            input.events.extend(middle.map(egui::Event::PointerMoved));
            // Descend, puis remonte.
            let down = self.start.elapsed().as_secs() % 4 < 2;
            input.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, if down { -60.0 } else { 60.0 }),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Trackpad,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }
}

fn report(name: &str, times: &mut [f32]) {
    if times.is_empty() {
        return println!("{name} : rien");
    }
    times.sort_by(f32::total_cmp);
    let at = |share: f32| times[((times.len() - 1) as f32 * share) as usize];
    println!(
        "{name} : médiane {:.2} ms, 95 % {:.2}, pire {:.2} ({} images)",
        at(0.5),
        at(0.95),
        at(1.0),
        times.len()
    );
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|a| a == name);
    let value = |name: &str| {
        let at = args.iter().position(|a| a == name)?;
        args.get(at + 1).cloned()
    };
    let lang = value("--lang").and_then(|l| Lang::from_locale(&l));
    let lang = lang.unwrap_or(Lang::Fr);
    let folder = tempfile::tempdir().expect("un dossier temporaire");
    let project = folder.path().join("Demo.trackstorm");
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.expect("une horloge à l'heure").as_millis() as i64;
    let open = value("--open").map(PathBuf::from);
    let git = has("--git") || has("--no-github");
    demo::create(&project, now, lang != Lang::Fr, git);
    if let Some(tasks) = value("--tasks").and_then(|n| n.parse().ok()) {
        demo::fill(&project, now, tasks, 0);
    }
    let settings_path = folder.path().join("settings.toml");
    let settings = Settings {
        lang: Some(lang),
        theme: if has("--dark") {
            ThemeChoice::Dark
        } else {
            ThemeChoice::Light
        },
        user: Some("Ana".into()),
        sound: if has("--measure") || has("--shot") {
            SoundChoice::Off
        } else {
            SoundChoice::default()
        },
        ..Settings::default()
    };
    settings.save(&settings_path).expect("des réglages écrits");
    // Le dépôt de l'exemple n'existe pas : GitHub répond ici à la main.
    let connected = !has("--no-github");
    let git = Git {
        branches: Box::new(move |_, names| {
            if connected {
                Ok(demo::branches(names))
            } else {
                Err(Access::NoCli)
            }
        }),
        ..Git::default()
    };
    let services = Services {
        settings_path: Some(settings_path),
        git: if open.is_some() { Git::default() } else { git },
        ..Services::default()
    };
    let (measure, shot) = (has("--measure"), value("--shot").map(PathBuf::from));
    let wait = value("--wait").and_then(|s| s.parse().ok()).unwrap_or(3);
    let shown = open.unwrap_or(project);
    trackstorm_app::window(trackstorm_app::WINDOW, move |ctx| Demo {
        app: TrackStorm::new(ctx, services, Some(&shown)),
        start: Instant::now(),
        measure,
        shot,
        wait: Duration::from_secs(wait),
        asked: false,
        last: None,
        between: Vec::new(),
        work: Vec::new(),
    })
}
