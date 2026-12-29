//! La fiche d'une tâche, à droite : ce qu'elle est, ce qu'elle attend, ce qui s'y est passé.

use crate::{
    ask, feed, git,
    icons::{Icon, phase_glyph, priority_bars},
    motion,
    said::{phase_key, priority_key, priority_level, tool_of},
    sheet::{self, due_text},
    snapshot::Snapshot,
    state::{Action, Cx, MenuKind, ProjectState, Prompt},
    theme::{self, BODY, SMALL},
    widgets::{self, Button, Field, Look},
};
use egui::{Id, Rect, Response, ScrollArea, Sense, Ui, pos2, vec2};
use trackstorm_core::{Closer, Command, Phase, Status, Task, TaskId, TaskPatch};
use trackstorm_sound::{Cue, Sound};
use trackstorm_text::Phrases;

pub fn message_field(slot: u64, task: TaskId) -> Id {
    Id::unique("message").with((slot, task))
}

pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState, id: TaskId) {
    let Some(snapshot) = project.snapshot.clone() else {
        return;
    };
    let Some(task) = snapshot.project.task(id) else {
        return;
    };
    let screen = ui.max_rect();
    let base = Id::unique("task-card").with((project.slot, id));
    bar(ui, cx, project, &snapshot, task, screen, base);
    let below = screen.with_min_y(screen.top() + 46.0);
    widgets::within(ui, below, "card-body", |ui| {
        ScrollArea::vertical()
            .id_salt(base)
            .auto_shrink(false)
            .content_margin(0.0)
            .show(ui, |ui| {
                let margin = egui::Margin {
                    left: 20,
                    right: 20,
                    top: 0,
                    bottom: 32,
                };
                egui::Frame::NONE.inner_margin(margin).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // D'une tâche à l'autre, le contenu se pose ; la fiche, elle, ne bouge pas.
                    let t = motion::appearance_progress(ui.ctx(), base, 0.22);
                    ui.set_opacity(0.3 + 0.7 * motion::ease_out(t));
                    body(ui, cx, project, &snapshot, task, base);
                });
            });
    });
}

fn bar(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    task: &Task,
    screen: Rect,
    base: Id,
) {
    let p = cx.p;
    let slot = project.slot;
    let y = screen.top() + 26.0;
    let left = pos2(screen.left() + 20.0, y);
    let reference = snapshot.project.task_ref(task.id);
    let font = theme::regular(SMALL);
    let end = widgets::put_text(ui.painter(), left, &reference, font.clone(), p.soft, 120.0);
    if let Some(parent) = task.parent.and_then(|id| snapshot.project.task(id)) {
        let text = cx.tr_with("app.inside", &[("title", &parent.title)]);
        let room = screen.right() - end - 90.0;
        let galley = widgets::line(ui.painter(), &text, font, p.soft, room);
        let place = Rect::from_min_size(pos2(end + 10.0, y - 10.0), vec2(galley.size().x, 20.0));
        let response = widgets::area(ui, place, base.with("parent"), &text);
        if response.hovered() {
            let line = egui::Stroke::new(1.0, p.soft);
            ui.painter()
                .hline(place.x_range(), place.bottom() - 2.0, line);
        }
        widgets::put(ui.painter(), place.left_center(), galley);
        widgets::focus_ring(ui, &response, 4);
        if response.clicked() {
            cx.push(Action::Open(slot, parent.id));
        }
    }
    let button = |x: f32| Rect::from_center_size(pos2(screen.right() - x, y), vec2(28.0, 28.0));
    let close = cx.tr("app.close_task");
    if widgets::icon_button(ui, button(27.0), base.with("close"), Icon::Close, close).clicked() {
        cx.push(Action::CloseCard);
    }
    let more = cx.tr("app.more");
    let rect = button(57.0);
    if widgets::icon_button(ui, rect, base.with("more"), Icon::More, more).clicked() {
        cx.open_menu(ui.ctx(), slot, MenuKind::Task(task.id), rect);
    }
}

fn body(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    task: &Task,
    base: Id,
) {
    let p = cx.p;
    let slot = project.slot;
    let now = cx.moment(project).now;
    ui.spacing_mut().item_spacing.y = 6.0;

    // --- Titre ---
    if cx.screen.renaming == Some(task.id) && cx.screen.renaming_in_card {
        let size = vec2(ui.available_width(), 36.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        sheet::rename_box(ui, cx, slot, task, rect);
    } else {
        let width = ui.available_width();
        let font = theme::semibold(20.0);
        let galley = ui.painter().layout(task.title.clone(), font, p.ink, width);
        let (rect, _) = ui.allocate_exact_size(vec2(width, galley.size().y), Sense::hover());
        let name = cx.tr_with("app.rename_task", &[("title", &task.title)]);
        let response = widgets::area(ui, rect.expand2(vec2(8.0, 3.0)), base.with("title"), &name);
        let response = response.on_hover_cursor(egui::CursorIcon::Text);
        widgets::hover_fill(ui, &response, 7);
        ui.painter().galley(rect.min, galley, p.ink);
        widgets::focus_ring(ui, &response, 7);
        if response.clicked() {
            sheet::start_renaming(cx, task);
            cx.screen.renaming_in_card = true;
        }
    }
    ui.add_space(6.0);

    // --- Propriétés ---
    properties(ui, cx, project, snapshot, task, base, now);
    ui.add_space(8.0);

    // --- Ce qu'on attend de la personne ---
    let mut expected: Vec<_> = snapshot.project.expected(task, cx.me, now);
    expected.sort_by_key(|i| ask::phase_of(i.expected));
    let shown: Vec<_> = expected
        .iter()
        .map(|i| (i.since, format!("{:?}", i.expected)))
        .collect();
    let place = Id::unique("card asks").with((slot, task.id));
    let steady = motion::is_steady(ui.ctx(), place, Id::unique(shown));
    for item in &expected {
        ask::boxed(ui, p, true, |ui| {
            ask::show(ui, cx, project, snapshot, task, item.expected, steady);
        });
        ui.add_space(6.0);
    }
    let prompt = cx
        .screen
        .prompt
        .filter(|(id, _)| *id == task.id)
        .map(|p| p.1);
    let here = expected.iter().any(|i| {
        use trackstorm_core::Expected::{DoIt, Review};
        matches!(
            (i.expected, prompt),
            (DoIt, Some(Prompt::Finish | Prompt::Release)) | (Review, Some(Prompt::SendBack))
        )
    });
    if let Some(prompt) = prompt
        && !matches!(prompt, Prompt::Answer(_))
        && !here
    {
        ask::boxed(ui, p, true, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ask::prompt_box(ui, cx, slot, task, prompt, true);
        });
        ui.add_space(6.0);
    }
    waits_for_others(ui, cx, snapshot, task);
    if cx.screen.relay == Some(task.id)
        && !expected
            .iter()
            .any(|i| i.expected == trackstorm_core::Expected::Resume)
    {
        ask::boxed(ui, p, true, |ui| ask::relay(ui, cx, snapshot, task));
        ui.add_space(6.0);
    }

    description(ui, cx, project, task, base);
    points(ui, cx, project, snapshot, task, base, now);
    links(ui, cx, project, snapshot, task, now);

    // --- Timeline ---
    ui.add_space(16.0);
    let shots = snapshot.images(task.id).len();
    ui.horizontal(|ui| {
        ui.set_height(32.0);
        ui.label(egui::RichText::new(cx.tr("app.timeline")).font(theme::semibold(BODY)));
        if shots == 0 {
            cx.screen.only_shots = false;
            return;
        }
        let captures = cx.tr_with("app.only_captures", &[("n", &shots.to_string())]);
        let labels = [cx.tr("app.everything"), &captures];
        let width = widgets::segmented_width(ui, &labels);
        ui.add_space((ui.available_width() - width).max(0.0));
        let chosen = usize::from(cx.screen.only_shots);
        let name = cx.tr("app.timeline_filter");
        let id = base.with("only-shots");
        if let Some(i) = widgets::segmented(ui, cx.lang, id, name, &labels, chosen) {
            cx.play(Cue::Press);
            cx.screen.only_shots = i == 1;
        }
    });
    ui.add_space(6.0);
    if task.status.is_open() {
        message(ui, cx, slot, snapshot, task);
        ui.add_space(12.0);
    }
    feed::timeline(ui, cx, project, task.id);
}

/// Une question pour une autre personne n'existe pas ; un prérequis à finir, si : le dire évite de
/// chercher pourquoi rien n'avance.
fn waits_for_others(ui: &mut Ui, cx: &Cx<'_>, snapshot: &Snapshot, task: &Task) {
    let project = &snapshot.project;
    let obstacles = match task.status {
        Status::Todo => project.obstacles_to_start(task),
        Status::InReview => project.obstacles_to_close(task),
        _ => return,
    };
    let phrases = Phrases {
        lang: cx.lang,
        project,
    };
    let of_others = |o: &trackstorm_core::Obstacle| {
        !matches!(
            o,
            trackstorm_core::Obstacle::Question(_)
                | trackstorm_core::Obstacle::CancelledPrerequisite(_)
        )
    };
    let reasons: Vec<_> = obstacles
        .into_iter()
        .filter(of_others)
        .map(|o| phrases.obstacle(o))
        .collect();
    if reasons.is_empty() {
        return;
    }
    let key = if task.status == Status::Todo {
        "app.cannot_start"
    } else {
        "app.cannot_close"
    };
    let text = cx.tr_with(key, &[("reasons", &reasons.join(", "))]);
    let frame = egui::Frame::new()
        .fill(cx.p.well)
        .corner_radius(9)
        .inner_margin(egui::Margin::symmetric(13, 10));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        widgets::paragraph(ui, &text, theme::regular(SMALL), cx.p.ink);
    });
    ui.add_space(6.0);
}

// --- Propriétés ---

struct Property {
    rect: Rect,
    response: Response,
}

fn property(ui: &mut Ui, cx: &Cx<'_>, base: Id, key: &'static str, value: &str) -> Property {
    let label = cx.tr(key);
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
    let font = theme::regular(SMALL);
    let left = pos2(row.left(), row.center().y);
    widgets::put_text(ui.painter(), left, label, font, cx.p.soft, 88.0);
    let rect = row.with_min_x(row.left() + 88.0);
    let name = format!("{label}{}{value}", cx.lang.colon());
    let response = widgets::area(ui, rect, base.with(key), &name);
    widgets::hover_fill(ui, &response, 7);
    widgets::focus_ring(ui, &response, 7);
    Property { rect, response }
}

#[allow(clippy::too_many_arguments)]
fn properties(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    task: &Task,
    base: Id,
    now: i64,
) {
    let p = cx.p;
    let slot = project.slot;
    let regular = theme::regular(BODY);
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut menu = None;

    let phase = snapshot.project.phase(task, now);
    let label = cx.tr(phase_key(phase));
    let row = property(ui, cx, base, "column.phase", label);
    let painter = ui.painter().clone();
    let at = pos2(row.rect.left() + 6.0, row.rect.center().y);
    sheet::pill(
        ui,
        cx,
        &painter,
        at,
        (slot, task.id),
        phase,
        label,
        row.rect.width() - 12.0,
    );
    if row.response.clicked() {
        menu = Some((MenuKind::Phase(task.id), row.rect));
    }

    let who = task.last_owner();
    let value = who.map_or(cx.tr("app.nobody").to_owned(), |w| snapshot.short_name(w));
    let row = property(ui, cx, base, "column.owner", &value);
    let left = pos2(row.rect.left() + 8.0, row.rect.center().y);
    if let Some(who) = who {
        widgets::avatar(
            &painter,
            p,
            pos2(left.x + 11.0, left.y),
            22.0,
            snapshot,
            who,
        );
        let at = pos2(left.x + 30.0, left.y);
        let room = row.rect.width() - 50.0;
        let end = widgets::put_text(&painter, at, &value, regular.clone(), p.ink, room);
        let tool = tool_of(snapshot, who);
        let room = row.rect.right() - end - 14.0;
        let at = pos2(end + 8.0, left.y);
        widgets::put_text(&painter, at, &tool, theme::regular(SMALL), p.soft, room);
    } else {
        widgets::put_text(&painter, left, &value, regular.clone(), p.soft, 200.0);
    }
    if row.response.clicked() {
        menu = Some((MenuKind::Owner(vec![task.id]), row.rect));
    }

    let value = cx.tr(priority_key(task.priority));
    let row = property(ui, cx, base, "column.priority", value);
    let left = pos2(row.rect.left() + 8.0, row.rect.center().y);
    let level = priority_level(task.priority);
    let ink = if level > 2 { p.ink } else { p.soft };
    priority_bars(&painter, pos2(left.x + 7.0, left.y), level, ink, p.track);
    let at = pos2(left.x + 23.0, left.y);
    widgets::put_text(&painter, at, value, regular.clone(), p.ink, 200.0);
    if row.response.clicked() {
        menu = Some((MenuKind::Priority(vec![task.id]), row.rect));
    }

    let today = cx.moment(project).today;
    let late = task.status.is_open() && task.due.as_ref().is_some_and(|d| *d < today);
    let value = match &task.due {
        None => cx.tr("app.nothing").to_owned(),
        Some(due) if late => {
            let day = due_text(cx.lang, due, &today);
            cx.tr_with("app.due_is_late", &[("day", &day)])
        }
        Some(due) => due_text(cx.lang, due, &today),
    };
    let row = property(ui, cx, base, "column.due", &value);
    let left = pos2(row.rect.left() + 8.0, row.rect.center().y);
    let ink = match (&task.due, late) {
        (_, true) => p.late,
        (None, _) => p.soft,
        _ => p.ink,
    };
    let room = row.rect.width() - 16.0;
    widgets::put_text(&painter, left, &value, regular.clone(), ink, room);
    if row.response.clicked() {
        menu = Some((MenuKind::Due(vec![task.id]), row.rect));
    }

    // Une sous-tâche suit le groupe de sa tâche.
    if task.parent.is_none() {
        let group = snapshot.project.group_of(task);
        let value = if group.is_empty() {
            cx.tr("app.nothing")
        } else {
            group
        };
        let row = property(ui, cx, base, "field.group", value);
        let left = pos2(row.rect.left() + 8.0, row.rect.center().y);
        let ink = if group.is_empty() { p.soft } else { p.ink };
        widgets::put_text(&painter, left, value, regular.clone(), ink, room);
        if row.response.clicked() {
            menu = Some((MenuKind::Group(vec![task.id]), row.rect));
        }
    }

    let tags: Vec<_> = task.tags.iter().cloned().collect();
    let value = if tags.is_empty() {
        cx.tr("app.nothing_f").to_owned()
    } else {
        tags.join(", ")
    };
    let row = property(ui, cx, base, "app.tags", &value);
    let mut x = row.rect.left() + 8.0;
    let y = row.rect.center().y;
    if tags.is_empty() {
        widgets::put_text(&painter, pos2(x, y), &value, regular, p.soft, room);
    }
    for tag in &tags {
        let galley = widgets::line(&painter, tag, theme::regular(SMALL), p.ink, 160.0);
        let width = galley.size().x + 16.0;
        if x + width > row.rect.right() - 20.0 {
            widgets::put_text(
                &painter,
                pos2(x, y),
                "…",
                theme::regular(SMALL),
                p.soft,
                20.0,
            );
            break;
        }
        let chip = Rect::from_min_size(pos2(x, y - 11.0), vec2(width, 22.0));
        painter.rect_filled(chip, 6, p.well);
        widgets::put(&painter, pos2(x + 8.0, y), galley);
        x += width + 5.0;
    }
    if row.response.clicked() {
        menu = Some((MenuKind::Tags(task.id), row.rect));
    }

    if snapshot.project.repository().is_some() {
        let name = snapshot.project.branch_of(task);
        let state = project.github.state(name);
        let value = if name.is_empty() {
            cx.tr("app.nothing_f")
        } else {
            name
        };
        let state_text = state.map(|s| format!(", {}", git::state_text(cx.lang, s)));
        let spoken = format!("{value}{}", state_text.unwrap_or_default());
        let row = property(ui, cx, base, "column.branch", &spoken);
        let right = pos2(row.rect.right() - 8.0, row.rect.center().y);
        let connect = !name.is_empty() && project.github.to_connect().is_some();
        let mut kept = git::paint_pull(&painter, p, right, state);
        if connect {
            kept = 24.0;
        }
        let left = pos2(row.rect.left() + 8.0, right.y);
        let ink = if name.is_empty() {
            p.soft
        } else {
            git::name_ink(p, task, state)
        };
        let room = right.x - left.x - kept - 8.0;
        let font = theme::regular(BODY);
        widgets::put_text(&painter, left, value, font, ink, room);
        if connect {
            let right = pos2(row.rect.right() - 2.0, right.y);
            let name = cx.tr("git.connect");
            git::connect_icon(ui, cx, slot, right, base.with("connect"), name);
        }
        if row.response.clicked() {
            menu = Some((MenuKind::Branch(task.id), row.rect));
        }
    }
    if let Some((kind, rect)) = menu {
        cx.open_menu(ui.ctx(), slot, kind, rect);
    }
    ui.spacing_mut().item_spacing.y = 6.0;
}

// --- Description ---

fn heading(ui: &mut Ui, cx: &Cx<'_>, key: &'static str) {
    ui.add_space(10.0);
    let text = egui::RichText::new(cx.tr(key))
        .font(theme::semibold(BODY))
        .color(cx.p.ink);
    ui.label(text);
}

fn description(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState, task: &Task, base: Id) {
    let p = cx.p;
    let slot = project.slot;
    let key = format!("description:{slot}:{}", task.id);
    let field = base.with("description");
    if cx.screen.editing_description != Some(task.id) {
        if task.description.is_empty() {
            let label = cx.tr("app.add_description");
            if Button::new(label, Look::Plain)
                .icon(Icon::Plus)
                .show(ui)
                .clicked()
            {
                cx.play(Cue::Press);
                cx.screen.editing_description = Some(task.id);
                cx.screen.focus = Some(field);
            }
            return;
        }
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            let text = egui::RichText::new(cx.tr("field.description"));
            ui.label(text.font(theme::semibold(BODY)).color(p.ink));
            let (rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
            let name = cx.tr("app.edit_description");
            if widgets::icon_button(ui, rect, base.with("edit"), Icon::Pencil, name).clicked() {
                cx.play(Cue::Press);
                *cx.screen.draft(&key) = task.description.clone();
                cx.screen.editing_description = Some(task.id);
                cx.screen.focus = Some(field);
            }
        });
        widgets::paragraph(ui, &task.description, theme::regular(BODY), p.ink);
        return;
    }
    heading(ui, cx, "field.description");
    let mut text = cx.screen.draft(&key).clone();
    let edit = egui::TextEdit::multiline(&mut text)
        .id(field)
        .font(theme::regular(BODY))
        .text_color(p.ink)
        .margin(egui::Margin::symmetric(11, 9))
        .desired_rows(4)
        .desired_width(f32::INFINITY);
    let response = ui.add(edit);
    widgets::name_field(ui, &response, cx.tr("field.description"));
    let save_keys = response.has_focus()
        && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command);
    *cx.screen.draft(&key) = text.clone();
    ui.horizontal(|ui| {
        let save = Button::new(cx.tr("app.save"), Look::Main)
            .show(ui)
            .clicked();
        if save || save_keys {
            let patch = TaskPatch {
                description: Some(text.trim().to_owned()),
                ..TaskPatch::default()
            };
            cx.push(Action::Do {
                slot,
                commands: vec![sheet::update(task, patch)],
                sound: Some(Sound::new(Cue::Press)),
                draft: Some(key.clone()),
            });
        }
        if Button::new(cx.tr("app.back"), Look::Plain)
            .show(ui)
            .clicked()
        {
            cx.play(Cue::Press);
            cx.screen.editing_description = None;
            cx.screen.drafts.remove(&key);
        }
    });
}

// --- Points à vérifier ---

#[allow(clippy::too_many_arguments)]
fn points(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    task: &Task,
    base: Id,
    now: i64,
) {
    let p = cx.p;
    let slot = project.slot;
    let (done, total) = task.progress();
    let review = snapshot.project.phase(task, now) == Phase::Review;
    let open = cx.screen.unfolded.unwrap_or(review || total == 0);
    ui.add_space(6.0);
    let size = vec2(ui.available_width() + 16.0, 36.0);
    let (row, _) = ui.allocate_exact_size(vec2(size.x - 16.0, size.y), Sense::hover());
    let row = row.expand2(vec2(8.0, 0.0));
    let args = [("done", &*done.to_string()), ("total", &*total.to_string())];
    let text = if total == 0 {
        cx.tr("app.no_points").to_owned()
    } else {
        cx.tr_with("app.points_done", &args)
    };
    let response = widgets::area(ui, row, base.with("points"), &text);
    widgets::hover_fill(ui, &response, 8);
    let left = pos2(row.left() + 8.0, row.center().y);
    let end = widgets::put_text(ui.painter(), left, &text, theme::medium(BODY), p.ink, 260.0);
    let bar = Rect::from_min_max(
        pos2(end + 12.0, row.center().y - 2.0),
        pos2(row.right() - 34.0, row.center().y + 2.0),
    );
    if bar.width() > 20.0 {
        let filled = cx.effects.points(ui.ctx(), slot, task.id, done);
        widgets::segments(ui.painter(), p, bar, total, filled);
    }
    let turn = motion::toggle_progress(ui.ctx(), base.with("points-turn"), open, 0.18);
    let center = pos2(row.right() - 15.0, row.center().y);
    Icon::ChevronDown.paint(
        ui.painter(),
        center,
        14.0,
        p.soft,
        turn * std::f32::consts::PI,
    );
    widgets::focus_ring(ui, &response, 8);
    if response.clicked() {
        cx.play(Cue::Press);
        cx.screen.unfolded = Some(!open);
    }
    if !open {
        return;
    }
    for criterion in &task.criteria {
        let start = ui.cursor().min;
        let inside = Rect::from_min_max(
            pos2(start.x + 25.0, start.y + 1.0),
            pos2(start.x + ui.available_width(), f32::INFINITY),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(inside), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.set_width(inside.width());
            widgets::paragraph(ui, &criterion.text, theme::regular(BODY), p.ink);
            let Some(evidence) = &criterion.evidence else {
                return;
            };
            let small = theme::regular(SMALL);
            widgets::paragraph(ui, &evidence.observed, small.clone(), p.soft);
            if !evidence.limits.is_empty() {
                let text = cx.tr_with("app.not_shown", &[("text", &evidence.limits)]);
                widgets::paragraph(ui, &text, small.clone(), p.soft);
            }
            if !evidence.link.is_empty() {
                widgets::paragraph(ui, &evidence.link, small, p.run);
            }
        });
        let center = pos2(start.x + 8.0, start.y + 11.0);
        let phase = if criterion.evidence.is_some() {
            Phase::Done
        } else {
            Phase::Todo
        };
        let ink = if criterion.evidence.is_some() {
            p.done
        } else {
            p.off
        };
        phase_glyph(ui.painter(), center, phase, ink, p.card, 1.0, 1.0);
        ui.add_space(3.0);
    }
    if done > 0 {
        // TrackStorm ne vérifie rien lui-même : il faut que cela se lise.
        let text = cx.tr("app.declared_only");
        widgets::paragraph(ui, text, theme::regular(12.0), p.soft);
    }
    if task.status.is_open() {
        add_point(ui, cx, slot, task, base);
    }
}

fn add_point(ui: &mut Ui, cx: &mut Cx<'_>, slot: u64, task: &Task, base: Id) {
    let key = format!("point:{slot}:{}", task.id);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
    let mut text = cx.screen.draft(&key).clone();
    let name = cx.tr("app.add_point");
    let center = pos2(rect.left() + 8.0, rect.center().y);
    Icon::Plus.paint(ui.painter(), center, 12.0, cx.p.soft, 0.0);
    let field = Field {
        id: base.with("add-point"),
        name,
        hint: name,
        framed: false,
        icon: None,
        right: 0.0,
    };
    let (_, entered) = field.show(ui, rect.with_min_x(rect.left() + 14.0), &mut text);
    let point = text.trim().to_owned();
    *cx.screen.draft(&key) = text;
    if entered && !point.is_empty() {
        let patch = TaskPatch {
            add_criteria: vec![point],
            ..TaskPatch::default()
        };
        cx.push(Action::Do {
            slot,
            commands: vec![sheet::update(task, patch)],
            sound: Some(Sound::new(Cue::Create)),
            draft: Some(key),
        });
        cx.screen.focus = Some(base.with("add-point"));
    }
}

// --- Tâches liées ---

fn links(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    task: &Task,
    now: i64,
) {
    let all = &snapshot.project;
    let mut children: Vec<_> = all.children(task.id).collect();
    children.sort_by_key(|t| t.number);
    let requires: Vec<_> = task
        .requires
        .iter()
        .filter_map(|id| all.task(*id))
        .collect();
    let dependents: Vec<_> = all.dependents(task.id).collect();
    let related: Vec<_> = task.related.iter().filter_map(|id| all.task(*id)).collect();
    for (key, tasks) in [
        ("field.children", children),
        ("app.waits_for", requires),
        ("app.awaited_by", dependents),
        ("field.related", related),
    ] {
        if tasks.is_empty() {
            continue;
        }
        heading(ui, cx, key);
        ui.spacing_mut().item_spacing.y = 0.0;
        for other in tasks {
            linked(ui, cx, project.slot, snapshot, other, now, key);
        }
        ui.spacing_mut().item_spacing.y = 6.0;
    }
}

fn linked(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    slot: u64,
    snapshot: &Snapshot,
    task: &Task,
    now: i64,
    list: &str,
) {
    let p = cx.p;
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
    let row = row.expand2(vec2(8.0, 0.0));
    let phase = snapshot.project.phase(task, now);
    let state = cx.tr(phase_key(phase));
    let name = format!("{}{}{state}", task.title, cx.lang.colon());
    let id = Id::unique("linked").with((slot, task.id, list));
    let response = widgets::area(ui, row, id, &name);
    widgets::hover_fill(ui, &response, 7);
    let painter = ui.painter();
    let y = row.center().y;
    let center = pos2(row.left() + 16.0, y);
    phase_glyph(painter, center, phase, p.glyph(phase), p.card, 1.0, 1.0);
    let small = theme::regular(SMALL);
    let state = widgets::line(painter, state, small, p.soft, 120.0);
    let right = row.right() - 8.0 - state.size().x;
    let at = pos2(row.left() + 33.0, y);
    let room = right - at.x - 10.0;
    widgets::put(painter, pos2(right, y), state);
    let ink = if task.status.is_open() { p.ink } else { p.soft };
    widgets::put_text(painter, at, &task.title, theme::regular(BODY), ink, room);
    widgets::focus_ring(ui, &response, 7);
    if response.clicked() {
        cx.push(Action::Open(slot, task.id));
    }
}

// --- Écrire à l'agent ---

fn message(ui: &mut Ui, cx: &mut Cx<'_>, slot: u64, snapshot: &Snapshot, task: &Task) {
    let key = format!("message:{slot}:{}", task.id);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let mut text = cx.screen.draft(&key).clone();
    let owner = task.owner().map(|p| snapshot.short_name(&p.who));
    let hint = match owner {
        Some(who)
            if !matches!(
                task.owner().map(|p| &p.who),
                Some(trackstorm_core::Author::Human(_))
            ) =>
        {
            cx.tr_with("app.write_to", &[("who", &who)])
        }
        _ => cx.tr("app.write_note").to_owned(),
    };
    let id = message_field(slot, task.id);
    let field = Field {
        id,
        name: &hint,
        hint: &hint,
        framed: true,
        icon: None,
        right: 32.0,
    };
    let (_, entered) = field.show(ui, rect, &mut text);
    let center = pos2(rect.right() - 20.0, rect.center().y);
    let button = Rect::from_center_size(center, vec2(26.0, 26.0));
    let send = widgets::icon_button(ui, button, id.with("send"), Icon::Send, cx.tr("app.send"));
    let written = text.trim().to_owned();
    *cx.screen.draft(&key) = text;
    if (entered || send.clicked()) && !written.is_empty() {
        cx.push(Action::Do {
            slot,
            commands: vec![Command::Message {
                task: task.id,
                text: written,
            }],
            sound: Some(Sound::new(Cue::Send)),
            draft: Some(key),
        });
        cx.screen.focus = Some(id);
    }
}

/// Qui clôt cette tâche, dit en clair dans le menu de la tâche.
pub fn closer_key(closer: Closer) -> &'static str {
    match closer {
        Closer::Human => "app.closed_by_you",
        Closer::Agent => "app.closed_by_agent",
    }
}
