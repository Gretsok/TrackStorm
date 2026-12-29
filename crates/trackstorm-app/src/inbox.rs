//! « Ce qui t'attend » : les questions, les validations et les arrêts de tous les projets, le plus
//! pressé d'abord.

use crate::{
    ask, motion,
    said::phase_key,
    state::{Action, Cx, ProjectState, Waiting},
    theme::{self, BODY, SMALL},
    widgets,
};
use egui::{Id, ScrollArea, Sense, Ui, emath::TSTransform, pos2, vec2};

pub fn count(projects: &[ProjectState]) -> usize {
    projects.iter().map(|p| p.summary.inbox.len()).sum()
}

pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, projects: &[ProjectState]) {
    let p = cx.p;
    let total = count(projects);
    let items = sorted(projects);
    let shown: Vec<_> = items
        .iter()
        .map(|(project, w)| (project.slot, w.task, w.since, format!("{:?}", w.expected)))
        .collect();
    let steady = motion::is_steady(ui.ctx(), Id::unique("inbox"), Id::unique(shown));
    ScrollArea::vertical()
        .id_salt("inbox")
        .auto_shrink(false)
        .content_margin(0.0)
        .show(ui, |ui| {
            let margin = egui::Margin {
                left: 24,
                right: 24,
                top: 24,
                bottom: 40,
            };
            egui::Frame::NONE.inner_margin(margin).show(ui, |ui| {
                ui.set_width(ui.available_width().min(680.0));
                let title = match total {
                    0 => cx.tr("app.nothing_waits").to_owned(),
                    1 => cx.tr("app.one_waits").to_owned(),
                    n => cx.tr_with("app.many_wait", &[("n", &n.to_string())]),
                };
                widgets::paragraph(ui, &title, theme::semibold(22.0), p.ink);
                ui.add_space(10.0);
                if total == 0 {
                    let text = cx.tr("app.nothing_waits_help");
                    widgets::paragraph(ui, text, theme::regular(BODY), p.soft);
                    return;
                }
                let several = projects
                    .iter()
                    .filter(|p| !p.summary.inbox.is_empty())
                    .count()
                    > 1;
                for (project, waiting) in items {
                    item(ui, cx, project, waiting, several, steady);
                    ui.add_space(12.0);
                }
            });
        });
}

/// Mélange les projets sans perdre l'ordre de chacun : ce qui bloque un agent d'abord.
fn sorted(projects: &[ProjectState]) -> Vec<(&ProjectState, Waiting)> {
    let all = |p| {
        let project: &ProjectState = p;
        project.summary.inbox.iter().map(move |w| (project, *w))
    };
    let mut items: Vec<_> = projects.iter().flat_map(all).collect();
    items.sort_by_key(|(_, w)| ask::phase_of(w.expected));
    items
}

fn item(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    waiting: Waiting,
    several: bool,
    steady: bool,
) {
    let Some(snapshot) = project.snapshot.clone() else {
        return;
    };
    let Some(task) = snapshot.project.task(waiting.task) else {
        return;
    };
    let p = cx.p;
    let slot = project.slot;
    let key = format!("{:?}", waiting.expected);
    let id = Id::unique("waiting").with((slot, waiting.task, key));
    let top = ui.cursor().top() - ui.min_rect().top();
    let dy = motion::glide(ui.ctx(), id, top) - top;
    let t = motion::appearance_progress(ui.ctx(), id, 0.24);
    let transform =
        TSTransform::from_translation(vec2(0.0, dy + 8.0 * (1.0 - motion::ease_out(t))));
    motion::paint_transformed(ui, transform, |ui| {
        ui.scope(|ui| {
            ui.multiply_opacity(motion::ease_out(t));
            ask::boxed(ui, p, false, |ui| {
                let phase = ask::phase_of(waiting.expected);
                let label = cx.tr(phase_key(phase));
                let size = vec2(ui.available_width(), 24.0);
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                let painter = ui.painter().clone();
                let left = rect.left_center();
                let pill = widgets::pill(&painter, p, left, phase, label, 200.0, 1.0);
                let font = theme::medium(BODY);
                let x = pill.right() + 10.0;
                let since = cx.zone.short(cx.lang, waiting.since, cx.now);
                let text = if several {
                    format!("{} · {since}", project.name())
                } else {
                    since
                };
                let small = theme::regular(SMALL);
                let since = widgets::line(&painter, &text, small, p.soft, 200.0);
                let at = pos2(rect.right() - since.size().x, rect.center().y);
                let room = at.x - x - 12.0;
                widgets::put(&painter, at, since);
                let galley = widgets::line(&painter, &task.title, font, p.ink, room);
                let place = egui::Rect::from_min_size(
                    pos2(x, rect.center().y - galley.size().y / 2.0),
                    galley.size(),
                );
                let response = widgets::area(ui, place, id.with("open"), &task.title);
                if response.hovered() {
                    let line = egui::Stroke::new(1.0, p.ink);
                    painter.hline(place.x_range(), place.bottom() - 0.5, line);
                }
                widgets::put(&painter, place.left_center(), galley);
                widgets::focus_ring(ui, &response, 4);
                if response.clicked() {
                    cx.push(Action::Open(slot, task.id));
                }
                ui.add_space(4.0);
                ask::show(ui, cx, project, &snapshot, task, waiting.expected, steady);
            });
        });
    });
}
