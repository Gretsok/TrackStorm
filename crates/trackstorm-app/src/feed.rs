//! Le fil des événements : dans la fiche d'une tâche, et pour tout le projet, jour par jour.

use crate::{
    motion,
    pictures::{Detail, Shown},
    said::said,
    sheet::thumbnail,
    snapshot::Snapshot,
    state::{Action, Cx, ProjectState, Zoom},
    theme::{self, BODY, SMALL},
    when,
    widgets::{self, Button, Look},
};
use egui::{
    Align2, Color32, Id, Rect, ScrollArea, Sense, Stroke, TextFormat, Ui, UiBuilder, pos2,
    text::LayoutJob, vec2,
};
use std::sync::Arc;
use trackstorm_core::{Author, Event, EventBody, Image};
use trackstorm_sound::Cue;

/// Place de l'heure et du rail avant le texte.
const MARGIN: f32 = 84.0;
const PAGE: usize = 60;

/// L'activité du projet, la plus récente en haut.
pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState) {
    let Some(snapshot) = project.snapshot.clone() else {
        return;
    };
    let p = cx.p;
    let slot = project.slot;
    let now = cx.moment(project).now;
    let today = cx.zone.day(now);
    let limit = PAGE + cx.screen.feed_limit;
    ScrollArea::vertical()
        .id_salt(("feed", slot))
        .auto_shrink(false)
        .content_margin(0.0)
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(18, 14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width().min(700.0));
                    let told = snapshot.events.iter().rev();
                    let mut told = told.filter(|e| !snapshot.is_told_later(e)).peekable();
                    let mut day = None;
                    let mut news = has_news(cx, project, &snapshot);
                    for shown in 1..=limit {
                        let Some(event) = told.next() else {
                            break;
                        };
                        let this = cx.zone.day(event.at);
                        if news && event.seq <= project.view.visited {
                            news = false;
                            last_visit(ui, cx);
                        }
                        if day != Some(this) {
                            day = Some(this);
                            ui.add_space(6.0);
                            let text = when::day_text(cx.lang, this, today);
                            widgets::paragraph(ui, &text, theme::semibold(BODY), p.ink);
                            ui.add_space(8.0);
                        }
                        let next = told.peek().map(|e| cx.zone.day(e.at));
                        let last = shown == limit || next != Some(this);
                        row(ui, cx, project, &snapshot, event, last, true);
                    }
                    if told.peek().is_some() {
                        more(ui, cx);
                    }
                });
        });
}

/// D'autres ont-ils fait quelque chose depuis la dernière visite ?
fn has_news(cx: &Cx<'_>, project: &ProjectState, snapshot: &Snapshot) -> bool {
    let visited = project.view.visited;
    let mut new = snapshot.events.iter().rev().take_while(|e| e.seq > visited);
    visited > 0 && new.any(|e| !matches!(&e.by, Author::Human(name) if name == cx.me))
}

/// Un filet entre ce qui est nouveau, au-dessus, et ce qui était déjà là.
fn last_visit(ui: &mut Ui, cx: &Cx<'_>) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    let text = cx.tr("app.last_visit");
    let (font, color) = (theme::medium(SMALL), cx.p.run);
    let end = widgets::put_text(ui.painter(), rect.left_center(), text, font, color, 300.0);
    let line = Stroke::new(1.0, cx.p.run.gamma_multiply(0.45));
    let y = rect.center().y.round() + 0.5;
    ui.painter().hline(end + 10.0..=rect.right(), y, line);
    widgets::spoken(ui, rect, Id::unique("last-visit"), text);
    ui.add_space(10.0);
}

pub fn more(ui: &mut Ui, cx: &mut Cx<'_>) {
    ui.horizontal(|ui| {
        ui.add_space(MARGIN - 10.0);
        if Button::new(cx.tr("app.show_more"), Look::Plain)
            .show(ui)
            .clicked()
        {
            cx.play(Cue::Press);
            cx.screen.feed_limit += PAGE;
        }
    });
}

/// La timeline d'une tâche.
pub fn timeline(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    task: trackstorm_core::TaskId,
) {
    let Some(snapshot) = project.snapshot.clone() else {
        return;
    };
    let limit = PAGE + cx.screen.feed_limit;
    let only = cx.screen.only_shots;
    let kept: Vec<_> = snapshot
        .log(task)
        .filter(|e| !snapshot.is_told_later(e))
        .filter(|e| !only || matches!(&e.body, EventBody::Progress { images, .. } if images.iter().any(|i| !i.removed)))
        .cloned()
        .collect();
    let count = kept.len();
    for (i, event) in kept.iter().take(limit).enumerate() {
        row(ui, cx, project, &snapshot, event, i + 1 == count, false);
    }
    if count > limit {
        more(ui, cx);
    }
}

/// Un événement : l'heure, qui, ce qui a été fait, et ce qui a été écrit.
fn row(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    event: &Arc<Event>,
    last: bool,
    with_task: bool,
) {
    let p = cx.p;
    let id = Id::unique("event").with((project.slot, event.seq, with_task));
    let start = ui.cursor().min;
    let top = motion::glide(ui.ctx(), id, start.y - ui.min_rect().top());
    let dy = top - (start.y - ui.min_rect().top());
    let recent = ui.ctx().cumulative_pass_nr();
    let arriving = arrival(ui, id, recent);
    let width = ui.available_width();
    let inside = Rect::from_min_max(
        pos2(start.x + MARGIN, start.y),
        pos2(start.x + width, f32::INFINITY),
    );
    let transform =
        egui::emath::TSTransform::from_translation(vec2(0.0, dy - 8.0 * (1.0 - arriving)));
    motion::paint_transformed(ui, transform, |ui| {
        let told = ui.scope_builder(UiBuilder::new().max_rect(inside), |ui| {
            ui.set_opacity(arriving);
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.set_width(width - MARGIN);
            content(ui, cx, project, snapshot, event, with_task);
            ui.add_space(18.0);
        });
        let painter = ui.painter();
        let time = cx.zone.clock(event.at);
        let at = pos2(start.x, start.y + 2.0);
        painter.text(at, Align2::LEFT_TOP, time, theme::regular(SMALL), p.soft);
        let center = pos2(start.x + 61.0, start.y + 11.0);
        widgets::avatar(painter, p, center, 22.0, snapshot, &event.by);
        let bottom = told.response.rect.bottom();
        if !last {
            let y = egui::Rangef::new(center.y + 15.0, bottom - 4.0);
            painter.vline(center.x, y, Stroke::new(1.0, p.line));
        }
    });
}

/// Un événement entre en fondu quand le fil était déjà à l'écran ; pas quand on l'ouvre.
fn arrival(ui: &Ui, id: Id, pass: u64) -> f32 {
    let ctx = ui.ctx();
    let known = id.with("known");
    let list = ui.scope_id().with("timeline-seen");
    let open = ctx
        .data(|d| d.get_temp::<u64>(list))
        .is_some_and(|last| last + 2 >= pass);
    let seen = ctx.data(|d| d.get_temp::<bool>(known)).is_some();
    // Lue avant : demander l'heure à egui pendant qu'on tient ses données le bloquerait.
    let now = motion::now(ctx);
    ctx.data_mut(|d| {
        d.insert_temp(list, pass);
        if !seen {
            d.insert_temp(known, true);
            if open {
                d.insert_temp(id.with("born"), now);
            }
        }
    });
    let born = ctx.data(|d| d.get_temp::<f64>(id.with("born")));
    born.map_or(1.0, |at| motion::ease_out(motion::progress(ctx, at, 0.3)))
}

fn content(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    event: &Event,
    with_task: bool,
) {
    let p = cx.p;
    let slot = project.slot;
    let said = said(cx.lang, snapshot, event);
    let mut job = LayoutJob::default();
    let format = |font, color| TextFormat::simple(font, color);
    job.append(
        &snapshot.short_name(&event.by),
        0.0,
        format(theme::semibold(BODY), p.ink),
    );
    job.append(
        &format!(" {}", said.verb),
        0.0,
        format(theme::regular(BODY), p.soft),
    );
    ui.add(egui::Label::new(job).wrap().selectable(true));
    if with_task
        && let Some(task) = event.task.and_then(|id| snapshot.project.task(id))
        && link(ui, p.ink, &task.title).clicked()
    {
        cx.push(Action::Open(slot, task.id));
    }
    if !said.text.is_empty() {
        widgets::paragraph(ui, &said.text, theme::regular(BODY), p.ink);
    }
    for (label, text) in &said.more {
        let mut job = LayoutJob::default();
        job.append(
            &format!("{label}{}", cx.lang.colon()),
            0.0,
            format(theme::medium(SMALL), p.soft),
        );
        job.append(text, 0.0, format(theme::regular(SMALL), p.soft));
        ui.add(egui::Label::new(job).wrap().selectable(true));
    }
    if let EventBody::Progress { images, .. } = &event.body {
        for image in images {
            if image.removed || is_removed(snapshot, event, image) {
                let text = cx.tr("app.image_removed");
                widgets::paragraph(ui, text, theme::regular(SMALL), p.soft);
            } else {
                photo(ui, cx, slot, image);
            }
        }
    }
}

/// Retirée après coup : l'événement d'origine garde sa trace, plus ses octets.
fn is_removed(snapshot: &Snapshot, event: &Event, image: &Image) -> bool {
    let shots = event.task.map_or(&[][..], |task| snapshot.images(task));
    !shots.iter().any(|s| s.image.number == image.number)
}

/// Un titre de tâche qu'on peut suivre.
pub fn link(ui: &mut Ui, ink: Color32, text: &str) -> egui::Response {
    let font = theme::medium(BODY);
    let galley = widgets::line(ui.painter(), text, font, ink, ui.available_width());
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    let id = ui.next_auto_id().with("link");
    ui.skip_ahead_auto_ids(1);
    let response = widgets::area(ui, rect, id, text);
    if response.hovered() {
        let y = rect.bottom() - 0.5;
        ui.painter().hline(rect.x_range(), y, Stroke::new(1.0, ink));
    }
    widgets::put(ui.painter(), rect.left_center(), galley);
    widgets::focus_ring(ui, &response, 4);
    response
}

/// Une capture : son haut, puis en grand d'un clic.
pub fn photo(ui: &mut Ui, cx: &mut Cx<'_>, slot: u64, image: &Image) {
    let p = cx.p;
    ui.add_space(5.0);
    let width = ui.available_width();
    let tall = image.height as f32 / image.width.max(1) as f32;
    let height = (width * tall).clamp(60.0, 190.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let rect = rect.shrink(1.0);
    let id = Id::unique("photo")
        .with((slot, image.number))
        .with(ui.scope_id());
    let name = cx.tr_with("app.enlarge", &[("caption", &image.caption)]);
    let response = widgets::area(ui, rect, id, &name);
    let response = response.on_hover_cursor(egui::CursorIcon::ZoomIn);
    let shown = cx
        .pictures
        .get(ui.ctx(), (slot, image.number, Detail::Card));
    let hover = motion::hover_progress(&response);
    if hover > 0.0 {
        let mut shadow = p.raised();
        shadow.color = shadow.color.gamma_multiply(hover);
        ui.painter().add(shadow.as_shape(rect, 9));
    }
    thumbnail(ui.painter(), p, rect, &shown, 9);
    if matches!(shown, Shown::Missing) {
        let at = pos2(rect.center().x, rect.center().y + 24.0);
        let text = cx.tr("app.image_missing");
        ui.painter().text(
            at,
            Align2::CENTER_CENTER,
            text,
            theme::regular(SMALL),
            p.soft,
        );
    }
    widgets::focus_ring(ui, &response, 9);
    if !image.caption.is_empty() {
        widgets::paragraph(ui, &image.caption, theme::regular(SMALL), p.soft);
    }
    if response.clicked() {
        cx.play(Cue::Open);
        cx.screen.zoom = Some(Zoom {
            slot,
            number: image.number,
            from: rect,
            caption: image.caption.clone(),
        });
    }
}
