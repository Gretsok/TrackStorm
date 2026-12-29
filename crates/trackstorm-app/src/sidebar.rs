//! Le menu de gauche : ce qui attend la personne, ses projets, et les agents au travail.

use crate::{
    icons::{self, Icon},
    inbox, motion,
    state::{Action, Cx, MenuKind, Place, ProjectState},
    theme::{self, BODY, SMALL},
    versions_view, widgets,
};
use egui::{Id, Rect, Response, ScrollArea, Sense, Shape, Stroke, Ui, pos2, vec2};
use std::f32::consts::{FRAC_PI_2, TAU};
use trackstorm_core::Presence;

pub const WIDTH: f32 = 216.0;
const MOST_AGENTS: usize = 8;

pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, projects: &[ProjectState], place: Place, muted: bool) {
    let p = cx.p;
    let screen = ui.max_rect();
    let base = Id::unique("side");
    ui.spacing_mut().item_spacing = vec2(0.0, 1.0);

    let (brand, _) = ui.allocate_exact_size(vec2(screen.width(), 38.0), Sense::hover());
    let left = pos2(brand.left() + 11.0, brand.center().y);
    icons::logo(ui.painter(), left, p.ink, p.accent);
    let at = pos2(left.x + 27.0, left.y);
    let font = theme::semibold(15.0);
    widgets::put_text(ui.painter(), at, "TrackStorm", font, p.ink, 140.0);
    ui.add_space(6.0);

    let foot = Rect::from_min_max(pos2(screen.left(), screen.bottom() - 40.0), screen.max);
    let mut middle = Rect::from_min_max(ui.cursor().min, pos2(screen.right(), foot.top() - 4.0));
    let offer = middle.with_min_y(middle.bottom() - versions_view::OFFER - 4.0);
    let offered = cx.versions.offer().is_some();
    if offered {
        middle.max.y = offer.top() - 8.0;
    }
    // Le curseur du choix est dessiné sous les lignes, et glisse de l'une à l'autre.
    let knob = ui.painter().add(Shape::Noop);
    let mut chosen = None;
    widgets::within(ui, middle, "side-list", |ui| {
        ScrollArea::vertical()
            .auto_shrink(false)
            .content_margin(0.0)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                if !projects.is_empty() {
                    let response = waiting(ui, cx, projects, base);
                    if place == Place::Inbox {
                        chosen = Some(response.rect);
                    }
                    if response.clicked() {
                        cx.push(Action::Go(Place::Inbox));
                    }
                    ui.add_space(18.0);
                }
                label(ui, cx, "app.projects", base, place);
                for project in projects {
                    let response = line(ui, cx, project, base);
                    if place == Place::Project(project.slot) {
                        chosen = Some(response.rect);
                    }
                }
                agents(ui, cx, projects, base);
            });
    });
    if let Some(rect) = chosen {
        let inside = rect.translate(-screen.min.to_vec2());
        let rect = motion::glide_rect(ui.ctx(), base.with("knob"), inside);
        let rect = rect.translate(screen.min.to_vec2());
        let shape =
            egui::epaint::RectShape::new(rect, 8, p.lift, p.rim(), egui::StrokeKind::Outside);
        let shapes = vec![p.rest().as_shape(rect, 8).into(), shape.into()];
        ui.painter().set(knob, Shape::Vec(shapes));
    }

    if offered {
        // Son bord et son ombre débordent un peu.
        versions_view::offer(ui, cx, offer.shrink2(vec2(2.0, 2.0)));
    }

    // --- Pied : réglages et haut-parleur ---
    let settings = Rect::from_min_max(foot.min, pos2(foot.right() - 38.0, foot.top() + 34.0));
    let name = cx.tr("app.settings");
    let response = widgets::area(ui, settings, base.with("settings"), name);
    widgets::hover_fill(ui, &response, 8);
    let center = pos2(settings.left() + 18.0, settings.center().y);
    Icon::Sliders.paint(ui.painter(), center, 15.0, p.soft, 0.0);
    let at = pos2(settings.left() + 36.0, settings.center().y);
    widgets::put_text(ui.painter(), at, name, theme::medium(BODY), p.ink, 120.0);
    widgets::focus_ring(ui, &response, 8);
    if response.clicked() {
        let slot = projects.first().map_or(0, |p| p.slot);
        cx.open_menu(ui.ctx(), slot, MenuKind::Settings, settings);
    }
    let sound = Rect::from_min_size(pos2(foot.right() - 34.0, foot.top()), vec2(34.0, 34.0));
    let (icon, key) = if muted {
        (Icon::Muted, "app.unmute")
    } else {
        (Icon::Sound, "app.mute")
    };
    if widgets::icon_button(ui, sound, base.with("sound"), icon, cx.tr(key)).clicked() {
        use crate::settings::SoundChoice::{All, Off};
        cx.change_settings(move |s| s.sound = if s.sound == Off { All } else { Off });
        if muted {
            cx.push(Action::Listen(trackstorm_sound::Sound::new(
                trackstorm_sound::Cue::Press,
            )));
        }
    }
}

fn row(ui: &mut Ui, id: Id, height: f32, name: &str) -> Response {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let response = widgets::area(ui, rect, id, name);
    widgets::hover_fill(ui, &response, 8);
    widgets::focus_ring(ui, &response, 8);
    response
}

fn waiting(ui: &mut Ui, cx: &Cx<'_>, projects: &[ProjectState], base: Id) -> Response {
    let p = cx.p;
    let count = inbox::count(projects);
    let label = cx.tr("app.inbox");
    let name = format!("{label}{}{count}", cx.lang.colon());
    let response = row(ui, base.with("inbox"), 36.0, &name);
    let rect = response.rect;
    let left = pos2(rect.left() + 11.0, rect.center().y);
    let room = rect.width() - 50.0;
    widgets::put_text(ui.painter(), left, label, theme::medium(BODY), p.ink, room);
    if count > 0 {
        // Une demande de plus : le compteur bat une fois.
        let beat = motion::pulse(ui.ctx(), base.with("count"), count, 0.5);
        let scale = beat.map_or(1.0, |t| 1.0 + 0.22 * (t * std::f32::consts::PI).sin());
        let center = pos2(rect.right() - 21.0, rect.center().y);
        let transform = motion::scaled_about(center, scale);
        motion::paint_transformed(ui, transform, |ui| {
            widgets::counter(ui.painter(), p, center, count);
        });
    } else {
        // Le compteur repart de zéro : la prochaine demande le fera battre.
        motion::pulse(ui.ctx(), base.with("count"), 0, 0.5);
    }
    response
}

fn label(ui: &mut Ui, cx: &mut Cx<'_>, key: &'static str, base: Id, place: Place) {
    let p = cx.p;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover());
    let left = pos2(rect.left() + 11.0, rect.center().y);
    widgets::put_text(
        ui.painter(),
        left,
        cx.tr(key),
        theme::regular(SMALL),
        p.soft,
        150.0,
    );
    if key == "app.projects" {
        let center = pos2(rect.right() - 17.0, rect.center().y);
        let button = Rect::from_center_size(center, vec2(26.0, 26.0));
        let name = cx.tr("app.add_project");
        let add = widgets::icon_button(ui, button, base.with("add"), Icon::Plus, name);
        if add.clicked() && place != Place::Home {
            cx.push(Action::Go(Place::Home));
        }
    }
}

fn line(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState, base: Id) -> Response {
    let p = cx.p;
    let slot = project.slot;
    let id = base.with(("project", slot));
    let response = row(ui, id, 34.0, project.name());
    let rect = response.rect;
    let painter = ui.painter().clone();
    let center = pos2(rect.left() + 18.0, rect.center().y);
    let lost = project.problem.is_some() || project.needs_password;
    if lost {
        painter.circle_stroke(center, 5.6, Stroke::new(1.6, p.late));
        let bar = [center - vec2(0.0, 2.6), center + vec2(0.0, 0.6)];
        painter.line_segment(bar, Stroke::new(1.6, p.late));
        painter.circle_filled(center + vec2(0.0, 2.8), 0.9, p.late);
    } else {
        painter.circle_stroke(center, 6.0, Stroke::new(2.4, p.track));
        let done = motion::glide(ui.ctx(), id.with("done"), project.summary.done * 100.0) / 100.0;
        if done > 0.0 {
            let steps = (done * 40.0).ceil().max(2.0) as usize;
            let arc = (0..=steps).map(|i| {
                let a = -FRAC_PI_2 + TAU * done * i as f32 / steps as f32;
                center + vec2(a.cos(), a.sin()) * 6.0
            });
            painter.add(Shape::line(arc.collect(), Stroke::new(2.4, p.done)));
        }
    }
    let over = ui.rect_contains_pointer(rect) || response.has_focus();
    let left = pos2(rect.left() + 36.0, rect.center().y);
    let room = rect.width() - 36.0 - 38.0;
    let ink = if lost { p.soft } else { p.ink };
    widgets::put_text(
        &painter,
        left,
        project.name(),
        theme::medium(BODY),
        ink,
        room,
    );
    let right = pos2(rect.right() - 18.0, rect.center().y);
    let button = Rect::from_center_size(right, vec2(26.0, 26.0));
    let more_id = id.with("more");
    let near = over || ui.memory(|m| m.has_focus(more_id));
    if near {
        let name = cx.tr_with("app.project_menu", &[("name", project.name())]);
        if widgets::icon_button(ui, button, more_id, Icon::More, &name).clicked() {
            cx.open_menu(ui.ctx(), slot, MenuKind::Project(slot), button);
        }
    } else if !lost {
        let text = project.summary.open.to_string();
        let font = theme::regular(SMALL);
        painter.text(right, egui::Align2::CENTER_CENTER, text, font, p.soft);
    }
    if response.clicked() {
        cx.push(Action::Go(Place::Project(slot)));
    }
    if response.secondary_clicked() {
        cx.open_menu(ui.ctx(), slot, MenuKind::Project(slot), button);
    }
    response
}

fn agents(ui: &mut Ui, cx: &mut Cx<'_>, projects: &[ProjectState], base: Id) {
    let p = cx.p;
    let lines = projects.iter().flat_map(|project| {
        let agents = project.summary.agents.iter();
        agents.map(move |agent| (project, agent))
    });
    let mut lines: Vec<_> = lines.collect();
    if lines.is_empty() {
        return;
    }
    lines.sort_by_key(|(_, a)| a.presence != Presence::Active);
    ui.add_space(18.0);
    label(ui, cx, "app.agents", base, Place::Home);
    for (project, agent) in lines.into_iter().take(MOST_AGENTS) {
        let Some(snapshot) = &project.snapshot else {
            continue;
        };
        let task = agent.task.and_then(|id| snapshot.project.task(id));
        let doing = match (agent.presence, task) {
            (Presence::Active, Some(task)) => task.title.clone(),
            (Presence::Active, None) => cx.tr("app.agent_idle").to_owned(),
            (Presence::Silent, _) => cx.tr("app.agent_silent").to_owned(),
            (Presence::Gone, _) => cx.tr("app.agent_gone").to_owned(),
        };
        let name = snapshot.short_name(&agent.who);
        let id = base.with(("agent", project.slot, format!("{:?}", agent.who)));
        let response = row(ui, id, 46.0, &format!("{name}{}{doing}", cx.lang.colon()));
        let rect = response.rect;
        let painter = ui.painter();
        let center = pos2(rect.left() + 24.0, rect.center().y);
        widgets::avatar(painter, p, center, 28.0, snapshot, &agent.who);
        let dot = center + vec2(13.0, 13.0);
        painter.circle_filled(dot, 5.5, p.ground);
        let ink = if agent.presence == Presence::Active {
            p.done
        } else {
            p.off
        };
        painter.circle_filled(dot, 3.5, ink);
        let x = rect.left() + 48.0;
        let room = rect.right() - x - 8.0;
        let y = rect.center().y;
        let font = theme::medium(BODY);
        widgets::put_text(painter, pos2(x, y - 9.0), &name, font, p.ink, room);
        let font = theme::regular(SMALL);
        widgets::put_text(painter, pos2(x, y + 9.0), &doing, font, p.soft, room);
        if response.clicked() {
            match agent.task {
                Some(task) => cx.push(Action::Open(project.slot, task)),
                None => cx.push(Action::Go(Place::Project(project.slot))),
            }
        }
    }
}
