//! Le haut d'un projet : son nom, ses vues, ses outils, et les filtres posés.

use crate::{
    icons::Icon,
    motion,
    rows::{BandKind, Column, DueFilter, Filter, GroupBy, Tab},
    said::{phase_key, priority_key},
    sheet::add_field,
    snapshot::Snapshot,
    state::{Cx, MenuKind, ProjectState},
    theme::{self},
    widgets::{self, Button, Field, Look},
};
use egui::{Id, Key, Modifiers, Rect, Ui, pos2, vec2};
use trackstorm_core::{Author, Phase, Priority};
use trackstorm_i18n::Lang;
use trackstorm_sound::Cue;

pub fn due_key(due: DueFilter) -> &'static str {
    match due {
        DueFilter::Late => "app.due_late",
        DueFilter::Soon => "app.due_soon",
        DueFilter::None => "app.due_none",
    }
}

pub fn group_by_key(by: GroupBy) -> &'static str {
    match by {
        GroupBy::Group => "app.by_group",
        GroupBy::Phase => "app.by_phase",
        GroupBy::Owner => "app.by_owner",
    }
}

/// Dessine l'en-tête et rend sa hauteur.
pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState, rect: Rect) -> f32 {
    let p = cx.p;
    let view = &project.view;
    let slot = project.slot;
    let wide = rect.width() > 940.0;
    let words = rect.width() > 700.0;
    let pad = if rect.width() > 500.0 { 18.0 } else { 12.0 };
    let row = |n: f32| rect.top() + 28.0 + n * 42.0;
    let base = Id::unique("header").with(slot);

    // À droite, toujours : ajouter une tâche.
    let new = Button::new(cx.tr("app.new_task"), Look::Main)
        .icon(Icon::Plus)
        .text_if(rect.width() > 380.0);
    let mut right = rect.right() - 14.0;
    let width = new.width(ui);
    let place = Rect::from_min_size(pos2(right - width, row(0.0) - 16.0), vec2(width, 32.0));
    if new.show_at(ui, place, base.with("new")).clicked() {
        start_task(cx, project);
    }
    right -= width + 12.0;

    let tabs = [Tab::Sheet, Tab::Board, Tab::Feed, Tab::Plan];
    let keys = [
        "app.tab_sheet",
        "app.tab_board",
        "app.tab_feed",
        "app.tab_plan",
    ];
    let labels = keys.map(|k| cx.tr(k));
    let tabs_width = widgets::segmented_width(ui, &labels);
    let title = theme::semibold(18.0);
    let left = rect.left() + pad;
    let full = widgets::line(ui.painter(), project.name(), title.clone(), p.ink, 420.0);
    let full = full.size().x;
    let measure =
        |ui: &Ui, tools: &[Tool]| tools.iter().map(|t| t.width(ui)).sum::<f32>() + SEARCH + 8.0;
    let mut list = tools(cx, project, words);
    let mut tools_width = measure(ui, &list);
    let spare = |tools_width: f32| right - left - tabs_width - tools_width - 40.0;
    // Le nom du projet passe avant les mots des boutons.
    if wide && spare(tools_width) < full {
        list = tools(cx, project, false);
        tools_width = measure(ui, &list);
    }
    let tools = list;

    let mut line = 0.0;
    let room = if wide {
        spare(tools_width).max(90.0)
    } else {
        right - left
    };
    let at = pos2(left, row(0.0));
    let end = widgets::put_text(ui.painter(), at, project.name(), title, p.ink, room);
    let mut x = if wide { end + 16.0 } else { left };
    if !wide {
        line = 1.0;
        right = rect.right() - 14.0;
    }
    let place = Rect::from_min_size(pos2(x, row(line) - 16.0), vec2(tabs_width, 32.0));
    let chosen = tabs.iter().position(|t| *t == view.tab).unwrap_or(0);
    let name = cx.tr("app.views");
    let picked = widgets::within(ui, place.expand(3.0), "tabs", |ui| {
        ui.advance_cursor_after_rect(Rect::from_min_size(
            place.min - vec2(3.0, 3.0),
            vec2(0.0, 0.0),
        ));
        ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
            widgets::segmented(ui, cx.lang, base.with("tabs"), name, &labels, chosen)
        })
        .inner
    });
    if let Some(i) = picked {
        cx.play(Cue::Press);
        let tab = tabs[i];
        cx.change_view(slot, move |view| view.tab = tab);
    }
    x += tabs_width;
    // Rien à filtrer ni à chercher dans ces deux-là.
    if matches!(view.tab, Tab::Feed | Tab::Plan) {
        return row(line) + 28.0 - rect.top();
    }
    if right - x < tools_width {
        line += 1.0;
        right = left + tools_width;
    }

    // De droite à gauche.
    let mut x = right;
    for tool in tools.into_iter().rev() {
        let width = tool.width(ui);
        x -= width;
        let place = Rect::from_min_size(pos2(x, row(line) - 16.0), vec2(width, 32.0));
        let id = base.with(tool.key);
        if tool.button.show_at(ui, place, id).clicked() {
            match tool.menu {
                Some(menu) => cx.open_menu(ui.ctx(), slot, menu, place),
                None => {
                    cx.play(Cue::Press);
                    cx.change_view(slot, |view| view.sort = None);
                }
            }
        }
    }
    let place = Rect::from_min_size(pos2(x - SEARCH - 6.0, row(line) - 16.0), vec2(SEARCH, 32.0));
    search(ui, cx, project, place);
    let mut bottom = row(line) + 28.0;
    if view.filter.count() > 0 {
        bottom = chips(ui, cx, project, rect, bottom);
    }
    bottom - rect.top()
}

const SEARCH: f32 = 156.0;

struct Tool<'a> {
    key: &'static str,
    button: Button<'a>,
    /// `None` : enlève le tri.
    menu: Option<MenuKind>,
}

impl Tool<'_> {
    fn width(&self, ui: &Ui) -> f32 {
        self.button.width(ui)
    }
}

fn tools(cx: &Cx<'_>, project: &ProjectState, words: bool) -> Vec<Tool<'static>> {
    let view = &project.view;
    let mut tools = Vec::new();
    let button = |key: &'static str, icon| {
        Button::new(cx.tr(key), Look::Plain)
            .icon(icon)
            .text_if(words)
    };
    if let (Tab::Sheet, Some((column, _))) = (view.tab, view.sort) {
        let key = sort_key(column);
        tools.push(Tool {
            key: "sort",
            button: Button::new(cx.tr(key), Look::Plain)
                .icon(Icon::Close)
                .name(cx.tr("app.unsort")),
            menu: None,
        });
    }
    tools.push(Tool {
        key: "filter",
        button: button("app.filter", Icon::Filter).badge(view.filter.count()),
        menu: Some(MenuKind::Filter),
    });
    if view.tab == Tab::Sheet {
        tools.push(Tool {
            key: "group",
            button: button(group_by_key(view.group_by), Icon::Group),
            menu: Some(MenuKind::GroupBy),
        });
        tools.push(Tool {
            key: "columns",
            button: button("app.columns", Icon::Columns),
            menu: Some(MenuKind::Columns),
        });
    }
    tools
}

fn sort_key(column: Column) -> &'static str {
    match column {
        Column::Title => "app.sorted_title",
        Column::Phase => "app.sorted_phase",
        Column::Owner => "app.sorted_owner",
        Column::Branch => "app.sorted_branch",
        Column::News => "app.sorted_news",
        Column::Priority => "app.sorted_priority",
        Column::Progress => "app.sorted_progress",
        Column::Images => "app.sorted_images",
        Column::Due => "app.sorted_due",
        Column::Reference => "app.sorted_reference",
    }
}

pub fn search_field(slot: u64) -> Id {
    Id::unique("search").with(slot)
}

fn search(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState, rect: Rect) {
    let slot = project.slot;
    let id = search_field(slot);
    let mut text = project.view.filter.text.clone();
    let field = Field {
        id,
        name: cx.tr("app.search_task"),
        hint: cx.tr("app.search"),
        framed: false,
        icon: Some(Icon::Search),
        right: if text.is_empty() { 0.0 } else { 22.0 },
    };
    let (response, _) = field.show(ui, rect, &mut text);
    let mut clear = response.has_focus() && ui.input(|i| i.key_pressed(Key::Escape));
    if !text.is_empty() {
        let center = pos2(rect.right() - 16.0, rect.center().y);
        let rect = Rect::from_center_size(center, vec2(22.0, 22.0));
        let name = cx.tr("app.clear_search");
        clear |= widgets::icon_button(ui, rect, id.with("clear"), Icon::Close, name).clicked();
    }
    if clear {
        text.clear();
    }
    if text != project.view.filter.text {
        cx.change_view(slot, move |view| view.filter.text = text);
    }
    // Le raccourci que tout le monde essaie.
    let find = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F));
    if find {
        cx.screen.focus = Some(id);
    }
}

/// Mène au champ d'ajout de la feuille, où qu'on soit.
pub fn start_task(cx: &mut Cx<'_>, project: &ProjectState) {
    cx.play(Cue::Press);
    let slot = project.slot;
    let band = project.sheet.rows.iter().find_map(|row| match row {
        crate::rows::Row::Add(kind) => Some(kind.clone()),
        _ => None,
    });
    let reachable = band.is_some()
        && project.view.group_by == GroupBy::Group
        && !project.view.filter.is_active();
    let band = band.filter(|_| reachable);
    let band = band.unwrap_or_else(|| {
        let groups = project.snapshot.iter().flat_map(|s| s.project.all_tasks());
        let first = groups
            .filter(|t| t.parent.is_none())
            .min_by_key(|t| t.number);
        BandKind::Group(first.map_or(String::new(), |t| t.group.clone()))
    });
    cx.screen.focus = Some(add_field(slot, &band));
    let key = band.key();
    cx.change_view(slot, move |view| {
        view.tab = Tab::Sheet;
        view.group_by = GroupBy::Group;
        view.clear_filter();
        view.closed.remove(&key);
    });
}

/// Un filtre posé, et comment l'enlever.
enum Chip {
    Phase(Phase),
    Owner(Option<Author>),
    Priority(Priority),
    Tag(String),
    Due(DueFilter),
}

impl Chip {
    fn all(filter: &Filter) -> Vec<Self> {
        let phases = filter.phases.iter().map(|p| Self::Phase(*p));
        let owners = filter.owners.iter().cloned().map(Self::Owner);
        let priorities = filter.priorities.iter().map(|p| Self::Priority(*p));
        let tags = filter.tags.iter().cloned().map(Self::Tag);
        let due = filter.due.iter().map(|d| Self::Due(*d));
        phases
            .chain(owners)
            .chain(priorities)
            .chain(tags)
            .chain(due)
            .collect()
    }

    fn text(&self, lang: Lang, snapshot: Option<&Snapshot>) -> String {
        match self {
            Self::Phase(phase) => lang.tr(phase_key(*phase)).to_owned(),
            Self::Owner(None) => lang.tr("app.nobody").to_owned(),
            Self::Owner(Some(who)) => snapshot.map_or(String::new(), |s| s.short_name(who)),
            Self::Priority(priority) => {
                let value = lang.tr(priority_key(*priority)).to_lowercase();
                lang.tr_with("app.priority_is", &[("value", &value)])
            }
            Self::Tag(tag) => format!("#{tag}"),
            Self::Due(due) => lang.tr(due_key(*due)).to_owned(),
        }
    }

    fn remove(&self, filter: &mut Filter) {
        match self {
            Self::Phase(x) => filter.phases.remove(x),
            Self::Owner(x) => filter.owners.remove(x),
            Self::Priority(x) => filter.priorities.remove(x),
            Self::Tag(x) => filter.tags.remove(x),
            Self::Due(x) => filter.due.remove(x),
        };
    }
}

fn chips(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState, rect: Rect, top: f32) -> f32 {
    let p = cx.p;
    let slot = project.slot;
    let left = rect.left() + 18.0;
    let right = rect.right() - 14.0;
    let (mut x, mut y) = (left, top);
    let base = Id::unique("chips").with(slot);
    let font = theme::medium(12.5);
    for chip in Chip::all(&project.view.filter) {
        let text = chip.text(cx.lang, project.snapshot.as_deref());
        let galley = widgets::line(ui.painter(), &text, font.clone(), p.run, 200.0);
        let width = galley.size().x + 37.0;
        if x + width > right && x > left {
            (x, y) = (left, y + 34.0);
        }
        let id = base.with(&text);
        let real = Rect::from_min_size(pos2(x, y), vec2(width, 28.0));
        let shown = motion::glide(ui.ctx(), id, x - left) + left;
        let t = motion::appearance_progress(ui.ctx(), id, 0.2);
        let name = cx.tr_with("app.remove_filter", &[("name", &text)]);
        let response = widgets::area(ui, real, id.with("chip"), &name);
        let rect = Rect::from_min_size(pos2(shown, y), real.size());
        let hover = motion::hover_progress(&response);
        let scale = motion::scaled_about(rect.center(), 0.9 + 0.1 * motion::spring(t));
        motion::paint_transformed(ui, scale, |ui| {
            let mut painter = ui.painter().clone();
            painter.set_opacity(painter.opacity() * t);
            painter.rect_filled(rect, 14.0, p.run_soft);
            painter.rect_filled(rect, 14.0, p.run.gamma_multiply(0.1 * hover));
            let end = widgets::put(&painter, pos2(rect.left() + 11.0, rect.center().y), galley);
            let center = pos2(end + 12.0, rect.center().y);
            Icon::Close.paint(&painter, center, 10.0, p.run, 0.0);
        });
        widgets::focus_ring(ui, &response, 14);
        if response.clicked() {
            cx.play(Cue::Press);
            cx.change_view(slot, move |view| chip.remove(&mut view.filter));
        }
        x += width + 6.0;
    }
    let clear = Button::new(cx.tr("app.clear_filters"), Look::Plain);
    let width = clear.width(ui);
    if x + width > right && x > left {
        (x, y) = (left, y + 34.0);
    }
    let place = Rect::from_min_size(pos2(x, y - 1.0), vec2(width, 30.0));
    if clear.show_at(ui, place, base.with("clear")).clicked() {
        cx.play(Cue::Press);
        cx.change_view(slot, |view| {
            let text = std::mem::take(&mut view.filter.text);
            view.clear_filter();
            view.filter.text = text;
        });
    }
    y + 38.0
}
