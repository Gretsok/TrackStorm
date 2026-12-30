//! Le plan du projet, partagé par toutes les IA : on le lit, on l'écrit, et on retrouve ce qu'il
//! disait avant. Une IA ne l'ouvre que si on le lui demande.

use crate::{
    ask::decides,
    feed,
    icons::Icon,
    markdown::{self, Block},
    motion,
    snapshot::Snapshot,
    state::{Action, Cx, ProjectState},
    theme::{self, BODY, SMALL},
    when,
    widgets::{self, Button, Look},
};
use egui::{Id, Key, Rect, ScrollArea, Sense, Ui, pos2, text::LayoutJob, vec2};
use std::sync::Arc;
use trackstorm_core::{Command, Event, EventBody, Seq};
use trackstorm_sound::{Cue, Sound};

const TOOLBAR: f32 = 56.0;
/// Plus large, une ligne de texte se suit mal.
const WIDTH: f32 = 720.0;
const OLD_SHOWN: usize = 10;

/// Le plan qu'on est en train de réécrire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Editing {
    pub slot: u64,
    /// Révision lue en commençant ; `None` : il n'y avait pas de plan.
    pub read: Option<Seq>,
}

pub fn draft_key(slot: u64) -> String {
    format!("plan:{slot}")
}

/// Lire un plan de vingt pages à chaque image se verrait : seul un nouveau texte est relu.
#[derive(Default)]
struct Reader;

impl egui::cache::ComputerMut<&str, Arc<Vec<Block>>> for Reader {
    fn compute(&mut self, text: &str) -> Arc<Vec<Block>> {
        Arc::new(markdown::parse(text))
    }
}

fn read(ui: &Ui, text: &str) -> Arc<Vec<Block>> {
    type Cache = egui::cache::FrameCache<Arc<Vec<Block>>, Reader>;
    ui.memory_mut(|m| m.caches.cache::<Cache>().get(text).clone())
}

pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState) {
    let Some(snapshot) = project.snapshot.clone() else {
        return;
    };
    let slot = project.slot;
    if let Some(editing) = cx.screen.editing_plan.filter(|e| e.slot == slot) {
        return write(ui, cx, &snapshot, editing);
    }
    let old = cx.screen.old_plan.filter(|(of, _)| *of == slot);
    if let Some(version) = old.and_then(|(_, seq)| snapshot.plans().find(|e| e.seq == seq)) {
        return old_version(ui, cx, project, &snapshot, version);
    }
    match &snapshot.project.plan {
        Some(plan) => {
            let now = cx.moment(project).now;
            let who = snapshot.short_name(&plan.by);
            let time = cx.zone.short(cx.lang, plan.at, now);
            let said = cx.tr_with("plan.by", &[("who", &who), ("time", &time)]);
            toolbar(ui, cx, &said, |ui, cx, rect| {
                let edit = Button::new(cx.tr("plan.edit"), Look::Edged).icon(Icon::Pencil);
                let copy = copy_button(cx, rect);
                let right = rect.right();
                let id = Id::unique("plan").with(slot);
                let place = beside(ui, &edit, right, rect);
                if edit.show_at(ui, place, id.with("edit")).clicked() {
                    start_writing(cx, slot, Some(plan.seq), &plan.text);
                }
                let place = beside(ui, &copy, place.left() - 8.0, rect);
                if copy.show_at(ui, place, id.with("copy")).clicked() {
                    copy_prompt(cx, &snapshot);
                }
                place.left()
            });
            page(ui, slot, WIDTH, |ui| {
                let note = cx.tr("plan.on_request");
                widgets::paragraph(ui, note, theme::regular(SMALL), cx.p.soft);
                ui.add_space(14.0);
                markdown::show(ui, &read(ui, &plan.text));
                versions(ui, cx, project, &snapshot);
            });
        }
        None => {
            // Seule, l'invitation se met au milieu de l'écran.
            let alone = old_plans(&snapshot).next().is_none();
            let width = if alone { f32::INFINITY } else { WIDTH };
            page(ui, slot, width, |ui| {
                ui.add_space((ui.available_height() * 0.24).max(20.0));
                empty(ui, cx, &snapshot, slot);
                versions(ui, cx, project, &snapshot);
            });
        }
    }
}

/// Ce qui se fait avec le plan reste en haut quand il défile. `add` rend le bord gauche de ses
/// boutons.
fn toolbar(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    said: &str,
    add: impl FnOnce(&mut Ui, &mut Cx<'_>, Rect) -> f32,
) {
    let whole = ui.available_rect_before_wrap();
    let height = vec2(whole.width(), TOOLBAR);
    let (rect, _) = ui.allocate_exact_size(height, Sense::hover());
    let rect = rect.with_min_x(rect.left() + 18.0);
    let rect = rect.with_max_x((rect.right() - 18.0).min(rect.left() + WIDTH));
    let end = add(ui, cx, rect);
    let left = pos2(rect.left(), rect.center().y);
    let (font, room) = (theme::regular(SMALL), end - left.x - 12.0);
    let right = widgets::put_text(ui.painter(), left, said, font, cx.p.soft, room);
    let place = Rect::from_min_max(
        pos2(left.x, left.y - 10.0),
        pos2(right.max(left.x), left.y + 10.0),
    );
    widgets::spoken(ui, place, Id::unique("plan-said"), said);
}

/// La place d'un bouton dont le bord droit est en `right`.
fn beside(ui: &Ui, button: &Button<'_>, right: f32, row: Rect) -> Rect {
    let width = button.width(ui);
    let corner = pos2(right - width, row.center().y - 16.0);
    Rect::from_min_size(corner, vec2(width, 32.0))
}

fn page(ui: &mut Ui, slot: u64, width: f32, add: impl FnOnce(&mut Ui)) {
    ScrollArea::vertical()
        .id_salt(("plan", slot))
        .auto_shrink(false)
        .content_margin(0.0)
        .show(ui, |ui| {
            let margin = egui::Margin {
                left: 18,
                right: 18,
                top: 0,
                bottom: 40,
            };
            egui::Frame::NONE.inner_margin(margin).show(ui, |ui| {
                ui.set_width(ui.available_width().min(width));
                add(ui);
            });
        });
}

fn copy_button<'a>(cx: &Cx<'_>, row: Rect) -> Button<'a> {
    Button::new(cx.tr("plan.copy"), Look::Plain)
        .icon(Icon::Copy)
        .text_if(row.width() > 460.0)
}

/// La consigne à donner à une IA : c'est elle qui lui ouvre le plan.
fn copy_prompt(cx: &mut Cx<'_>, snapshot: &Snapshot) {
    let key = if snapshot.project.plan.is_some() {
        "plan.prompt_read"
    } else {
        "plan.prompt_write"
    };
    cx.play(Cue::Press);
    let text = cx.tr_with(key, &[("project", &snapshot.project.name)]);
    cx.push(Action::Copy(text));
}

fn empty(ui: &mut Ui, cx: &mut Cx<'_>, snapshot: &Snapshot, slot: u64) {
    let p = cx.p;
    ui.vertical_centered(|ui| {
        ui.set_max_width(440.0);
        let title = cx.tr("plan.none");
        widgets::paragraph(ui, title, theme::semibold(16.0), p.ink);
        ui.add_space(2.0);
        let help = cx.tr("plan.help");
        widgets::paragraph(ui, help, theme::regular(BODY), p.soft);
        ui.add_space(12.0);
        let write = Button::new(cx.tr("plan.write"), Look::Main).big();
        let ask = Button::new(cx.tr("plan.ask"), Look::Edged)
            .icon(Icon::Copy)
            .big();
        let (first, second) = (write.width(ui), ask.width(ui));
        let row = vec2(first + 8.0 + second, 36.0);
        let (rect, _) = ui.allocate_exact_size(row, Sense::hover());
        let id = Id::unique("plan").with(slot);
        let place = Rect::from_min_size(rect.min, vec2(first, 36.0));
        if write.show_at(ui, place, id.with("write")).clicked() {
            start_writing(cx, slot, None, "");
        }
        let corner = pos2(place.right() + 8.0, rect.top());
        let place = Rect::from_min_size(corner, vec2(second, 36.0));
        if ask.show_at(ui, place, id.with("ask")).clicked() {
            copy_prompt(cx, snapshot);
        }
    });
}

// --- Écrire ---

fn field(slot: u64) -> Id {
    Id::unique("plan-text").with(slot)
}

fn start_writing(cx: &mut Cx<'_>, slot: u64, read: Option<Seq>, text: &str) {
    cx.play(Cue::Press);
    *cx.screen.draft(&draft_key(slot)) = text.to_owned();
    cx.screen.editing_plan = Some(Editing { slot, read });
    cx.screen.old_plan = None;
    cx.screen.focus = Some(field(slot));
}

fn write(ui: &mut Ui, cx: &mut Cx<'_>, snapshot: &Snapshot, editing: Editing) {
    let slot = editing.slot;
    let key = draft_key(slot);
    let plan = snapshot.project.plan.as_ref();
    let current = plan.map(|p| p.seq);
    // Une IA l'a réécrit pendant ce temps : enregistrer efface sa version, il faut le savoir.
    let changed = current != editing.read;
    let id = Id::unique("plan").with(slot);
    let steady = motion::is_steady(ui.ctx(), id, id.with(current));
    let keys = ui.memory(|m| m.has_focus(field(slot)))
        && ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.command);
    let mut save = keys && !changed;
    let hint = cx.tr("plan.hint").to_owned();
    toolbar(ui, cx, &hint, |ui, cx, rect| {
        let label = if changed {
            "plan.save_anyway"
        } else {
            "app.save"
        };
        let button = Button::new(cx.tr(label), Look::Main);
        let place = beside(ui, &button, rect.right(), rect);
        save |= decides(&button.show_at(ui, place, id.with("save")), steady);
        let button = Button::new(cx.tr("app.back"), Look::Plain);
        let place = beside(ui, &button, place.left() - 4.0, rect);
        if button.show_at(ui, place, id.with("back")).clicked() {
            cx.play(Cue::Press);
            cx.screen.editing_plan = None;
            cx.screen.drafts.remove(&key);
        }
        place.left()
    });
    if cx.screen.editing_plan.is_none() {
        return;
    }
    let mut text = cx.screen.draft(&key).clone();
    let tall = ui.available_height() - if changed { 90.0 } else { 34.0 };
    page(ui, slot, WIDTH, |ui| {
        if changed {
            let who = plan.map(|p| snapshot.short_name(&p.by));
            let said = match &who {
                Some(who) => cx.tr_with("plan.changed", &[("who", who)]),
                None => cx.tr("plan.gone").to_owned(),
            };
            let frame = egui::Frame::new()
                .fill(cx.p.well)
                .corner_radius(9)
                .inner_margin(egui::Margin::symmetric(13, 10));
            frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                widgets::paragraph(ui, &said, theme::regular(SMALL), cx.p.ink);
            });
            ui.add_space(8.0);
        }
        let name = cx.tr("field.plan");
        let edit = egui::TextEdit::multiline(&mut text)
            .id(field(slot))
            .font(theme::regular(BODY))
            .text_color(cx.p.ink)
            .margin(egui::Margin::symmetric(14, 12))
            .desired_width(f32::INFINITY)
            .min_size(vec2(0.0, tall.max(120.0)));
        let response = ui.add(edit);
        widgets::name_field(ui, &response, name);
    });
    *cx.screen.draft(&key) = text.clone();
    if save {
        cx.push(Action::Do {
            slot,
            commands: vec![Command::WritePlan {
                text: text.trim().to_owned(),
                expected: current,
                reason: String::new(),
            }],
            sound: Some(Sound::new(Cue::Press)),
            draft: Some(key),
        });
    }
}

// --- Versions précédentes ---

/// Ce qui a été écrit avant, du plus récent au plus ancien. Retiré, un plan ne se relit pas.
fn old_plans(snapshot: &Snapshot) -> impl Iterator<Item = &Arc<Event>> {
    let current = snapshot.project.plan.as_ref().map(|p| p.seq);
    let written = |e: &&Arc<Event>| matches!(&e.body, EventBody::PlanWritten { text, .. } if !text.is_empty());
    let old = move |e: &&Arc<Event>| Some(e.seq) != current;
    snapshot.plans().filter(old).filter(written)
}

fn versions(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState, snapshot: &Snapshot) {
    let p = cx.p;
    let slot = project.slot;
    let mut old = old_plans(snapshot).peekable();
    if old.peek().is_none() {
        return;
    }
    ui.add_space(34.0);
    let title = cx.tr("plan.versions");
    widgets::paragraph(ui, title, theme::semibold(BODY), p.ink);
    ui.add_space(6.0);
    let today = cx.zone.day(cx.moment(project).now);
    let limit = OLD_SHOWN + cx.screen.feed_limit;
    for version in old.by_ref().take(limit) {
        let size = vec2(ui.available_width(), 36.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let day = when::day_text(cx.lang, cx.zone.day(version.at), today);
        let time = format!("{day}, {}", cx.zone.clock(version.at));
        let who = snapshot.short_name(&version.by);
        let args = [("who", &*who), ("time", &*time)];
        let name = cx.tr_with("plan.see", &args);
        let id = Id::unique("plan-version").with((slot, version.seq));
        let area = rect.expand2(vec2(8.0, 0.0));
        let response = widgets::area(ui, area, id, &name);
        widgets::hover_fill(ui, &response, 8);
        let y = rect.center().y;
        let center = pos2(rect.left() + 11.0, y);
        widgets::avatar(ui.painter(), p, center, 22.0, snapshot, &version.by);
        let mut x = rect.left() + 31.0;
        for (text, font, ink) in [
            (&*who, theme::medium(BODY), p.ink),
            (&*time, theme::regular(SMALL), p.soft),
            (reason_of(version), theme::regular(SMALL), p.soft),
        ] {
            let room = rect.right() - 24.0 - x;
            x = widgets::put_text(ui.painter(), pos2(x, y), text, font, ink, room) + 10.0;
        }
        let center = pos2(rect.right() - 8.0, y);
        Icon::ChevronRight.paint(ui.painter(), center, 12.0, p.soft, 0.0);
        widgets::focus_ring(ui, &response, 8);
        if response.clicked() {
            cx.play(Cue::Press);
            cx.screen.old_plan = Some((slot, version.seq));
        }
    }
    if old.peek().is_some() {
        feed::more(ui, cx);
    }
}

fn reason_of(event: &Event) -> &str {
    match &event.body {
        EventBody::PlanWritten { reason, .. } => reason,
        _ => "",
    }
}

fn old_version(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    version: &Event,
) {
    let slot = project.slot;
    let EventBody::PlanWritten { text, reason } = &version.body else {
        return;
    };
    let today = cx.zone.day(cx.moment(project).now);
    let day = when::day_text(cx.lang, cx.zone.day(version.at), today);
    let clock = cx.zone.clock(version.at);
    let time = format!("{day}, {clock}");
    // Celle-ci s'enregistre : « hier » ne le resterait pas.
    let day = when::long_day(cx.lang, cx.zone.day(version.at));
    let written = format!("{day}, {clock}");
    let who = snapshot.short_name(&version.by);
    let said = cx.tr_with("plan.old", &[("who", &who), ("time", &time)]);
    let current = snapshot.project.plan.as_ref().map(|p| p.seq);
    let id = Id::unique("plan").with(slot);
    let steady = motion::is_steady(ui.ctx(), id.with("old"), id.with(current));
    toolbar(ui, cx, &said, |ui, cx, rect| {
        let back = Button::new(cx.tr("plan.current"), Look::Main);
        let place = beside(ui, &back, rect.right(), rect);
        if back.show_at(ui, place, id.with("current")).clicked() {
            cx.play(Cue::Press);
            cx.screen.old_plan = None;
        }
        let restore = Button::new(cx.tr("plan.restore"), Look::Plain);
        let place = beside(ui, &restore, place.left() - 4.0, rect);
        let response = restore.show_at(ui, place, id.with("restore"));
        if decides(&response, steady) {
            cx.push(Action::Do {
                slot,
                commands: vec![Command::WritePlan {
                    text: text.clone(),
                    expected: current,
                    reason: cx.tr_with("plan.restored", &[("time", &written)]),
                }],
                sound: Some(Sound::new(Cue::Press)),
                draft: Some(draft_key(slot)),
            });
        }
        place.left()
    });
    page(ui, slot, WIDTH, |ui| {
        if !reason.is_empty() {
            let mut job = LayoutJob::default();
            let soft = |font| egui::TextFormat::simple(font, cx.p.soft);
            let label = format!("{}{}", cx.tr("field.reason"), cx.lang.colon());
            job.append(&label, 0.0, soft(theme::medium(SMALL)));
            job.append(reason, 0.0, soft(theme::regular(SMALL)));
            ui.add(egui::Label::new(job).wrap().selectable(true));
            ui.add_space(14.0);
        }
        markdown::show(ui, &read(ui, text));
    });
}
