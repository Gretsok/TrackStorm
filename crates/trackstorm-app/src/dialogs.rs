//! Les rares fenêtres posées par-dessus : relier une IA, un dépôt ou GitHub, renommer un projet,
//! dire un plantage, gérer les versions.

use crate::{
    ask::copy_box,
    crash, git,
    journal::Crash,
    motion,
    settings::SavedLocation,
    state::{Action, Cx, Dialog, ProjectState},
    theme::{self, BODY, SMALL},
    versions_view,
    widgets::{self, Button, Field, Look},
    worker::Slot,
};
use egui::{Id, Key, Rect, Sense, Ui, pos2, vec2};
use trackstorm_core::Command;
use trackstorm_sound::{Cue, Sound};

enum Content<'a> {
    ConnectAi(&'a ProjectState),
    Rename(&'a ProjectState),
    Repository(&'a ProjectState),
    GitHub(&'a ProjectState),
    Crash(Crash),
    Versions,
}

fn project(projects: &[ProjectState], slot: Slot) -> Option<&ProjectState> {
    projects.iter().find(|p| p.slot == slot)
}

pub fn show(ui: &Ui, cx: &mut Cx<'_>, projects: &[ProjectState], screen: Rect) {
    let Some(dialog) = cx.screen.dialog else {
        return;
    };
    let content = match dialog {
        Dialog::ConnectAi(slot) => project(projects, slot).map(Content::ConnectAi),
        Dialog::RenameProject(slot) => project(projects, slot).map(Content::Rename),
        Dialog::Repository(slot) => project(projects, slot).map(Content::Repository),
        Dialog::ConnectGitHub(slot) => project(projects, slot).map(Content::GitHub),
        Dialog::Crash => cx.screen.crash.clone().map(Content::Crash),
        Dialog::Versions => Some(Content::Versions),
    };
    let Some(content) = content else {
        cx.screen.dialog = None;
        return;
    };
    let ctx = ui.ctx().clone();
    let p = cx.p;
    let id = Id::unique("dialog");
    let t = motion::appearance_progress(&ctx, id, motion::OPEN);
    let mut close = false;
    let area = egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .constrain(false);
    area.show(&ctx, |ui| {
        ui.set_clip_rect(screen);
        let ground = ui.interact(screen, id.with("ground"), Sense::click());
        close |= ground.clicked();
        let shade = egui::Color32::from_black_alpha((90.0 * motion::ease_out(t)) as u8);
        ui.painter().rect_filled(screen, 0.0, shade);
        let width = (screen.width() - 40.0).min(560.0);
        let height = ctx
            .data(|d| d.get_temp::<f32>(id.with("height")))
            .unwrap_or(320.0);
        let top = ((screen.height() - height) * 0.42).max(16.0);
        let corner = pos2(screen.center().x - width / 2.0, screen.top() + top);
        let place = Rect::from_min_size(corner, vec2(width, screen.height() - top - 16.0));
        ui.set_opacity(motion::ease_out(t));
        let transform = motion::opening(place.center_top() + vec2(0.0, 120.0), t);
        motion::paint_transformed(ui, transform, |ui| {
            let builder = egui::UiBuilder::new().max_rect(place);
            let inner = ui.scope_builder(builder, |ui| {
                let frame = egui::Frame::new()
                    .fill(p.lift)
                    .stroke(p.rim())
                    .shadow(p.float())
                    .corner_radius(14)
                    .inner_margin(egui::Margin::symmetric(24, 22));
                frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 8.0;
                    // Un clic dans la fenêtre ne la ferme pas.
                    let inside = ui.max_rect().expand(20.0);
                    ui.interact(inside, id.with("inside"), Sense::click());
                    match &content {
                        Content::ConnectAi(project) => connect(ui, cx, project, &mut close),
                        Content::Rename(project) => rename(ui, cx, project, &mut close),
                        Content::Repository(project) => {
                            git::repository(ui, cx, project, &mut close);
                        }
                        Content::GitHub(project) => git::connection(ui, cx, project, &mut close),
                        Content::Crash(found) => crash::show(ui, cx, found, &mut close),
                        Content::Versions => versions_view::show(ui, cx, screen, &mut close),
                    }
                });
            });
            let tall = inner.response.rect.height();
            ctx.data_mut(|d| d.insert_temp(id.with("height"), tall));
        });
    });
    close |= ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
    if close {
        cx.play(Cue::Close);
        cx.screen.dialog = None;
    }
}

/// Le programme que les IA lancent, livré à côté de l'application. Celui du lanceur, s'il y en a
/// un, passe devant (`Cx::server`).
fn server_path() -> String {
    let name = format!("trackstorm-mcp{}", std::env::consts::EXE_SUFFIX);
    let here = std::env::current_exe().ok();
    let beside = here.and_then(|p| Some(p.parent()?.join(&name)));
    beside.map_or(name, |p| p.display().to_string())
}

fn connect(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState, close: &mut bool) {
    let p = cx.p;
    widgets::paragraph(ui, cx.tr("app.connect_ai"), theme::semibold(18.0), p.ink);
    widgets::paragraph(ui, cx.tr("app.connect_help"), theme::regular(BODY), p.ink);
    let (address, shared) = match &project.location {
        SavedLocation::File { path } => (path.display().to_string(), false),
        // L'adresse sans mot de passe : il se donne à part, jamais dans une ligne de commande.
        SavedLocation::Shared {
            host,
            port,
            database,
            user,
            ..
        } => (format!("postgres://{user}@{host}:{port}/{database}"), true),
    };
    let server = cx.server.clone().unwrap_or_else(server_path);
    ui.add_space(6.0);
    widgets::paragraph(ui, "Claude Code", theme::semibold(BODY), p.ink);
    let command = format!("claude mcp add trackstorm -- \"{server}\" \"{address}\"");
    ui.push_id("claude", |ui| copy_box(ui, cx, &command, true));
    widgets::paragraph(ui, "Codex", theme::semibold(BODY), p.ink);
    let command = format!("codex mcp add trackstorm -- \"{server}\" \"{address}\"");
    ui.push_id("codex", |ui| copy_box(ui, cx, &command, true));
    widgets::paragraph(
        ui,
        cx.tr("app.connect_other"),
        theme::regular(SMALL),
        p.soft,
    );
    if shared {
        widgets::paragraph(
            ui,
            cx.tr("app.connect_shared"),
            theme::regular(SMALL),
            p.soft,
        );
    }
    ui.add_space(6.0);
    if Button::new(cx.tr("app.close"), Look::Main)
        .big()
        .show(ui)
        .clicked()
    {
        *close = true;
    }
}

/// Le champ où l'on renomme un projet, pour y aller dès l'ouverture.
pub fn name_field() -> Id {
    Id::unique("project-name")
}

fn rename(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState, close: &mut bool) {
    let p = cx.p;
    widgets::paragraph(
        ui,
        cx.tr("app.rename_project"),
        theme::semibold(18.0),
        p.ink,
    );
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let mut text = cx.screen.draft("project-name").clone();
    let name = cx.tr("app.project_name");
    let field = Field {
        id: name_field(),
        name,
        hint: name,
        framed: true,
        icon: None,
        right: 0.0,
    };
    let (_, entered) = field.show(ui, rect, &mut text);
    let written = text.trim().to_owned();
    *cx.screen.draft("project-name") = text;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let save = Button::new(cx.tr("app.save"), Look::Main)
            .big()
            .show(ui)
            .clicked();
        if (save || entered) && !written.is_empty() {
            *close = true;
            cx.push(Action::Do {
                slot: project.slot,
                commands: vec![Command::ChangeProject {
                    name: Some(written),
                    goal: None,
                    policy: None,
                    reason: String::new(),
                }],
                sound: Some(Sound::new(Cue::Press)),
                draft: None,
            });
        }
        if Button::new(cx.tr("app.back"), Look::Plain)
            .big()
            .show(ui)
            .clicked()
        {
            *close = true;
        }
    });
}
