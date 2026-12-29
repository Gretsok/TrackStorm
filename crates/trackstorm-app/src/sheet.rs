//! La feuille : une ligne par tâche, une cellule par information, comme dans un tableur. Seules les
//! lignes visibles sont dessinées ; l'en-tête et la colonne du nom restent en place.

use crate::{
    effects::Effect,
    git,
    icons::{Icon, phase_glyph, priority_bars},
    motion,
    pictures::{Detail, Shown},
    rows::{self, BandKind, Column, Moment, Row, View},
    said::{news_line, phase_key, priority_key, priority_level},
    snapshot::Snapshot,
    state::{Action, Cx, MenuKind, ProjectState},
    theme::{self, BODY, SMALL},
    when,
    widgets::{self, Button, Field, Look},
};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, EventFilter, Id, Key, Painter, Pos2, Rect, Response,
    Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, pos2, vec2,
};
use std::{collections::HashMap, rc::Rc, sync::Arc};
use trackstorm_core::{Actor, Command, Millis, Phase, Presence, Task, TaskId, TaskPatch};
use trackstorm_i18n::Lang;
use trackstorm_sound::Cue;

const HEAD: f32 = 32.0;
const ROW: f32 = 40.0;
const BAND: f32 = 46.0;
/// Air au-dessus d'une bande, sauf la première.
const GAP: f32 = 12.0;
const TICK: f32 = 44.0;
const PLUS: f32 = 36.0;
/// Décalage du nom : place du chevron, puis celle d'une sous-tâche.
const INDENT: f32 = 26.0;
const BIRTH: f32 = 0.24;

pub fn column_key(column: Column) -> &'static str {
    match column {
        Column::Title => "column.title",
        Column::Phase => "column.phase",
        Column::Owner => "column.owner",
        Column::Branch => "column.branch",
        Column::News => "column.news",
        Column::Priority => "column.priority",
        Column::Progress => "column.progress",
        Column::Images => "column.images",
        Column::Due => "column.due",
        Column::Reference => "column.reference",
    }
}

/// Largeur d'origine : son nom et ses états s'y lisent en entier, dans toutes les langues.
fn usual_width(painter: &egui::Painter, lang: Lang, column: Column) -> f32 {
    let font = theme::regular(SMALL);
    let label = lang.tr(column_key(column));
    let title = widgets::line(painter, label, font, egui::Color32::WHITE, 300.0);
    let content = match column {
        Column::Title => 270.0,
        Column::Phase => {
            let widths = Phase::ALL.map(|s| widgets::pill_width(painter, lang.tr(phase_key(s))));
            widths.into_iter().fold(100.0, f32::max) + 22.0
        }
        Column::Owner => 118.0,
        Column::Branch => 176.0,
        // Celle-ci prend ce que les autres laissent.
        Column::News => 200.0,
        Column::Priority => 106.0,
        Column::Progress => 118.0,
        Column::Images => 96.0,
        Column::Due => 102.0,
        Column::Reference => 90.0,
    };
    content.max(title.size().x + 34.0)
}

fn row_height(row: &Row, first: bool) -> f32 {
    match row {
        Row::Band { .. } if !first => BAND + GAP,
        Row::Band { .. } => BAND,
        Row::Task { .. } | Row::Add(_) => ROW,
    }
}

/// Ce qui suit une ligne d'une image à l'autre, où qu'elle soit.
fn row_key(row: &Row) -> String {
    match row {
        Row::Band { kind, .. } => format!("b{}", kind.key()),
        Row::Task { id, .. } => format!("t{id}"),
        Row::Add(kind) => format!("a{}", kind.key()),
    }
}

/// Refait les lignes si quelque chose a changé.
pub fn refresh(project: &mut ProjectState, moment: &Moment, time: f64) {
    let Some(snapshot) = &project.snapshot else {
        return;
    };
    let version = Arc::as_ptr(snapshot) as usize;
    let text = project.view.filter.text.clone();
    // La présence d'un agent change l'état d'une tâche sans rien écrire dans le journal.
    let key = (version, project.view.clone(), text, moment.now / 10_000);
    let cache = &mut project.sheet;
    if cache.key.as_ref() == Some(&key) {
        return;
    }
    let rows = rows::sheet(snapshot, &project.view, moment);
    let mut tops = Vec::with_capacity(rows.len() + 1);
    let mut y = 0.0;
    for (i, row) in rows.iter().enumerate() {
        tops.push(y);
        y += row_height(row, i == 0);
    }
    tops.push(y);
    let known: HashMap<String, ()> = cache.rows.iter().map(|r| (row_key(r), ())).collect();
    let mut born = HashMap::new();
    // Au premier affichage, tout est nouveau : rien n'a besoin d'arriver.
    if cache.key.is_some() {
        let mut fresh = rows.iter().map(row_key).filter(|k| !known.contains_key(k));
        born = fresh.by_ref().take(200).map(|k| (k, time)).collect();
        if fresh.next().is_some() {
            born.clear();
        }
    }
    cache.key = Some(key);
    cache.rows = Rc::new(rows);
    cache.tops = Rc::new(tops);
    cache.born = Rc::new(born);
}

/// Le nom d'une bande.
pub fn band_name(lang: Lang, snapshot: &Snapshot, kind: &BandKind) -> String {
    match kind {
        BandKind::Group(name) if name.is_empty() => lang.tr("app.no_group").to_owned(),
        BandKind::Group(name) => name.clone(),
        BandKind::Phase(phase) => lang.tr(phase_key(*phase)).to_owned(),
        BandKind::Owner(None) => lang.tr("app.nobody").to_owned(),
        BandKind::Owner(Some(who)) => snapshot.short_name(who),
    }
}

/// Une tâche en cours dont l'agent est là.
pub fn is_live(snapshot: &Snapshot, task: &Task, now: Millis) -> bool {
    let project = &snapshot.project;
    let agent = task
        .owner()
        .is_some_and(|p| matches!(p.who, trackstorm_core::Author::Agent(_)));
    agent
        && project.phase(task, now) == Phase::InProgress
        && project.owner_presence(task, now) == Some(Presence::Active)
}

#[derive(Clone, Copy)]
struct Place {
    column: Column,
    left: f32,
    width: f32,
}

struct Sheet<'a, 'b> {
    cx: &'a mut Cx<'b>,
    project: &'a ProjectState,
    snapshot: &'a Snapshot,
    moment: Moment,
    places: Vec<Place>,
    name: f32,
    base: Id,
    /// La cellule où les flèches mènent.
    go_to: Option<(TaskId, Column)>,
}

pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState) {
    let Some(snapshot) = project.snapshot.clone() else {
        return;
    };
    let screen = ui.max_rect();
    let moment = cx.moment(project);
    let view = &project.view;
    let (rows, tops) = (project.sheet.rows.clone(), project.sheet.tops.clone());
    if rows.is_empty() {
        return empty(ui, cx, project);
    }
    let width = |c: Column| {
        let chosen = view.widths.get(&c).map(|w| f32::from(*w));
        chosen.unwrap_or_else(|| usual_width(ui.painter(), cx.lang, c))
    };
    let mut name = width(Column::Title);
    if !view.widths.contains_key(&Column::Title) {
        name = name.min((screen.width() * 0.42).max(180.0));
    }
    let shown: Vec<_> = Column::of(&snapshot.project)
        .filter(|c| !view.hidden.contains(c))
        .collect();
    let fixed: f32 = shown.iter().map(|c| width(*c)).sum();
    let spare = (screen.width() - TICK - name - fixed - PLUS).max(0.0);
    let mut left = TICK + name;
    let places = shown
        .into_iter()
        .map(|column| {
            // La dernière nouvelle prend la place qui reste, tant qu'on n'a pas choisi sa largeur.
            let grows = column == Column::News && !view.widths.contains_key(&column);
            let place = Place {
                column,
                left,
                width: (width(column) + if grows { spare } else { 0.0 }).floor(),
            };
            left += place.width;
            place
        })
        .collect();
    let height = HEAD + tops.last().copied().unwrap_or(0.0) + 70.0;
    let content = vec2(
        (left + PLUS).max(screen.width()),
        height.max(screen.height()),
    );
    let mut sheet = Sheet {
        base: Id::unique("sheet").with(project.slot),
        snapshot: &snapshot,
        go_to: None,
        moment,
        places,
        name,
        project,
        cx,
    };
    ScrollArea::both()
        .id_salt(("sheet", project.slot))
        .auto_shrink(false)
        .content_margin(0.0)
        .show_viewport(ui, |ui, view| {
            ui.set_min_size(content);
            sheet.draw(ui, view, &rows, &tops);
        });
    sheet.bulk(ui, screen);
}

impl Sheet<'_, '_> {
    fn draw(&mut self, ui: &mut Ui, view: Rect, rows: &[Row], tops: &[f32]) {
        let origin = ui.max_rect().min;
        let screen = Rect::from_min_size(origin + view.min.to_vec2(), view.size());
        let split = screen.left() + TICK + self.name;
        let body = screen.top() + HEAD;
        let child = |ui: &mut Ui, rect: Rect, name: &str| {
            let mut child = ui.new_child(UiBuilder::new().id_salt(name).max_rect(rect));
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
            child
        };
        let right = Rect::from_min_max(pos2(split, body), screen.max);
        let left = Rect::from_min_max(pos2(screen.left(), body), pos2(split, screen.bottom()));
        let mut cells = child(ui, right, "cells");
        let mut names = child(ui, left, "names");
        self.reveal(ui, rows, tops, origin);

        // Trois lignes de plus de chaque côté : celles qui glissent viennent de là.
        let first = tops.partition_point(|t| *t < view.top()).saturating_sub(4);
        let last = tops.partition_point(|t| *t < view.bottom()) + 3;
        let last = last.min(rows.len());
        for i in first..last {
            let row = &rows[i];
            let key = row_key(row);
            let height = tops[i + 1] - tops[i];
            let shown = motion::glide(ui.ctx(), self.base.with(&key).with("y"), tops[i]);
            let y = |top: f32| origin.y + HEAD + top;
            let span = |top: f32| egui::Rangef::new(y(top), y(top) + height);
            let born = self.project.sheet.born.get(&key);
            let alpha = born.map_or(1.0, |at| motion::progress(ui.ctx(), *at, BIRTH));
            let strip = Strip {
                real: span(tops[i]),
                shown: span(shown),
                screen,
                origin_x: origin.x,
            };
            for ui in [&mut cells, &mut names] {
                ui.set_opacity(motion::ease_out(alpha));
            }
            match row {
                Row::Band {
                    kind,
                    count,
                    points,
                    closed,
                } => self.band(
                    &mut cells,
                    &mut names,
                    &strip,
                    (kind, *count, *points, *closed),
                ),
                Row::Task {
                    id,
                    line,
                    child,
                    children,
                    open,
                } => {
                    let Some(task) = self.snapshot.project.task(*id) else {
                        continue;
                    };
                    let shape = Shape {
                        line: *line,
                        child: *child,
                        children: *children,
                        open: *open,
                    };
                    self.task(&mut cells, &mut names, &strip, task, shape, (rows, i));
                }
                Row::Add(kind) => self.add(&mut names, &strip, kind),
            }
        }
        for ui in [&mut cells, &mut names] {
            ui.set_opacity(1.0);
        }
        let p = self.cx.p;
        if view.left() > 0.5 {
            // La feuille passe dessous : une ombre légère le dit.
            let x = egui::Rangef::new(split - 1.0, split);
            ui.painter()
                .rect_filled(Rect::from_x_y_ranges(x, screen.y_range()), 0.0, p.edge);
        }
        self.head(ui, screen, split, origin.x);
        self.follow(ui, rows, tops, origin);
    }

    /// Fait défiler jusqu'à la tâche demandée d'ailleurs.
    fn reveal(&mut self, ui: &Ui, rows: &[Row], tops: &[f32], origin: Pos2) {
        let Some(wanted) = self.cx.screen.reveal else {
            return;
        };
        let place = rows
            .iter()
            .position(|r| matches!(r, Row::Task { id, .. } if *id == wanted));
        if let Some(i) = place {
            self.scroll_to(ui, tops, i, origin, None);
        }
        self.cx.screen.reveal = None;
    }

    fn scroll_to(&self, ui: &Ui, tops: &[f32], i: usize, origin: Pos2, place: Option<Place>) {
        let clip = ui.clip_rect();
        let y = origin.y + HEAD + tops[i];
        let mut rect = Rect::from_min_max(
            pos2(clip.left(), y - HEAD - 4.0),
            pos2(clip.left() + 1.0, y + ROW + 12.0),
        );
        if let Some(place) = place {
            rect.min.x = origin.x + place.left - TICK - self.name;
            rect.max.x = origin.x + place.left + place.width;
        }
        ui.scroll_to_rect(rect, None);
    }

    /// Les flèches passent d'une cellule à l'autre, comme dans un tableur.
    fn arrows(&mut self, ui: &Ui, response: &Response, column: Column, at: (&[Row], usize)) {
        if !response.has_focus() {
            return;
        }
        let filter = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
        let pressed = |key| ui.input(|i| i.key_pressed(key));
        let (rows, here) = at;
        let task = |i: usize| match rows.get(i) {
            Some(Row::Task { id, .. }) => Some(*id),
            _ => None,
        };
        let row = if pressed(Key::ArrowDown) {
            (here + 1..rows.len()).find_map(task)
        } else if pressed(Key::ArrowUp) {
            (0..here).rev().find_map(task)
        } else {
            None
        };
        if let Some(id) = row {
            self.go_to = Some((id, column));
            return;
        }
        let columns: Vec<_> = std::iter::once(Column::Title)
            .chain(self.places.iter().map(|p| p.column))
            .collect();
        let step = i32::from(pressed(Key::ArrowRight)) - i32::from(pressed(Key::ArrowLeft));
        let place = columns.iter().position(|c| *c == column);
        let next = place.and_then(|i| i.checked_add_signed(step as isize));
        if let (true, Some(next), Some(id)) = (step != 0, next, task(here)) {
            self.go_to = columns.get(next).map(|c| (id, *c));
        }
    }

    fn follow(&mut self, ui: &Ui, rows: &[Row], tops: &[f32], origin: Pos2) {
        let Some((id, column)) = self.go_to.take() else {
            return;
        };
        ui.memory_mut(|m| m.request_focus(self.cell_id(id, column)));
        let row = rows
            .iter()
            .position(|r| matches!(r, Row::Task { id: t, .. } if *t == id));
        let place = self.places.iter().find(|p| p.column == column).copied();
        if let Some(i) = row {
            self.scroll_to(ui, tops, i, origin, place);
        }
    }

    fn cell_id(&self, task: TaskId, column: Column) -> Id {
        self.base.with(("cell", task, column))
    }

    // --- En-tête ---

    fn head(&mut self, ui: &mut Ui, screen: Rect, split: f32, origin: f32) {
        let p = self.cx.p;
        let bottom = screen.top() + HEAD;
        let whole = Rect::from_min_max(screen.min, pos2(screen.right(), bottom));
        ui.painter().rect_filled(whole, 0.0, p.card);
        let line = Stroke::new(1.0, p.line);
        ui.painter().hline(whole.x_range(), bottom - 0.5, line);
        let scrolled = Rect::from_min_max(pos2(split, screen.top()), whole.max);
        let mut inside = ui.new_child(UiBuilder::new().id_salt("head").max_rect(scrolled));
        inside.set_clip_rect(scrolled.intersect(ui.clip_rect()));
        for place in self.places.clone() {
            let left = origin + place.left;
            let rect = Rect::from_min_size(pos2(left, screen.top()), vec2(place.width, HEAD));
            self.title(&mut inside, rect, place.column, 10.0);
        }
        let end = self
            .places
            .last()
            .map_or(TICK + self.name, |p| p.left + p.width);
        let center = pos2(origin + end + PLUS / 2.0, whole.center().y);
        let rect = Rect::from_center_size(center, vec2(26.0, 26.0));
        let name = self.cx.tr("app.choose_columns");
        let id = self.base.with("columns");
        if widgets::icon_button(&inside, rect, id, Icon::Plus, name).clicked() {
            let slot = self.project.slot;
            self.cx.open_menu(ui.ctx(), slot, MenuKind::Columns, rect);
        }
        let first = Rect::from_min_max(
            pos2(screen.left() + TICK, screen.top()),
            pos2(split, bottom),
        );
        self.title(ui, first, Column::Title, INDENT + 1.0);
    }

    fn title(&mut self, ui: &mut Ui, rect: Rect, column: Column, indent: f32) {
        let p = self.cx.p;
        let slot = self.project.slot;
        let label = self.cx.tr(column_key(column));
        let sort = self.project.view.sort.filter(|(c, _)| *c == column);
        let name = match sort {
            None => self.cx.tr_with("app.sort_by", &[("column", label)]),
            Some((_, true)) => self.cx.tr_with("app.sorted_up", &[("column", label)]),
            Some((_, false)) => self.cx.tr_with("app.sorted_down", &[("column", label)]),
        };
        let button = rect.with_max_x(rect.right() - 6.0);
        let response = widgets::area(ui, button, self.base.with(("sort", column)), &name);
        let t = motion::hover_progress(&response);
        let ink = if sort.is_some() {
            p.ink
        } else {
            p.soft.lerp_to_gamma(p.ink, t)
        };
        let left = pos2(rect.left() + indent, rect.center().y);
        let room = rect.width() - indent - 20.0;
        let end = widgets::put_text(ui.painter(), left, label, theme::regular(SMALL), ink, room);
        if let Some((_, up)) = sort {
            let turn = if up { std::f32::consts::PI } else { 0.0 };
            let id = self.base.with(("turn", column));
            let turn = motion::glide(ui.ctx(), id, turn);
            let center = pos2(end + 9.0, rect.center().y);
            Icon::ChevronDown.paint(ui.painter(), center, 10.0, ink, turn);
        }
        widgets::focus_ring(ui, &response, 6);
        if response.clicked() {
            self.cx.play(Cue::Press);
            self.cx.change_view(slot, move |view| {
                view.sort = match view.sort {
                    Some((c, true)) if c == column => Some((column, false)),
                    Some((c, false)) if c == column => None,
                    _ => Some((column, true)),
                };
            });
        }
        // Le bord droit s'attrape pour élargir la colonne.
        let grip = Rect::from_min_max(pos2(rect.right() - 6.0, rect.top()), rect.max);
        let grip = grip.expand2(vec2(1.5, 0.0));
        let response = ui.interact(grip, self.base.with(("grip", column)), Sense::drag());
        let response = response.on_hover_cursor(CursorIcon::ResizeHorizontal);
        let near = ui.rect_contains_pointer(rect);
        if near || response.dragged() {
            let color = if response.hovered() || response.dragged() {
                p.focus
            } else {
                p.edge
            };
            let y = rect.y_range().shrink(7.0);
            ui.painter()
                .vline(rect.right() - 0.5, y, Stroke::new(1.0, color));
        }
        if let (true, Some(at)) = (response.dragged(), response.interact_pointer_pos()) {
            let least = if column == Column::Title { 160.0 } else { 72.0 };
            let width = (at.x - rect.left()).clamp(least, 900.0) as u16;
            self.cx.change_view(slot, move |view| {
                view.widths.insert(column, width);
            });
        }
    }

    // --- Bandes ---

    fn band(
        &mut self,
        cells: &mut Ui,
        names: &mut Ui,
        strip: &Strip,
        band: (&BandKind, usize, (usize, usize), bool),
    ) {
        let (kind, count, points, closed) = band;
        let p = self.cx.p;
        let lang = self.cx.lang;
        let name = band_name(lang, self.snapshot, kind);
        let slot = self.project.slot;
        let shown = Rect::from_x_y_ranges(strip.screen.x_range(), strip.shown);
        let line = Stroke::new(1.0, p.grid);
        for ui in [&*cells, &*names] {
            ui.painter().rect_filled(shown, 0.0, p.card);
            ui.painter()
                .hline(shown.x_range(), shown.bottom() - 0.5, line);
        }
        let middle = shown.bottom() - BAND / 2.0;

        // Toute la bande se replie, pas seulement le chevron.
        let left = strip.screen.left();
        let real = Rect::from_min_max(
            pos2(left + 8.0, strip.real.max - BAND + 5.0),
            pos2(left + TICK + self.name - 6.0, strip.real.max - 5.0),
        );
        let key = if closed { "app.unfold" } else { "app.fold" };
        let label = lang.tr_with(key, &[("name", &name)]);
        let id = self.base.with(("band", kind.key()));
        let response = widgets::area(names, real, id, &label);
        let painter = names.painter().clone();
        let t = motion::hover_progress(&response);
        if t > 0.0 {
            let fill = p.over.gamma_multiply(t * 0.7);
            let rect = real.translate(vec2(0.0, strip.shown.min - strip.real.min));
            painter.rect_filled(rect, 7.0, fill);
        }
        let turn = motion::toggle_progress(names.ctx(), id.with("turn"), !closed, 0.18);
        let center = pos2(left + 26.0, middle);
        let turn = turn * std::f32::consts::FRAC_PI_2;
        Icon::ChevronRight.paint(&painter, center, 12.0, p.soft, turn);
        let mut x = left + TICK + 9.0;
        match kind {
            BandKind::Phase(phase) => {
                let at = pos2(x + 7.0, middle);
                phase_glyph(&painter, at, *phase, p.glyph(*phase), p.card, 1.0, 1.0);
                x += 22.0;
            }
            BandKind::Owner(Some(who)) => {
                widgets::avatar(
                    &painter,
                    p,
                    pos2(x + 11.0, middle),
                    22.0,
                    self.snapshot,
                    who,
                );
                x += 30.0;
            }
            _ => {}
        }
        let room = left + TICK + self.name - x - 40.0;
        let font = theme::semibold(BODY);
        let end = widgets::put_text(&painter, pos2(x, middle), &name, font, p.ink, room);
        let font = theme::regular(SMALL);
        let at = pos2(end + 8.0, middle);
        widgets::put_text(&painter, at, &count.to_string(), font.clone(), p.soft, 36.0);
        widgets::focus_ring(names, &response, 7);
        if response.clicked() {
            self.cx.play(Cue::Press);
            let key = kind.key();
            self.cx.change_view(slot, move |view| {
                if !view.closed.remove(&key) {
                    view.closed.insert(key);
                }
            });
        }
        if points.1 > 0
            && let Some(place) = self.places.iter().find(|p| p.column == Column::Progress)
        {
            let text = format!("{}/{}", points.0, points.1);
            let at = pos2(strip.origin_x + place.left + 10.0 + 52.0, middle);
            widgets::put_text(cells.painter(), at, &text, font.clone(), p.soft, 60.0);
        }
        if closed && let Some(place) = self.places.first() {
            let at = pos2(strip.origin_x + place.left + 10.0, middle);
            let text = self.contents(kind);
            widgets::put_text(cells.painter(), at, &text, font, p.soft, 420.0);
        }
    }

    /// « 2 en cours, 1 à faire » : ce que cache une bande repliée.
    fn contents(&self, kind: &BandKind) -> String {
        let project = &self.snapshot.project;
        let mut counts = [0usize; Phase::ALL.len()];
        let inside = project.all_tasks().filter(|t| t.parent.is_none());
        for task in inside {
            let phase = project.phase(task, self.moment.now);
            let here = match kind {
                BandKind::Group(name) => project.group_of(task) == name,
                BandKind::Phase(wanted) => phase == *wanted,
                BandKind::Owner(who) => task.last_owner() == who.as_ref(),
            };
            counts[phase as usize] += usize::from(here);
        }
        let say = |phase: &Phase| {
            let n = counts[*phase as usize];
            let name = self.cx.tr(phase_key(*phase)).to_lowercase();
            (n > 0).then(|| format!("{n} {name}"))
        };
        Phase::ALL
            .iter()
            .filter_map(say)
            .collect::<Vec<_>>()
            .join(" · ")
    }

    // --- Tâches ---

    fn task(
        &mut self,
        cells: &mut Ui,
        names: &mut Ui,
        strip: &Strip,
        task: &Task,
        shape: Shape,
        at: (&[Row], usize),
    ) {
        let p = self.cx.p;
        let slot = self.project.slot;
        let whole = Rect::from_x_y_ranges(strip.screen.x_range(), strip.real);
        let hovered = cells.rect_contains_pointer(whole) || names.rect_contains_pointer(whole);
        let picked = self.cx.screen.picked.contains(&task.id);
        let open = self.cx.screen.open == Some((slot, task.id));
        let fill = if picked || open {
            p.row_picked
        } else if hovered {
            p.row_hover
        } else {
            p.card
        };
        let shown = Rect::from_x_y_ranges(strip.screen.x_range(), strip.shown);
        let line = Stroke::new(1.0, p.grid);
        for ui in [&*cells, &*names] {
            ui.painter().rect_filled(shown, 0.0, fill);
            ui.painter()
                .hline(shown.x_range(), shown.bottom() - 0.5, line);
        }
        // Terminée : un balayage vert traverse la ligne, une seule fois.
        let done = self
            .cx
            .effects
            .progress(cells.ctx(), slot, task.id, Effect::Done);
        if let Some(t) = done {
            for ui in [&*cells, &*names] {
                sweep(ui.painter(), shown, p.done, t);
            }
        }
        let row = Line {
            task,
            shape,
            hovered,
            picked,
            dy: strip.shown.min - strip.real.min,
        };
        self.tick(names, strip, &row, at);
        self.name(names, strip, &row, at);
        for place in self.places.clone() {
            let left = strip.origin_x + place.left;
            let x = egui::Rangef::new(left, left + place.width);
            // Hors de l'écran : ni dessinée, ni cliquable.
            if left > strip.screen.right() || x.max < strip.screen.left() + TICK + self.name {
                continue;
            }
            let real = Rect::from_x_y_ranges(x, strip.real);
            let edge = real.translate(vec2(0.0, row.dy));
            cells
                .painter()
                .vline(edge.right() - 0.5, edge.y_range(), line);
            self.cell(cells, real, place.column, &row, at);
        }
        let split = strip.screen.left() + TICK + self.name - 0.5;
        names.painter().vline(split, shown.y_range(), line);
        // Un clic droit n'importe où sur la ligne ouvre ses autres gestes.
        let secondary = hovered && cells.input(|i| i.pointer.secondary_clicked());
        if secondary && let Some(pos) = cells.ctx().pointer_interact_pos() {
            let anchor = Rect::from_min_size(pos, vec2(1.0, 1.0));
            self.cx
                .open_menu(cells.ctx(), slot, MenuKind::Task(task.id), anchor);
        }
    }

    fn tick(&mut self, ui: &mut Ui, strip: &Strip, row: &Line, at: (&[Row], usize)) {
        let p = self.cx.p;
        let left = strip.screen.left();
        let real = Rect::from_x_y_ranges(egui::Rangef::new(left, left + TICK), strip.real);
        let id = self.base.with(("tick", row.task.id));
        let response = ui.interact(real, id, Sense::click());
        let name = self.cx.tr_with("app.pick", &[("title", &row.task.title)]);
        response
            .widget_info(|| WidgetInfo::selected(Role::CheckBox, true, row.picked, name.clone()));
        let center = pos2(left + 26.0, real.center().y + row.dy);
        if row.hovered || row.picked || response.has_focus() {
            widgets::tick_box(ui.painter(), p, center, row.picked);
        } else {
            let font = theme::regular(12.0);
            let text = row.shape.line.to_string();
            ui.painter()
                .text(center, Align2::CENTER_CENTER, text, font, p.soft);
        }
        widgets::focus_ring(ui, &response, 6);
        if !response.clicked() {
            return;
        }
        self.cx.play(Cue::Press);
        let id = row.task.id;
        let screen = &mut *self.cx.screen;
        let (rows, here) = at;
        let from = screen
            .last_picked
            .filter(|_| ui.input(|i| i.modifiers.shift));
        let from = from.and_then(|from| {
            rows.iter()
                .position(|r| matches!(r, Row::Task { id, .. } if *id == from))
        });
        if let Some(from) = from {
            // Majuscule : tout ce qui est entre les deux.
            for row in &rows[from.min(here)..=from.max(here)] {
                if let Row::Task { id, .. } = row {
                    screen.picked.insert(*id);
                }
            }
        } else if !screen.picked.remove(&id) {
            screen.picked.insert(id);
        }
        screen.last_picked = Some(id);
    }

    fn name(&mut self, ui: &mut Ui, strip: &Strip, row: &Line, at: (&[Row], usize)) {
        let p = self.cx.p;
        let slot = self.project.slot;
        let task = row.task;
        let left = strip.screen.left() + TICK;
        let x = egui::Rangef::new(left, left + self.name);
        let real = Rect::from_x_y_ranges(x, strip.real);
        let middle = real.center().y + row.dy;
        if row.shape.children > 0 {
            let center = pos2(left + INDENT / 2.0, real.center().y);
            let rect = Rect::from_center_size(center, vec2(26.0, 26.0));
            let key = if row.shape.open {
                "app.fold"
            } else {
                "app.unfold"
            };
            let name = self.cx.tr_with(key, &[("name", &task.title)]);
            let id = self.base.with(("open", task.id));
            let response = widgets::area(ui, rect, id, &name);
            widgets::hover_fill(ui, &response, 7);
            let turn = motion::toggle_progress(ui.ctx(), id.with("turn"), row.shape.open, 0.18);
            let turn = turn * std::f32::consts::FRAC_PI_2;
            let at = pos2(center.x, middle);
            Icon::ChevronRight.paint(ui.painter(), at, 12.0, p.soft, turn);
            widgets::focus_ring(ui, &response, 7);
            if response.clicked() {
                self.cx.play(Cue::Press);
                let id = task.id;
                self.cx.change_view(slot, move |view| {
                    if !view.open_tasks.remove(&id) {
                        view.open_tasks.insert(id);
                    }
                });
            }
        }
        let indent = if row.shape.child { 2.0 } else { 1.0 } * INDENT;
        let button = real.with_min_x(left + indent - 2.0);
        if self.cx.screen.renaming == Some(task.id) && !self.cx.screen.renaming_in_card {
            return self.rename(ui, button, task);
        }
        let font = if row.shape.child {
            theme::regular(BODY)
        } else {
            theme::medium(BODY)
        };
        let id = self.cell_id(task.id, Column::Title);
        let response = widgets::area(ui, button, id, &task.title);
        let pencil = row.hovered || response.has_focus();
        let kept = if pencil { 34.0 } else { 8.0 };
        let count = row.shape.children;
        let kept = kept + if count > 0 { 24.0 } else { 0.0 };
        let text = pos2(left + indent + 3.0, middle);
        let room = real.right() - text.x - kept;
        let ink = match self.snapshot.project.phase(task, self.moment.now) {
            Phase::Done | Phase::Cancelled => p.soft,
            _ => p.ink,
        };
        let end = widgets::put_text(ui.painter(), text, &task.title, font, ink, room);
        if count > 0 {
            let at = pos2(end + 8.0, middle);
            let font = theme::regular(SMALL);
            widgets::put_text(ui.painter(), at, &count.to_string(), font, p.soft, 30.0);
        }
        widgets::focus_ring(ui, &response, 5);
        self.arrows(ui, &response, Column::Title, at);
        if response.clicked() {
            self.cx.push(Action::Open(slot, task.id));
        }
        let rename = ui.input(|i| i.key_pressed(Key::F2)) && response.has_focus();
        if pencil {
            let center = pos2(real.right() - 18.0, real.center().y);
            let rect = Rect::from_center_size(center, vec2(26.0, 26.0));
            let name = self
                .cx
                .tr_with("app.rename_task", &[("title", &task.title)]);
            let id = self.base.with(("rename", task.id));
            if widgets::icon_button(ui, rect, id, Icon::Pencil, &name).clicked() {
                self.start_renaming(task);
            }
        }
        if rename || response.double_clicked() {
            self.start_renaming(task);
        }
    }

    fn start_renaming(&mut self, task: &Task) {
        start_renaming(self.cx, task);
        self.cx.screen.renaming_in_card = false;
    }

    fn rename(&mut self, ui: &mut Ui, rect: Rect, task: &Task) {
        rename_box(
            ui,
            self.cx,
            self.project.slot,
            task,
            rect.shrink2(vec2(2.0, 3.0)),
        );
    }

    fn cell(&mut self, ui: &mut Ui, real: Rect, column: Column, row: &Line, at: (&[Row], usize)) {
        let p = self.cx.p;
        let lang = self.cx.lang;
        let slot = self.project.slot;
        let (task, id) = (row.task, row.task.id);
        let project = &self.snapshot.project;
        let now = self.moment.now;
        let shown = real.translate(vec2(0.0, row.dy));
        let left = pos2(shown.left() + 10.0, shown.center().y);
        let room = real.width() - 18.0;
        let soft = theme::regular(SMALL);
        let painter = ui.painter().clone();
        let painter = painter.with_clip_rect(painter.clip_rect().intersect(shown));
        let mut value = String::new();
        match column {
            Column::Title => {}
            Column::Phase => {
                let phase = project.phase(task, now);
                value = lang.tr(phase_key(phase)).to_owned();
                self.phase_pill(
                    ui,
                    &painter,
                    pos2(left.x - 4.0, left.y),
                    id,
                    phase,
                    room + 6.0,
                );
            }
            Column::Owner => match task.last_owner() {
                Some(who) => {
                    value = self.snapshot.short_name(who);
                    let center = pos2(left.x + 11.0, left.y);
                    widgets::avatar(&painter, p, center, 22.0, self.snapshot, who);
                    let at = pos2(left.x + 30.0, left.y);
                    let font = theme::regular(BODY);
                    widgets::put_text(&painter, at, &value, font, p.ink, room - 30.0);
                }
                None => {
                    value = lang.tr("app.nobody").to_owned();
                    let font = theme::regular(BODY);
                    widgets::put_text(&painter, left, &value, font, p.soft, room);
                }
            },
            Column::Branch => {
                let github = &self.project.github;
                let name = project.branch_of(task);
                let state = github.state(name);
                let right = pos2(shown.right() - 8.0, left.y);
                let mut kept = git::paint_pull(&painter, p, right, state);
                if kept == 0.0 && !name.is_empty() && github.to_connect().is_some() {
                    kept = 20.0;
                }
                let ink = git::name_ink(p, task, state);
                let font = theme::regular(BODY);
                widgets::put_text(&painter, left, name, font, ink, room - kept - 6.0);
                let state = state.map(|s| git::state_text(lang, s));
                value = [Some(name.to_owned()), state]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(", ");
            }
            Column::News => {
                if let Some(event) = self.snapshot.latest(id) {
                    value = news_line(lang, self.snapshot, event);
                    self.news(ui, &painter, shown, task, &value, event.at);
                }
            }
            Column::Priority => {
                let level = priority_level(task.priority);
                let ink = if level > 2 { p.ink } else { p.soft };
                let center = pos2(left.x + 7.0, left.y);
                priority_bars(&painter, center, level, ink, p.track);
                value = lang.tr(priority_key(task.priority)).to_owned();
                let at = pos2(left.x + 23.0, left.y);
                let font = theme::regular(BODY);
                widgets::put_text(&painter, at, &value, font, p.ink, room - 23.0);
            }
            Column::Progress => {
                let (done, total) = task.progress();
                if total > 0 {
                    let filled = self.cx.effects.points(ui.ctx(), slot, id, done);
                    let bar = Rect::from_min_size(left - vec2(0.0, 2.0), vec2(44.0, 4.0));
                    widgets::segments(&painter, p, bar, total, filled);
                    value = format!("{done}/{total}");
                    let at = pos2(left.x + 52.0, left.y);
                    widgets::put_text(&painter, at, &value, soft, p.soft, room - 52.0);
                }
            }
            Column::Images => {
                let shots = self.snapshot.images(id);
                if let Some(shot) = shots.last() {
                    let thumb = Rect::from_min_size(left - vec2(0.0, 10.0), vec2(30.0, 20.0));
                    let key = (slot, shot.image.number, Detail::Thumb);
                    let shown = self.cx.pictures.get(ui.ctx(), key);
                    thumbnail(&painter, p, thumb, &shown, 4);
                    value = shots.len().to_string();
                    let at = pos2(left.x + 38.0, left.y);
                    widgets::put_text(&painter, at, &value, soft, p.soft, room - 38.0);
                }
            }
            Column::Due => {
                if let Some(due) = &task.due {
                    let late = task.status.is_open() && *due < self.moment.today;
                    let ink = match (late, task.status.is_open()) {
                        (true, _) => p.late,
                        (false, true) => p.ink,
                        _ => p.soft,
                    };
                    value = due_text(lang, due, &self.moment.today);
                    let font = theme::regular(BODY);
                    widgets::put_text(&painter, left, &value, font, ink, room);
                }
            }
            Column::Reference => {
                value = project.task_ref(id);
                widgets::put_text(&painter, left, &value, soft, p.soft, room);
            }
        }
        let column_name = lang.tr(column_key(column));
        let args = [
            ("column", column_name),
            ("title", task.title.as_str()),
            ("value", value.as_str()),
        ];
        let name = lang.tr_with("app.cell", &args);
        let response = widgets::area(ui, real.shrink(0.5), self.cell_id(id, column), &name);
        let long = matches!(column, Column::News | Column::Branch);
        let response = if long && !value.is_empty() {
            response.on_hover_text(&value)
        } else {
            response
        };
        widgets::focus_ring(ui, &response, 5);
        self.arrows(ui, &response, column, at);
        if column == Column::Branch
            && !value.is_empty()
            && self.project.github.to_connect().is_some()
        {
            // Posée après la cellule : elle prend le clic avant elle.
            let right = pos2(real.right() - 4.0, real.center().y);
            let id = self.base.with(("connect", id));
            let title = [("title", &*task.title)];
            let name = lang.tr_with("git.connect_for", &title);
            git::connect_icon(ui, self.cx, slot, right, id, &name);
        }
        if !response.clicked() {
            return;
        }
        let menu = match column {
            Column::Phase => MenuKind::Phase(id),
            Column::Owner => MenuKind::Owner(vec![id]),
            Column::Priority => MenuKind::Priority(vec![id]),
            Column::Due => MenuKind::Due(vec![id]),
            Column::Branch => MenuKind::Branch(id),
            Column::Images => {
                self.cx.push(Action::Open(slot, id));
                self.cx.screen.only_shots = !self.snapshot.images(id).is_empty();
                return;
            }
            _ => return self.cx.push(Action::Open(slot, id)),
        };
        self.cx.open_menu(ui.ctx(), slot, menu, real);
    }

    fn phase_pill(
        &self,
        ui: &mut Ui,
        painter: &Painter,
        left: Pos2,
        task: TaskId,
        phase: Phase,
        room: f32,
    ) {
        let label = self.cx.tr(phase_key(phase));
        pill(
            ui,
            self.cx,
            painter,
            left,
            (self.project.slot, task),
            phase,
            label,
            room,
        );
    }

    fn news(&self, ui: &Ui, painter: &Painter, shown: Rect, task: &Task, text: &str, at: Millis) {
        let p = self.cx.p;
        let slot = self.project.slot;
        let live = is_live(self.snapshot, task, self.moment.now);
        let arriving = self
            .cx
            .effects
            .progress(ui.ctx(), slot, task.id, Effect::News);
        let mut reveal = 1.0;
        if let Some(t) = arriving {
            let glow = (1.0 - t).powi(2);
            painter.rect_filled(shown, 0.0, p.run.gamma_multiply(0.16 * glow));
            reveal = motion::ease_out((t * 3.5).min(1.0));
        }
        let left = pos2(shown.left() + 10.0, shown.center().y);
        let time = self.cx.zone.short(self.cx.lang, at, self.moment.now);
        let font = theme::regular(SMALL);
        let end = widgets::put_text(painter, left, &time, font, p.soft, 90.0);
        let kept = if live { 26.0 } else { 10.0 };
        let mut painter = painter.clone();
        painter.set_opacity(painter.opacity() * reveal);
        let at = pos2(end + 8.0 + 10.0 * (1.0 - reveal), left.y);
        let room = shown.right() - end - 8.0 - kept;
        widgets::put_text(&painter, at, text, theme::regular(BODY), p.ink, room);
        if live {
            let center = pos2(shown.right() - 13.0, left.y);
            live_dot(&painter, p, center, arriving);
        }
    }

    // --- Ajouter ---

    fn add(&mut self, ui: &mut Ui, strip: &Strip, kind: &BandKind) {
        let p = self.cx.p;
        let left = strip.screen.left() + TICK;
        let x = egui::Rangef::new(left, left + self.name);
        let real = Rect::from_x_y_ranges(x, strip.real);
        let shown = Rect::from_x_y_ranges(strip.screen.x_range(), strip.shown);
        ui.painter().rect_filled(shown, 0.0, p.card);
        let band = band_name(self.cx.lang, self.snapshot, kind);
        let slot = self.project.slot;
        let name = self.cx.tr_with("app.add_task_in", &[("group", &band)]);
        let id = add_field(slot, kind);
        let key = format!("add:{slot}:{}", kind.key());
        let center = pos2(left + INDENT / 2.0, shown.center().y);
        Icon::Plus.paint(ui.painter(), center, 12.0, p.soft, 0.0);
        let mut text = self.cx.screen.draft(&key).clone();
        let field = Field {
            id,
            name: &name,
            hint: self.cx.tr("app.add_task"),
            framed: false,
            icon: None,
            right: 0.0,
        };
        let place = real.with_min_x(left + INDENT - 8.0);
        let (response, entered) = field.show(ui, place, &mut text);
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        let title = text.trim().to_owned();
        *self.cx.screen.draft(&key) = text;
        if entered && !title.is_empty() {
            self.cx.screen.draft(&key).clear();
            self.cx.push(Action::NewTask {
                slot,
                band: kind.clone(),
                title,
            });
            // On en écrit souvent plusieurs de suite.
            self.cx.screen.focus = Some(id);
        }
    }

    // --- Plusieurs tâches à la fois ---

    fn bulk(&mut self, ui: &mut Ui, screen: Rect) {
        let id = self.base.with("bulk");
        let count = self.cx.screen.picked.len();
        let t = motion::toggle_progress(ui.ctx(), id, count > 0, 0.2);
        if t <= 0.0 || count == 0 {
            return;
        }
        let p = self.cx.p;
        let slot = self.project.slot;
        let text = if count == 1 {
            self.cx.tr("app.picked_one").to_owned()
        } else {
            self.cx
                .tr_with("app.picked_many", &[("n", &count.to_string())])
        };
        let ids: Vec<_> = self.cx.screen.picked.iter().copied().collect();
        let buttons = [
            ("app.assign", MenuKind::Owner(ids.clone())),
            ("column.priority", MenuKind::Priority(ids.clone())),
            ("column.due", MenuKind::Due(ids.clone())),
            ("field.group", MenuKind::Group(ids)),
        ];
        let font = theme::medium(SMALL);
        let painter = ui.painter().clone();
        let measure = |s: &str| {
            let galley = widgets::line(&painter, s, font.clone(), p.card, 400.0);
            galley.size().x + 22.0
        };
        let clear = self.cx.tr("app.unpick");
        let labels = buttons.iter().map(|b| self.cx.tr(b.0)).chain([clear]);
        let widths: Vec<_> = labels.map(|label| (label, measure(label))).collect();
        let title = measure(&text);
        let total = title + widths.iter().map(|w| w.1).sum::<f32>() + 10.0;
        let center = pos2(screen.center().x, screen.bottom() - 40.0 + 14.0 * (1.0 - t));
        let bar = Rect::from_center_size(center, vec2(total, 42.0));
        let layer = egui::LayerId::new(egui::Order::Middle, id);
        ui.scope_builder(UiBuilder::new().layer_id(layer).max_rect(bar), |ui| {
            ui.set_clip_rect(screen);
            ui.set_opacity(t);
            ui.interact(bar, id.with("ground"), Sense::click_and_drag());
            ui.painter().add(p.float().as_shape(bar, 12));
            ui.painter().rect_filled(bar, 12, p.ink);
            let at = pos2(bar.left() + 16.0, bar.center().y);
            let semibold = theme::semibold(SMALL);
            widgets::put_text(ui.painter(), at, &text, semibold, p.card, title);
            let said = bar.with_max_x(bar.left() + title);
            widgets::spoken(ui, said, id.with("count"), &text);
            let mut x = bar.left() + 5.0 + title;
            for (i, (label, width)) in widths.into_iter().enumerate() {
                let rect = Rect::from_min_size(pos2(x, bar.top() + 5.0), vec2(width, 32.0));
                x += width;
                let response = widgets::area(ui, rect, id.with(label), label);
                let hover = motion::hover_progress(&response);
                let fill = p.card.gamma_multiply(0.16 * hover);
                ui.painter().rect_filled(rect, 8, fill);
                let font = font.clone();
                ui.painter()
                    .text(rect.center(), Align2::CENTER_CENTER, label, font, p.card);
                widgets::focus_ring(ui, &response, 8);
                if response.clicked() {
                    match buttons.get(i) {
                        Some((_, menu)) => {
                            self.cx.open_menu(ui.ctx(), slot, menu.clone(), rect);
                        }
                        None => {
                            self.cx.play(Cue::Press);
                            self.cx.screen.picked.clear();
                        }
                    }
                }
            }
        });
    }
}

/// Une ligne de la feuille : sa vraie place, où tombent les clics, et celle où on la voit glisser.
struct Strip {
    real: egui::Rangef,
    shown: egui::Rangef,
    screen: Rect,
    origin_x: f32,
}

#[derive(Clone, Copy)]
struct Shape {
    line: usize,
    child: bool,
    children: usize,
    open: bool,
}

struct Line<'a> {
    task: &'a Task,
    shape: Shape,
    hovered: bool,
    picked: bool,
    dy: f32,
}

fn rename_key(task: TaskId) -> String {
    format!("rename:{task}")
}

fn rename_field(task: TaskId) -> Id {
    Id::unique("rename").with(task)
}

pub fn start_renaming(cx: &mut Cx<'_>, task: &Task) {
    cx.screen.renaming = Some(task.id);
    *cx.screen.draft(&rename_key(task.id)) = task.title.clone();
    cx.screen.focus = Some(rename_field(task.id));
}

/// Le titre, en cours de réécriture. Entrée ou un clic ailleurs le garde, Échap l'abandonne.
pub fn rename_box(ui: &mut Ui, cx: &mut Cx<'_>, slot: u64, task: &Task, rect: Rect) {
    let key = rename_key(task.id);
    let mut text = cx.screen.draft(&key).clone();
    let name = cx.tr("app.new_title");
    let field = Field {
        id: rename_field(task.id),
        name,
        hint: name,
        framed: true,
        icon: None,
        right: 0.0,
    };
    let (response, _) = field.show(ui, rect, &mut text);
    if response.lost_focus() {
        let given_up = ui.input(|i| i.key_pressed(Key::Escape));
        let title = text.trim().to_owned();
        if !given_up && !title.is_empty() && title != task.title {
            let patch = TaskPatch {
                title: Some(title),
                ..TaskPatch::default()
            };
            cx.run(slot, update(task, patch), Cue::Press);
        }
        cx.screen.renaming = None;
        cx.screen.drafts.remove(&key);
        return;
    }
    *cx.screen.draft(&key) = text;
}

pub fn update(task: &Task, patch: TaskPatch) -> Command {
    Command::UpdateTask {
        task: task.id,
        expected: patch.replaces_text().then_some(task.revision),
        patch,
        reason: String::new(),
    }
}

pub fn human(name: &str) -> Actor {
    Actor::Human(name.to_owned())
}

/// Le champ « Ajouter une tâche » d'une bande.
pub fn add_field(slot: u64, kind: &BandKind) -> Id {
    Id::unique("add-task").with((slot, kind.key()))
}

pub fn due_text(lang: Lang, due: &str, today: &str) -> String {
    match (when::parse(due), when::parse(today)) {
        (Some(due), Some(today)) => when::day_text(lang, due, today),
        _ => due.to_owned(),
    }
}

/// La pastille d'une tâche, avec son changement d'état : elle rebondit, la coche se trace.
#[allow(clippy::too_many_arguments)]
pub fn pill(
    ui: &mut Ui,
    cx: &Cx<'_>,
    painter: &Painter,
    left: Pos2,
    task: (u64, TaskId),
    phase: Phase,
    label: &str,
    room: f32,
) -> Rect {
    let p = cx.p;
    let changing = cx.effects.progress(ui.ctx(), task.0, task.1, Effect::Phase);
    let done = cx.effects.progress(ui.ctx(), task.0, task.1, Effect::Done);
    let drawn = done.map_or(1.0, |t| motion::ease_out((t * 3.2 - 0.25).clamp(0.0, 1.0)));
    let width = widgets::pill_width(painter, label).min(room);
    let rect = Rect::from_min_size(pos2(left.x, left.y - 12.0), vec2(width, 24.0));
    let scale = changing.map_or(1.0, |t| 0.86 + 0.14 * motion::spring(t));
    let transform = motion::scaled_about(rect.center(), scale);
    motion::paint_transformed(ui, transform, |_| {
        widgets::pill(painter, p, left, phase, label, room, drawn);
    });
    if let Some(t) = done {
        // Un anneau s'ouvre autour de la coche.
        let center = pos2(left.x + 13.0, left.y);
        let t = motion::ease_out((t * 1.6).min(1.0));
        let ring = Stroke::new(1.6 * (1.0 - t), p.done.gamma_multiply(1.0 - t));
        painter.circle_stroke(center, 6.0 + 9.0 * t, ring);
    }
    rect
}

/// Un agent est au travail. À chaque nouvelle, le point bat trois fois.
pub fn live_dot(painter: &Painter, p: &theme::Palette, center: Pos2, arriving: Option<f32>) {
    painter.circle_filled(center, 6.0, p.run_soft);
    painter.circle_filled(center, 3.0, p.run);
    if let Some(t) = arriving {
        let beat = (t * 3.0).fract();
        let ring = Stroke::new(1.5, p.run.gamma_multiply(0.7 * (1.0 - beat)));
        painter.circle_stroke(center, 3.0 + 9.0 * motion::ease_out(beat), ring);
    }
}

/// Une lueur traverse la ligne de gauche à droite.
fn sweep(painter: &Painter, rect: Rect, color: Color32, t: f32) {
    let t = motion::ease_out(t);
    let width = rect.width() * 0.45;
    let head = rect.left() + (rect.width() + width) * t;
    let strength = 0.2 * (1.0 - t).powf(0.6);
    let mut mesh = egui::Mesh::default();
    let clear = color.gamma_multiply(0.0);
    for (i, (x, c)) in [
        (head - width, clear),
        (head - width * 0.3, color.gamma_multiply(strength)),
        (head, clear),
    ]
    .into_iter()
    .enumerate()
    {
        mesh.colored_vertex(pos2(x, rect.top()), c);
        mesh.colored_vertex(pos2(x, rect.bottom()), c);
        if i > 0 {
            let at = 2 * i as u32;
            mesh.add_triangle(at - 2, at - 1, at);
            mesh.add_triangle(at - 1, at, at + 1);
        }
    }
    painter
        .with_clip_rect(painter.clip_rect().intersect(rect))
        .add(mesh);
}

/// Une capture qui remplit son cadre, coupée par le bas : le haut d'un écran dit ce que c'est.
pub fn thumbnail(painter: &Painter, p: &theme::Palette, rect: Rect, shown: &Shown, radius: u8) {
    painter.rect_filled(rect, radius, p.well);
    if let Shown::Ready(texture) = shown {
        let size = texture.resolution_vec2();
        let (tall, wide) = (size.y / size.x, rect.height() / rect.width());
        let uv = if tall > wide {
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, wide / tall))
        } else {
            let half = tall / wide / 2.0;
            Rect::from_min_max(pos2(0.5 - half, 0.0), pos2(0.5 + half, 1.0))
        };
        let brush =
            egui::epaint::RectShape::filled(rect, CornerRadius::same(radius), Color32::WHITE)
                .with_texture(texture.id(), uv);
        painter.add(brush);
    } else {
        let size = (rect.height() * 0.6).min(20.0);
        Icon::Image.paint(painter, rect.center(), size, p.off, 0.0);
    }
    painter.rect_stroke(rect, radius, Stroke::new(1.0, p.line), StrokeKind::Outside);
}

fn empty(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState) {
    let p = cx.p;
    let rect = ui.max_rect();
    let slot = project.slot;
    let filter = &project.view.filter;
    let (title, text) = if filter.count() > 0 {
        ("app.nothing_filtered", "app.nothing_filtered_help")
    } else if filter.is_active() {
        ("app.nothing_found", "app.nothing_found_help")
    } else {
        ("app.no_task", "app.no_task_help")
    };
    let filtering = filter.is_active();
    let area = Rect::from_center_size(rect.center() - vec2(0.0, 30.0), vec2(380.0, 170.0));
    widgets::within(ui, area.intersect(rect), "empty", |ui| {
        ui.vertical_centered(|ui| {
            widgets::paragraph(ui, cx.tr(title), theme::semibold(16.0), p.ink);
            widgets::paragraph(ui, cx.tr(text), theme::regular(BODY), p.soft);
            ui.add_space(10.0);
            if filtering {
                if Button::new(cx.tr("app.clear_filters"), Look::Edged)
                    .show(ui)
                    .clicked()
                {
                    cx.play(Cue::Press);
                    cx.change_view(slot, View::clear_filter);
                }
            } else {
                first_task(ui, cx, slot);
            }
        });
    });
}

/// Sur un projet vide, le champ d'ajout est au milieu de l'écran.
fn first_task(ui: &mut Ui, cx: &mut Cx<'_>, slot: u64) {
    let band = BandKind::Group(String::new());
    let key = format!("add:{slot}:{}", band.key());
    let (rect, _) = ui.allocate_exact_size(vec2(320.0, 38.0), Sense::hover());
    let mut text = cx.screen.draft(&key).clone();
    let name = cx.tr("app.first_task");
    let field = Field {
        id: add_field(slot, &band),
        name,
        hint: name,
        framed: true,
        icon: None,
        right: 0.0,
    };
    let (_, entered) = field.show(ui, rect, &mut text);
    let title = text.trim().to_owned();
    *cx.screen.draft(&key) = text;
    if entered && !title.is_empty() {
        cx.screen.draft(&key).clear();
        cx.push(Action::NewTask { slot, band, title });
    }
}
