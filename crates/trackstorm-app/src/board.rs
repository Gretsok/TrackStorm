//! Le Kanban : quatre colonnes, de « à faire » à « terminé ». Glisser une carte fait un geste de son
//! menu, jamais un état choisi librement : seules les colonnes où un geste mène s'éclairent.

use crate::{
    effects::Effect,
    git,
    icons::{Icon, phase_glyph},
    menus, motion,
    pictures::Detail,
    rows::{self, Lane, Moment},
    said::phase_key,
    sheet::{self, thumbnail},
    snapshot::Snapshot,
    state::{Action, Cx, Held, MenuKind, ProjectState},
    theme::{self, BODY, SMALL},
    widgets,
    worker::Slot,
};
use egui::{
    Galley, Id, LayerId, Order, Rect, ScrollArea, Sense, Ui, UiBuilder, pos2, text::LayoutJob, vec2,
};
use std::sync::Arc;
use trackstorm_core::{Phase, Task, TaskId};
use trackstorm_git::BranchState;
use trackstorm_sound::Cue;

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
            let goal = goals(ui, cx, project, &snapshot, origin, width, &moment);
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
            release(ui, cx, project, &snapshot, goal);
        });
}

/// Pendant qu'on tient une carte, éclaire les colonnes où elle peut aller ; rend celle qui est sous
/// la souris.
fn goals(
    ui: &Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    origin: egui::Pos2,
    width: f32,
    moment: &Moment,
) -> Option<Lane> {
    let held = cx.screen.held.as_mut()?;
    if let Some(at) = ui.ctx().pointer_latest_pos() {
        held.at = at;
    }
    let at = held.at;
    let task = snapshot.project.task(held.task)?;
    let home = snapshot.project.phase(task, moment.now);
    let steps = menus::steps(cx, project, snapshot, task);
    let view = ui.clip_rect();
    let mut goal = None;
    for (i, lane) in Lane::ALL.into_iter().enumerate() {
        if lane.holds(home) || !steps.iter().any(|step| lane.holds(step.to)) {
            continue;
        }
        let left = origin.x + i as f32 * (width + GAP);
        let place = Rect::from_min_max(
            pos2(left - 6.0, view.top() + 4.0),
            pos2(left + width + 6.0, view.bottom() - 6.0),
        );
        let over = place.contains(at);
        if over {
            goal = Some(lane);
        }
        let t = motion::toggle_progress(
            ui.ctx(),
            Id::unique("goal").with(i),
            over,
            motion::QUICK_DURATION,
        );
        let painter = ui.painter();
        painter.rect_filled(place, 12, cx.p.well);
        painter.rect_filled(place, 12, cx.p.run_soft.gamma_multiply(t));
        let edge = egui::Stroke::new(1.5, cx.p.run.gamma_multiply(t));
        painter.rect_stroke(place, 12, edge, egui::StrokeKind::Inside);
    }
    goal
}

/// La carte est lâchée : fait le geste, ou demande lequel quand il y en a plusieurs.
fn release(
    ui: &Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    goal: Option<Lane>,
) {
    let Some(held) = cx.screen.held else {
        return;
    };
    let ctx = ui.ctx();
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        cx.screen.held = None;
        ctx.stop_dragging();
        return;
    }
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    if ctx.input(|i| i.pointer.any_down()) {
        return;
    }
    cx.screen.held = None;
    let (Some(lane), Some(task)) = (goal, snapshot.project.task(held.task)) else {
        return;
    };
    let mut steps = menus::steps(cx, project, snapshot, task);
    steps.retain(|step| lane.holds(step.to));
    if let [step] = steps[..] {
        step.take(cx, project.slot, task);
    } else {
        let anchor = Rect::from_min_size(held.at, vec2(1.0, 1.0));
        let menu = MenuKind::Move(held.task, lane);
        cx.open_menu(ctx, project.slot, menu, anchor);
    }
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
    let face = Face::new(ui, cx, project, snapshot, task, width, moment);
    let height = face.height;
    let base = Id::unique("card").with((slot, id));
    let real = Rect::from_min_size(at, vec2(width, height));
    // Rapporté au tableau : un défilement ne fait pas glisser les cartes.
    let corner = ui.min_rect().min.to_vec2();
    let response = widgets::area(ui, real, base.with("open"), &task.title).interact(Sense::drag());
    if response.drag_started_by(egui::PointerButton::Primary)
        && let Some(press) = ui.input(|i| i.pointer.press_origin())
    {
        cx.screen.held = Some(Held {
            task: id,
            grip: press - real.min,
            at: response.interact_pointer_pos().unwrap_or(press),
        });
        cx.play(Cue::Press);
    }
    if let Some(held) = cx.screen.held.filter(|held| held.task == id) {
        // Elle suit la souris par-dessus tout, et laisse sa place en creux.
        let shown = Rect::from_min_size(held.at - held.grip, real.size());
        motion::place_rect(ui.ctx(), base, shown.translate(-corner));
        ui.painter().rect_filled(real, 10, p.well);
        let above = LayerId::new(Order::Tooltip, base);
        ui.scope_builder(UiBuilder::new().layer_id(above), |ui| {
            ui.set_clip_rect(ui.ctx().content_rect());
            let transform = motion::scaled_about(held.at, 1.02);
            motion::paint_transformed(ui, transform, |ui| face.paint(ui, cx, shown, 1.0));
        });
        return height;
    }
    let shown = motion::glide_rect(ui.ctx(), base, real.translate(-corner)).translate(corner);
    let shown = Rect::from_min_size(shown.min, real.size());
    let clip = ui.clip_rect();
    if !clip.intersects(real) && !clip.intersects(shown) {
        return height;
    }
    let hover = motion::hover_progress(&response);
    let down = response.is_pointer_button_down_on();
    let scale = motion::press_scale(ui.ctx(), base, down);
    let transform = motion::scaled_about(shown.center(), 1.0 - (1.0 - scale) * 0.4);
    motion::paint_transformed(ui, transform, |ui| face.paint(ui, cx, shown, hover));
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

/// Ce que montre une carte, mesuré une fois et peint où il faut.
struct Face<'a> {
    slot: Slot,
    snapshot: &'a Snapshot,
    task: &'a Task,
    moment: &'a Moment,
    phase: Phase,
    title: Arc<Galley>,
    /// Numéro de la capture montrée.
    shot: Option<i64>,
    /// L'état se dit quand il attend quelqu'un ; ailleurs, la colonne suffit.
    asks: bool,
    points: bool,
    /// Sa branche, si le projet a un dépôt, et où elle en est.
    branch: Option<(&'a str, Option<&'a BranchState>)>,
    height: f32,
}

impl<'a> Face<'a> {
    fn new(
        ui: &Ui,
        cx: &Cx<'_>,
        project: &'a ProjectState,
        snapshot: &'a Snapshot,
        task: &'a Task,
        width: f32,
        moment: &'a Moment,
    ) -> Self {
        let phase = snapshot.project.phase(task, moment.now);
        let open = phase != Phase::Done;
        let ink = if open { cx.p.ink } else { cx.p.soft };
        let mut job = LayoutJob::simple(task.title.clone(), theme::medium(BODY), ink, width - 24.0);
        job.wrap.max_rows = 3;
        let title = ui.painter().layout_job(job);
        let shot = snapshot.images(task.id).last().filter(|_| open);
        let shot = shot.map(|shot| shot.image.number);
        let asks = phase.is_waiting();
        let points = open && !task.criteria.is_empty();
        let branch = Some(snapshot.project.branch_of(task));
        let branch = branch.filter(|b| !b.is_empty() && snapshot.project.repository().is_some());
        let branch = branch.map(|name| (name, project.github.state(name)));
        let part = |shown, height| if shown { height } else { 0.0 };
        let height = 12.0
            + part(shot.is_some(), 102.0)
            + title.size().y
            + 10.0
            + part(branch.is_some(), 25.0)
            + part(asks, 34.0)
            + part(points, 14.0)
            + 22.0
            + 12.0;
        Self {
            slot: project.slot,
            snapshot,
            task,
            moment,
            phase,
            title,
            shot,
            asks,
            points,
            branch,
            height,
        }
    }

    /// `raised` va de 0, posée, à 1, soulevée.
    fn paint(&self, ui: &mut Ui, cx: &mut Cx<'_>, shown: Rect, raised: f32) {
        let p = cx.p;
        let (slot, id, width) = (self.slot, self.task.id, shown.width());
        let painter = ui.painter().clone();
        let mut shadow = p.raised();
        shadow.color = shadow.color.gamma_multiply(raised);
        painter.add(shadow.as_shape(shown, 10));
        widgets::lifted(&painter, p, shown, 10, p.lift);
        if let Some(t) = cx.effects.progress(ui.ctx(), slot, id, Effect::News) {
            let glow = p.run.gamma_multiply(0.14 * (1.0 - t).powi(2));
            painter.rect_filled(shown, 10.0, glow);
        }
        let left = shown.left() + 12.0;
        let mut y = shown.top() + 12.0;
        if let Some(number) = self.shot {
            let picture = cx.pictures.get(ui.ctx(), (slot, number, Detail::Card));
            let frame = Rect::from_min_size(pos2(left, y), vec2(width - 24.0, 92.0));
            thumbnail(&painter, p, frame, &picture, 6);
            y += 102.0;
        }
        painter.galley(pos2(left, y), self.title.clone(), p.ink);
        y += self.title.size().y + 10.0;
        if let Some((name, state)) = self.branch {
            let middle = y + 7.0;
            Icon::Branch.paint(&painter, pos2(left + 6.0, middle), 13.0, p.soft, 0.0);
            let right = pos2(left + width - 24.0, middle);
            let kept = git::paint_pull(&painter, p, right, state);
            let at = pos2(left + 18.0, middle);
            let font = theme::regular(SMALL);
            let room = width - 24.0 - 18.0 - kept - 6.0;
            widgets::put_text(&painter, at, name, font, p.soft, room);
            y += 25.0;
        }
        if self.asks {
            let label = cx.tr(phase_key(self.phase));
            let at = pos2(left - 2.0, y + 12.0);
            let room = width - 20.0;
            sheet::pill(ui, cx, &painter, at, (slot, id), self.phase, label, room);
            y += 34.0;
        }
        if self.points {
            let (done, total) = self.task.progress();
            let bar = Rect::from_min_size(pos2(left, y), vec2(width - 24.0, 4.0));
            let filled = cx.effects.points(ui.ctx(), slot, id, done);
            widgets::segments(&painter, p, bar, total, filled);
            y += 14.0;
        }
        let at = pos2(left, y + 11.0);
        let room = width - 24.0;
        foot(
            cx,
            &painter,
            self.snapshot,
            self.task,
            at,
            room,
            self.moment,
        );
    }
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
