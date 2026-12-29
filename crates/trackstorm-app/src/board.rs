//! Le Kanban : quatre colonnes, de « à faire » à « terminé ». Une carte ne se déplace pas à la
//! main : son état se gagne en travaillant, ou se change dans son menu.

use crate::{
    effects::Effect,
    icons::phase_glyph,
    motion,
    pictures::Detail,
    rows::{self, Lane, Moment},
    said::phase_key,
    sheet::{self, thumbnail},
    snapshot::Snapshot,
    state::{Action, Cx, MenuKind, ProjectState},
    theme::{self, BODY, SMALL},
    widgets,
};
use egui::{Id, Rect, ScrollArea, Ui, pos2, text::LayoutJob, vec2};
use trackstorm_core::{Phase, Task, TaskId};

const GAP: f32 = 14.0;
const LEAST: f32 = 200.0;
const PAGE: usize = 60;

fn lane_look(lane: Lane) -> (&'static str, Phase) {
    match lane {
        Lane::Todo => ("app.lane_todo", Phase::Todo),
        Lane::InProgress => ("app.lane_in_progress", Phase::InProgress),
        Lane::Waiting => ("app.lane_waiting", Phase::Review),
        Lane::Done => ("app.lane_done", Phase::Done),
    }
}

pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState) {
    let Some(snapshot) = project.snapshot.clone() else {
        return;
    };
    let moment = cx.moment(project);
    let lanes = rows::board(&snapshot, &project.view, &moment);
    let screen = ui.max_rect();
    let p = cx.p;
    ScrollArea::both()
        .id_salt(("board", project.slot))
        .auto_shrink(false)
        .content_margin(0.0)
        .show(ui, |ui| {
            let origin = ui.max_rect().min + vec2(18.0, 12.0);
            let width = ((screen.width() - 36.0 - 3.0 * GAP) / 4.0)
                .max(LEAST)
                .floor();
            let mut tallest: f32 = 0.0;
            for (i, (lane, tasks)) in Lane::ALL.into_iter().zip(&lanes).enumerate() {
                let left = origin.x + i as f32 * (width + GAP);
                let (key, phase) = lane_look(lane);
                let center = pos2(left + 9.0, origin.y + 11.0);
                let painter = ui.painter();
                phase_glyph(painter, center, phase, p.glyph(phase), p.card, 1.0, 1.0);
                let at = pos2(left + 24.0, center.y);
                let title = theme::semibold(BODY);
                let end = widgets::put_text(painter, at, cx.tr(key), title, p.ink, width - 60.0);
                let count = tasks.len().to_string();
                let at = pos2(end + 8.0, center.y);
                widgets::put_text(painter, at, &count, theme::regular(SMALL), p.soft, 40.0);
                let head = Rect::from_min_size(pos2(left, origin.y), vec2(width, 22.0));
                let name = format!("{}{}{count}", cx.tr(key), cx.lang.colon());
                widgets::spoken(
                    ui,
                    head,
                    Id::unique("lane").with((project.slot, key)),
                    &name,
                );
                let mut y = 34.0;
                for id in tasks.iter().take(PAGE) {
                    let at = pos2(left, origin.y + y);
                    y += card(ui, cx, project, &snapshot, *id, at, width, &moment) + 8.0;
                }
                if tasks.len() > PAGE {
                    let rest = (tasks.len() - PAGE).to_string();
                    let text = cx.tr_with("app.lane_more", &[("n", &rest)]);
                    let at = pos2(left + 2.0, origin.y + y + 12.0);
                    let font = theme::regular(SMALL);
                    widgets::put_text(ui.painter(), at, &text, font, p.soft, width);
                    y += 30.0;
                }
                tallest = tallest.max(y);
            }
            ui.set_min_size(vec2(36.0 + 4.0 * width + 3.0 * GAP, tallest + 40.0));
        });
}

#[allow(clippy::too_many_arguments)]
fn card(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    id: TaskId,
    at: egui::Pos2,
    width: f32,
    moment: &Moment,
) -> f32 {
    let Some(task) = snapshot.project.task(id) else {
        return 0.0;
    };
    let p = cx.p;
    let slot = project.slot;
    let phase = snapshot.project.phase(task, moment.now);
    let ink = if phase == Phase::Done { p.soft } else { p.ink };
    let mut job = LayoutJob::simple(task.title.clone(), theme::medium(BODY), ink, width - 24.0);
    job.wrap.max_rows = 3;
    let title = ui.painter().layout_job(job);
    let shot = snapshot.images(id).last().filter(|_| phase != Phase::Done);
    let picture = if shot.is_some() { 102.0 } else { 0.0 };
    let asks = if phase.is_waiting() { 34.0 } else { 0.0 };
    let points = if task.criteria.is_empty() || phase == Phase::Done {
        0.0
    } else {
        14.0
    };
    let height = 12.0 + picture + title.size().y + 10.0 + asks + points + 22.0 + 12.0;
    let base = Id::unique("card").with((slot, id));
    let real = Rect::from_min_size(at, vec2(width, height));
    // Rapporté au tableau : un défilement ne fait pas glisser les cartes.
    let corner = ui.min_rect().min;
    let inside = real.translate(-corner.to_vec2());
    let shown = motion::glide_rect(ui.ctx(), base, inside).translate(corner.to_vec2());
    let shown = Rect::from_min_size(shown.min, real.size());
    let response = widgets::area(ui, real, base.with("open"), &task.title);
    let clip = ui.clip_rect();
    if !clip.intersects(real) && !clip.intersects(shown) {
        return height;
    }
    let hover = motion::hover_progress(&response);
    let down = response.is_pointer_button_down_on();
    let scale = motion::press_scale(ui.ctx(), base, down);
    let transform = motion::scaled_about(shown.center(), 1.0 - (1.0 - scale) * 0.4);
    motion::paint_transformed(ui, transform, |ui| {
        let painter = ui.painter().clone();
        let mut shadow = p.raised();
        shadow.color = shadow.color.gamma_multiply(hover);
        painter.add(shadow.as_shape(shown, 10));
        widgets::lifted(&painter, p, shown, 10, p.lift);
        if let Some(t) = cx.effects.progress(ui.ctx(), slot, id, Effect::News) {
            let glow = p.run.gamma_multiply(0.14 * (1.0 - t).powi(2));
            painter.rect_filled(shown, 10.0, glow);
        }
        let left = shown.left() + 12.0;
        let mut y = shown.top() + 12.0;
        if let Some(shot) = shot {
            let key = (slot, shot.image.number, Detail::Card);
            let picture = cx.pictures.get(ui.ctx(), key);
            let frame = Rect::from_min_size(pos2(left, y), vec2(width - 24.0, 92.0));
            thumbnail(&painter, p, frame, &picture, 6);
            y += 102.0;
        }
        let tall = title.size().y;
        painter.galley(pos2(left, y), title, ink);
        y += tall + 10.0;
        if asks > 0.0 {
            let label = cx.tr(phase_key(phase));
            let at = pos2(left - 2.0, y + 12.0);
            sheet::pill(ui, cx, &painter, at, (slot, id), phase, label, width - 20.0);
            y += 34.0;
        }
        if points > 0.0 {
            let (done, total) = task.progress();
            let bar = Rect::from_min_size(pos2(left, y), vec2(width - 24.0, 4.0));
            let filled = cx.effects.points(ui.ctx(), slot, id, done);
            widgets::segments(&painter, p, bar, total, filled);
            y += 14.0;
        }
        foot(
            cx,
            &painter,
            snapshot,
            task,
            pos2(left, y + 11.0),
            width - 24.0,
            moment,
        );
    });
    widgets::focus_ring(ui, &response, 10);
    if response.clicked() {
        cx.push(Action::Open(slot, id));
    }
    if response.secondary_clicked()
        && let Some(pos) = response.interact_pointer_pos()
    {
        let anchor = Rect::from_min_size(pos, vec2(1.0, 1.0));
        cx.open_menu(ui.ctx(), slot, MenuKind::Task(id), anchor);
    }
    height
}

fn foot(
    cx: &Cx<'_>,
    painter: &egui::Painter,
    snapshot: &Snapshot,
    task: &Task,
    left: egui::Pos2,
    width: f32,
    moment: &Moment,
) {
    let p = cx.p;
    let time = snapshot.latest(task.id).map_or(task.updated_at, |e| e.at);
    let time = cx.zone.short(cx.lang, time, moment.now);
    let small = theme::regular(SMALL);
    let time = widgets::line(painter, &time, small.clone(), p.soft, 100.0);
    let room = width - time.size().x - 10.0;
    widgets::put(painter, pos2(left.x + width - time.size().x, left.y), time);
    match task.last_owner() {
        Some(who) => {
            widgets::avatar(painter, p, pos2(left.x + 11.0, left.y), 22.0, snapshot, who);
            let name = snapshot.short_name(who);
            let at = pos2(left.x + 30.0, left.y);
            widgets::put_text(painter, at, &name, theme::regular(BODY), p.ink, room - 30.0);
        }
        None => {
            widgets::put_text(painter, left, cx.tr("app.nobody"), small, p.soft, room);
        }
    }
}
