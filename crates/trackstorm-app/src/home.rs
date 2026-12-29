//! L'accueil : créer un projet, en ouvrir un, rejoindre une base partagée. Et ce qu'on voit d'un
//! projet qui ne s'ouvre pas.

use crate::{
    settings::SavedLocation,
    state::{Action, Cx, ProjectState},
    theme::{self, BODY, SMALL},
    widgets::{self, Button, Field, Look},
    worker::Problem,
};
use egui::{Id, ScrollArea, Sense, Ui, vec2};
use trackstorm_sound::Cue;

fn field(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    key: &str,
    label: &'static str,
    hint: &str,
) -> (String, bool) {
    let name = cx.tr(label);
    widgets::paragraph(ui, name, theme::medium(BODY), cx.p.ink);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let mut text = cx.screen.draft(key).clone();
    let field = Field {
        id: Id::unique("home").with(key),
        name,
        hint,
        framed: true,
        icon: None,
        right: 0.0,
    };
    let (_, entered) = field.show(ui, rect, &mut text);
    *cx.screen.draft(key) = text.clone();
    (text.trim().to_owned(), entered)
}

/// Un mot de passe ne va pas dans les brouillons ordinaires : il ne s'affiche ni ne se garde.
pub fn secret(ui: &mut Ui, cx: &mut Cx<'_>, key: &str) -> (String, bool) {
    let name = cx.tr("app.password");
    widgets::paragraph(ui, name, theme::medium(BODY), cx.p.ink);
    let mut text = cx.screen.draft(key).clone();
    let edit = egui::TextEdit::singleline(&mut text)
        .id(Id::unique("secret").with(key))
        .password(true)
        .font(theme::regular(BODY))
        .margin(egui::Margin::symmetric(11, 9))
        .desired_width(f32::INFINITY);
    let response = ui.add(edit);
    widgets::name_field(ui, &response, name);
    let entered = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    *cx.screen.draft(key) = text.clone();
    (text, entered)
}

pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, first_time: bool) {
    let p = cx.p;
    ScrollArea::vertical()
        .id_salt("home")
        .auto_shrink(false)
        .content_margin(0.0)
        .show(ui, |ui| {
            let width = (ui.available_width() - 40.0).min(460.0);
            let side = (ui.available_width() - width) / 2.0;
            let start = ui.cursor().min + vec2(side, 56.0);
            let place = egui::Rect::from_min_size(start, vec2(width, f32::INFINITY));
            ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 8.0;
                let (title, text) = if first_time {
                    ("app.welcome", "app.welcome_help")
                } else {
                    ("app.add_project", "app.add_project_help")
                };
                widgets::paragraph(ui, cx.tr(title), theme::semibold(22.0), p.ink);
                widgets::paragraph(ui, cx.tr(text), theme::regular(BODY), p.soft);
                ui.add_space(16.0);

                let (name, entered) = field(
                    ui,
                    cx,
                    "new-project",
                    "app.project_name",
                    cx.lang.tr("app.project_name_hint"),
                );
                let create = Button::new(cx.tr("app.create_project"), Look::Main).big();
                let create = create.show(ui).clicked() || entered;
                if create && name.is_empty() {
                    cx.play(Cue::Refuse);
                    cx.screen.focus = Some(Id::unique("home").with("new-project"));
                } else if create {
                    cx.push(Action::CreateProject(name));
                }
                widgets::paragraph(ui, cx.tr("app.create_help"), theme::regular(SMALL), p.soft);

                ui.add_space(20.0);
                widgets::paragraph(ui, cx.tr("app.or_open"), theme::semibold(BODY), p.ink);
                let open = Button::new(cx.tr("app.open_project"), Look::Edged)
                    .icon(crate::icons::Icon::Folder)
                    .big();
                if open.show(ui).clicked() {
                    cx.push(Action::PickProject);
                }

                ui.add_space(20.0);
                widgets::paragraph(ui, cx.tr("app.join_shared"), theme::semibold(BODY), p.ink);
                widgets::paragraph(ui, cx.tr("app.shared_help"), theme::regular(SMALL), p.soft);
                let hint = "postgres://ana@base.exemple.org/projets";
                let (address, sent) = field(ui, cx, "shared-address", "app.address", hint);
                let (password, entered) = secret(ui, cx, "shared-password");
                let join = Button::new(cx.tr("app.join"), Look::Edged)
                    .icon(crate::icons::Icon::Database)
                    .big();
                let join = join.show(ui).clicked() || entered || (sent && !password.is_empty());
                if join && address.is_empty() {
                    cx.play(Cue::Refuse);
                    cx.screen.focus = Some(Id::unique("home").with("shared-address"));
                } else if join {
                    cx.push(Action::Connect { address, password });
                }
            });
        });
}

/// Le projet n'est pas encore là, ou ne viendra pas.
pub fn unavailable(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState) {
    let p = cx.p;
    let slot = project.slot;
    let shared = matches!(project.location, SavedLocation::Shared { .. });
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(24, 24))
        .show(ui, |ui| {
            ui.set_width(ui.available_width().min(520.0));
            ui.spacing_mut().item_spacing.y = 8.0;
            widgets::paragraph(ui, project.name(), theme::semibold(22.0), p.ink);
            let address = project.location.address();
            if project.needs_password {
                if let Some(problem) = &project.problem {
                    let text = problem_text(cx, problem, shared);
                    widgets::paragraph(ui, &text, theme::regular(BODY), p.late);
                }
                widgets::paragraph(ui, cx.tr("app.password_ask"), theme::regular(BODY), p.ink);
                widgets::paragraph(ui, &address, theme::regular(SMALL), p.soft);
                let key = format!("password:{slot}");
                let (password, entered) = secret(ui, cx, &key);
                let go = Button::new(cx.tr("app.join"), Look::Main)
                    .big()
                    .show(ui)
                    .clicked();
                if go || entered {
                    cx.push(Action::GivePassword(slot, password));
                }
                return;
            }
            let Some(problem) = &project.problem else {
                widgets::paragraph(ui, cx.tr("app.opening"), theme::regular(BODY), p.soft);
                return;
            };
            let text = problem_text(cx, problem, shared);
            widgets::paragraph(ui, &text, theme::regular(BODY), p.ink);
            widgets::paragraph(ui, &address, theme::regular(SMALL), p.soft);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if *problem == Problem::TooOld {
                    let label = cx.tr("app.upgrade");
                    if Button::new(label, Look::Main).big().show(ui).clicked() {
                        cx.push(Action::Upgrade(slot));
                    }
                } else {
                    let label = cx.tr("app.retry");
                    if Button::new(label, Look::Main).big().show(ui).clicked() {
                        cx.push(Action::Retry(slot));
                    }
                }
                if *problem == Problem::TooNew && cx.versions.is_available() {
                    let label = cx.tr("versions.title");
                    if Button::new(label, Look::Edged).big().show(ui).clicked() {
                        cx.push(Action::ShowVersions);
                    }
                }
                let label = cx.tr("app.remove_from_list");
                if Button::new(label, Look::Plain).big().show(ui).clicked() {
                    cx.push(Action::RemoveProject(slot));
                }
            });
        });
}

pub fn problem_text(cx: &Cx<'_>, problem: &Problem, shared: bool) -> String {
    let key = match problem {
        Problem::Missing => "app.problem_missing",
        Problem::NotAProject => "app.problem_not_a_project",
        Problem::TooNew => "app.problem_too_new",
        Problem::TooOld => "app.problem_too_old",
        Problem::AlreadyExists => "app.problem_exists",
        Problem::Other(detail) => {
            let key = if shared {
                "app.problem_shared"
            } else {
                "app.problem_other"
            };
            return cx.tr_with(key, &[("detail", detail)]);
        }
    };
    cx.tr(key).to_owned()
}
