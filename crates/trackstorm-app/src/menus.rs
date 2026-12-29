//! Les menus qui s'ouvrent depuis une cellule ou un bouton. Un seul à la fois, posé contre ce qui
//! l'a ouvert.

use crate::{
    ask,
    card::closer_key,
    git,
    header::{due_key, group_by_key},
    icons::{Icon, phase_glyph, priority_bars},
    motion,
    rows::{Column, DueFilter, GroupBy, Lane, View},
    said::{phase_key, priority_key, priority_level},
    settings::{SoundChoice, ThemeChoice},
    sheet::{self, column_key, human, update},
    snapshot::Snapshot,
    state::{Action, Cx, Dialog, MenuKind, OpenMenu, ProjectState, Prompt},
    theme::{self, BODY, SMALL},
    when,
    widgets::{self, Field},
    worker::Slot,
};
use egui::{
    Align2, Id, Key, LayerId, Popup, PopupCloseBehavior, PopupKind, Rect, RectAlign, Response,
    Role, ScrollArea, Sense, Ui, WidgetInfo, pos2, vec2,
};
use std::collections::BTreeSet;
use trackstorm_core::{
    Actor, Author, ClosingPolicy, Command, Phase, Presence, Priority, Status, Task, TaskId,
    TaskPatch, github_branch_page, repository_label, suggested_branch,
};
use trackstorm_i18n::Lang;
use trackstorm_sound::{Cue, Sound};
use trackstorm_text::{Phrases, policy_text};

const WIDTH: f32 = 276.0;
const TALLEST: f32 = 640.0;

/// Dessin à gauche d'une option.
enum Lead<'a> {
    None,
    Icon(Icon),
    Phase(Phase),
    Priority(Priority),
    Who(&'a Snapshot, Author),
}

/// Ce qu'une personne peut faire de l'état d'une tâche : jamais un état choisi librement.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    /// L'état où il mène.
    pub to: Phase,
    label: &'static str,
    gesture: Gesture,
}

#[derive(Clone, Copy, Debug)]
enum Gesture {
    Claim,
    Approve,
    /// Ouvre la fiche, où tout est déjà écrit.
    Open,
    /// Ouvre la fiche sur le texte à donner à un agent.
    Relay,
    /// Ouvre la fiche sur une question : un motif, ce qui a été fait…
    Ask(Prompt),
}

/// Les gestes permis sur l'état de `task`, du plus courant au plus rare.
pub fn steps(cx: &Cx<'_>, project: &ProjectState, snapshot: &Snapshot, task: &Task) -> Vec<Step> {
    let rules = &snapshot.project;
    let mine = matches!(task.owner().map(|p| &p.who), Some(Author::Human(n)) if n == cx.me);
    let mut list = Vec::new();
    let mut can = |to, label, gesture| list.push(Step { to, label, gesture });
    match rules.phase(task, cx.moment(project).now) {
        Phase::Todo => {
            if rules.obstacles_to_start(task).is_empty() {
                can(Phase::InProgress, "app.i_do_it", Gesture::Claim);
            }
            can(Phase::InProgress, "app.give_to_agent", Gesture::Relay);
            let finish = Gesture::Ask(Prompt::Finish);
            can(Phase::Done, "app.already_done", finish);
        }
        Phase::InProgress => {
            can(Phase::Done, "app.finished", Gesture::Ask(Prompt::Finish));
            if mine {
                can(Phase::Todo, "app.give_back", Gesture::Ask(Prompt::Release));
            }
        }
        Phase::Review => {
            if rules.obstacles_to_close(task).is_empty() {
                can(Phase::Done, "app.approve", Gesture::Approve);
            }
            let back = Gesture::Ask(Prompt::SendBack);
            can(Phase::InProgress, "app.something_missing", back);
        }
        Phase::Question => can(Phase::InProgress, "app.answer_question", Gesture::Open),
        Phase::Stopped => {
            can(Phase::InProgress, "app.relaunch", Gesture::Relay);
            can(Phase::InProgress, "app.i_do_it", Gesture::Claim);
            let finish = Gesture::Ask(Prompt::Finish);
            can(Phase::Done, "app.already_done", finish);
        }
        Phase::Done | Phase::Cancelled => {
            can(Phase::Todo, "app.reopen", Gesture::Ask(Prompt::Reopen));
        }
    }
    if task.status.is_open() {
        let cancel = Gesture::Ask(Prompt::Cancel);
        can(Phase::Cancelled, "app.cancel_task", cancel);
    }
    list
}

impl Step {
    pub fn take(self, cx: &mut Cx<'_>, slot: Slot, task: &Task) {
        match self.gesture {
            Gesture::Claim => cx.run(slot, ask::claim(task), Cue::Press),
            Gesture::Approve => ask::approve(cx, slot, task),
            Gesture::Open => cx.push(Action::Open(slot, task.id)),
            Gesture::Relay => {
                cx.push(Action::Open(slot, task.id));
                cx.screen.relay = Some(task.id);
            }
            Gesture::Ask(prompt) => {
                cx.push(Action::Open(slot, task.id));
                ask::open_prompt(cx, slot, task, prompt);
            }
        }
    }
}

struct Menu<'a, 'b, 'c> {
    ui: &'a mut Ui,
    cx: &'a mut Cx<'b>,
    base: Id,
    close: bool,
    project: &'c ProjectState,
}

pub fn show(ui: &Ui, cx: &mut Cx<'_>, projects: &[ProjectState]) {
    let Some(menu) = cx.screen.menu.clone() else {
        return;
    };
    let Some(project) = projects
        .iter()
        .find(|p| p.slot == menu.slot)
        .or(projects.first())
    else {
        return settings_without_project(ui, cx, menu);
    };
    draw(ui, cx, &menu, Some(project));
}

fn settings_without_project(ui: &Ui, cx: &mut Cx<'_>, menu: OpenMenu) {
    if menu.kind == MenuKind::Settings {
        draw(ui, cx, &menu, None);
    } else {
        cx.screen.menu = None;
    }
}

fn draw(ui: &Ui, cx: &mut Cx<'_>, menu: &OpenMenu, project: Option<&ProjectState>) {
    let ctx = ui.ctx().clone();
    let p = cx.p;
    let id = Id::unique("menu").with(menu.since);
    let mut open = true;
    let mut close = false;
    let width = if menu.kind == MenuKind::Settings {
        348.0
    } else {
        WIDTH
    };
    let title = title(cx, menu);
    let popup = Popup::new(id, ctx.clone(), menu.anchor, LayerId::background())
        .kind(PopupKind::Menu)
        .align(RectAlign::BOTTOM_START)
        .align_alternatives(&[
            RectAlign::BOTTOM_END,
            RectAlign::TOP_START,
            RectAlign::TOP_END,
            RectAlign::RIGHT_START,
            RectAlign::LEFT_START,
        ])
        .gap(4.0)
        .width(width)
        .open_bool(&mut open)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .accessible_name(title.clone())
        .frame(egui::Frame::NONE);
    popup.show(|ui| {
        // Le menu sort de la cellule qu'on vient de toucher.
        let t = motion::appearance_progress(ui.ctx(), id, motion::OPEN);
        let origin = pos2(menu.anchor.left() + 20.0, menu.anchor.bottom());
        ui.set_opacity(motion::ease_out(t));
        motion::paint_transformed(ui, motion::opening(origin, t), |ui| {
            let frame = egui::Frame::new()
                .fill(p.lift)
                .stroke(p.rim())
                .shadow(p.float())
                .corner_radius(12)
                .inner_margin(5);
            frame.show(ui, |ui| {
                ui.set_width(width - 10.0);
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let tall = (ui.ctx().content_rect().height() - 130.0).min(TALLEST);
                // Une zone flottante se limite d'elle-même à 400 points. Avant le titre : egui
                // reprend ensuite l'écriture en haut, et le recouvrirait.
                ui.set_max_height(tall + 30.0);
                caption(ui, cx, &title, false);
                ScrollArea::vertical()
                    .max_height(tall)
                    .content_margin(0.0)
                    .show(ui, |ui| match project {
                        Some(project) => {
                            let mut menu_ui = Menu {
                                ui,
                                cx,
                                base: id,
                                close: false,
                                project,
                            };
                            menu_ui.content(menu);
                            close = menu_ui.close;
                        }
                        None => settings(ui, cx, id),
                    });
            });
        });
    });
    // Un menu ouvert au clavier se parcourt aussitôt au clavier.
    if ctx.input(|i| i.key_pressed(Key::Tab)) && ctx.memory(|m| m.focused().is_none()) {
        cx.screen.focus = Some(id.with(0usize));
    }
    let same = cx
        .screen
        .menu
        .as_ref()
        .is_some_and(|m| m.since == menu.since);
    if (close || !open) && same {
        cx.screen.menu = None;
    }
}

fn title(cx: &Cx<'_>, menu: &OpenMenu) -> String {
    let key = match &menu.kind {
        MenuKind::Phase(_) | MenuKind::Move(..) => "app.change_phase",
        MenuKind::Owner(_) => "app.assign_to",
        MenuKind::Priority(_) => "column.priority",
        MenuKind::Due(_) => "column.due",
        MenuKind::Group(_) => "field.group",
        MenuKind::Tags(_) => "app.tags",
        MenuKind::Branch(_) => "column.branch",
        MenuKind::Task(_) => "app.task",
        MenuKind::GroupBy => "app.group_by",
        MenuKind::Columns => "app.shown_columns",
        MenuKind::Filter => "app.filter_phase",
        MenuKind::Settings => "app.settings",
        MenuKind::Project(_) => "app.project",
    };
    cx.tr(key).to_owned()
}

fn rule(ui: &mut Ui, cx: &Cx<'_>) {
    ui.add_space(5.0);
    let y = ui.cursor().top();
    let left = ui.min_rect().left();
    let x = egui::Rangef::new(left, left + ui.available_width());
    ui.painter().hline(x, y, egui::Stroke::new(1.0, cx.p.line));
    ui.add_space(5.0);
}

fn caption(ui: &mut Ui, cx: &Cx<'_>, text: &str, line: bool) {
    let width = ui.available_width();
    if line {
        rule(ui, cx);
    }
    let (rect, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
    let left = pos2(rect.left() + 9.0, rect.center().y);
    let font = theme::regular(SMALL);
    widgets::put_text(ui.painter(), left, text, font, cx.p.soft, width - 18.0);
}

/// Une option : son dessin, son nom, une précision, et une coche si elle est choisie.
#[allow(clippy::too_many_arguments)]
fn option(
    ui: &mut Ui,
    cx: &Cx<'_>,
    id: Id,
    lead: Lead<'_>,
    label: &str,
    hint: &str,
    on: Option<bool>,
) -> Response {
    let p = cx.p;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| match on {
        Some(on) => WidgetInfo::selected(Role::CheckBox, true, on, label),
        None => WidgetInfo::labeled(Role::Button, true, label),
    });
    let painter = ui.painter();
    if response.hovered() || response.has_focus() {
        painter.rect_filled(rect, 8, p.over);
    }
    let y = rect.center().y;
    let mut x = rect.left() + 9.0;
    match lead {
        Lead::None => {}
        Lead::Icon(icon) => {
            icon.paint(painter, pos2(x + 7.0, y), 14.0, p.soft, 0.0);
            x += 24.0;
        }
        Lead::Phase(phase) => {
            phase_glyph(
                painter,
                pos2(x + 7.0, y),
                phase,
                p.glyph(phase),
                p.lift,
                1.0,
                1.0,
            );
            x += 24.0;
        }
        Lead::Priority(priority) => {
            let level = priority_level(priority);
            let ink = if level > 2 { p.ink } else { p.soft };
            priority_bars(painter, pos2(x + 7.0, y), level, ink, p.track);
            x += 24.0;
        }
        Lead::Who(snapshot, who) => {
            widgets::avatar(painter, p, pos2(x + 11.0, y), 22.0, snapshot, &who);
            x += 32.0;
        }
    }
    let mut right = rect.right() - 9.0;
    if on == Some(true) {
        Icon::Check.paint(painter, pos2(right - 7.0, y), 14.0, p.ink, 0.0);
        right -= 22.0;
    }
    // Le nom passe avant la précision, qui disparaît plutôt que de le couper.
    let label_width = widgets::line(painter, label, theme::regular(BODY), p.ink, 400.0)
        .size()
        .x;
    let hint = widgets::line(painter, hint, theme::regular(SMALL), p.soft, 130.0);
    if hint.size().x > 0.0 && label_width + hint.size().x + 10.0 < right - x {
        right -= hint.size().x;
        widgets::put(painter, pos2(right, y), hint);
        right -= 8.0;
    }
    widgets::put_text(
        painter,
        pos2(x, y),
        label,
        theme::regular(BODY),
        p.ink,
        right - x,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn note(ui: &mut Ui, cx: &Cx<'_>, text: &str) {
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(9, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            widgets::paragraph(ui, text, theme::regular(SMALL), cx.p.soft);
        });
}

impl Menu<'_, '_, '_> {
    fn content(&mut self, menu: &OpenMenu) {
        let snapshot = self.project.snapshot.clone();
        let Some(snapshot) = snapshot.as_deref() else {
            if let MenuKind::Project(_) = menu.kind {
                self.broken_project();
            } else if menu.kind == MenuKind::Settings {
                settings(self.ui, self.cx, self.base);
            } else {
                self.close = true;
            }
            return;
        };
        let task = |id: &TaskId| snapshot.project.task(*id);
        match &menu.kind {
            MenuKind::Phase(id) => match task(id) {
                Some(task) => self.phase(snapshot, task, None),
                None => self.close = true,
            },
            MenuKind::Move(id, lane) => match task(id) {
                Some(task) => self.phase(snapshot, task, Some(*lane)),
                None => self.close = true,
            },
            MenuKind::Task(id) => match task(id) {
                Some(task) => self.task(snapshot, task),
                None => self.close = true,
            },
            MenuKind::Tags(id) => match task(id) {
                Some(task) => self.tags(snapshot, task),
                None => self.close = true,
            },
            MenuKind::Branch(id) => match task(id) {
                Some(task) => self.branch(snapshot, task),
                None => self.close = true,
            },
            MenuKind::Owner(ids) => self.owner(snapshot, ids),
            MenuKind::Priority(ids) => self.priority(snapshot, ids),
            MenuKind::Due(ids) => self.due(snapshot, ids, menu),
            MenuKind::Group(ids) => self.group(snapshot, ids),
            MenuKind::GroupBy => self.group_by(),
            MenuKind::Columns => self.columns(),
            MenuKind::Filter => self.filter(snapshot),
            MenuKind::Settings => settings(self.ui, self.cx, self.base),
            MenuKind::Project(_) => self.project(snapshot),
        }
    }

    fn slot(&self) -> u64 {
        self.project.slot
    }

    /// Une option numérotée ; vrai si on la choisit.
    fn pick(
        &mut self,
        n: usize,
        lead: Lead<'_>,
        label: &str,
        hint: &str,
        on: Option<bool>,
    ) -> bool {
        option(self.ui, self.cx, self.base.with(n), lead, label, hint, on).clicked()
    }

    /// Enregistre un changement et referme.
    fn run(&mut self, commands: Vec<Command>, cue: Cue) {
        self.close = true;
        if commands.is_empty() {
            return;
        }
        let slot = self.slot();
        self.cx.push(Action::Do {
            slot,
            commands,
            sound: Some(Sound::new(cue)),
            draft: None,
        });
    }

    fn view(&mut self, change: impl FnOnce(&mut View) + 'static) {
        let slot = self.slot();
        self.cx.play(Cue::Press);
        self.cx.change_view(slot, change);
    }

    // --- État ---

    /// Les gestes permis ; `lane` ne garde que ceux qui mènent à cette colonne du Kanban.
    fn phase(&mut self, snapshot: &Snapshot, task: &Task, lane: Option<Lane>) {
        let slot = self.slot();
        let lang = self.cx.lang;
        let kept = steps(self.cx, self.project, snapshot, task)
            .into_iter()
            .filter(|step| lane.is_none_or(|lane| lane.holds(step.to)));
        for (i, step) in kept.enumerate() {
            let (label, state) = (lang.tr(step.label), lang.tr(phase_key(step.to)));
            if self.pick(i + 1, Lead::Phase(step.to), label, state, None) {
                self.close = true;
                step.take(self.cx, slot, task);
            }
        }
    }

    // --- Autres gestes sur une tâche ---

    fn task(&mut self, snapshot: &Snapshot, task: &Task) {
        let slot = self.slot();
        let lang = self.cx.lang;
        let tr = |key| lang.tr(key);
        if self.pick(1, Lead::Icon(Icon::Pencil), tr("app.rename"), "F2", None) {
            self.close = true;
            sheet::start_renaming(self.cx, task);
            let open = self.cx.screen.open == Some((slot, task.id));
            self.cx.screen.renaming_in_card = open;
        }
        if self.pick(2, Lead::Icon(Icon::Copy), tr("app.copy_prompt"), "", None) {
            self.close = true;
            self.cx.play(Cue::Press);
            let phrases = Phrases {
                lang: self.cx.lang,
                project: &snapshot.project,
            };
            self.cx.push(Action::Copy(phrases.resume_prompt(task)));
        }
        let reference = snapshot.project.task_ref(task.id);
        let label = tr("app.copy_reference");
        if self.pick(3, Lead::Icon(Icon::Link), label, &reference, None) {
            self.close = true;
            self.cx.play(Cue::Press);
            self.cx.push(Action::Copy(reference));
        }
        if task.status.is_open()
            && self.pick(
                4,
                Lead::Phase(Phase::Cancelled),
                tr("app.cancel_task"),
                "",
                None,
            )
        {
            self.close = true;
            self.cx.push(Action::Open(slot, task.id));
            ask::open_prompt(self.cx, slot, task, Prompt::Cancel);
        }
        if !task.status.is_open()
            && self.pick(5, Lead::Phase(Phase::Todo), tr("app.reopen"), "", None)
        {
            self.close = true;
            self.cx.push(Action::Open(slot, task.id));
            ask::open_prompt(self.cx, slot, task, Prompt::Reopen);
        }
        let closer = snapshot.project.closer(task);
        note(self.ui, self.cx, tr(closer_key(closer)));
    }

    // --- Cellules, pour une ou plusieurs tâches ---

    /// La valeur commune, s'il y en a une.
    fn common<T: PartialEq>(
        snapshot: &Snapshot,
        ids: &[TaskId],
        read: impl Fn(&Task) -> T,
    ) -> Option<T> {
        let mut values = ids
            .iter()
            .filter_map(|id| snapshot.project.task(*id))
            .map(read);
        let first = values.next()?;
        values.all(|v| v == first).then_some(first)
    }

    fn patch(&mut self, snapshot: &Snapshot, ids: &[TaskId], patch: &TaskPatch) {
        let tasks = ids.iter().filter_map(|id| snapshot.project.task(*id));
        let commands = tasks.map(|task| update(task, patch.clone())).collect();
        self.run(commands, Cue::Press);
    }

    fn owner(&mut self, snapshot: &Snapshot, ids: &[TaskId]) {
        let now = self.cx.moment(self.project).now;
        let current = Self::common(snapshot, ids, |t| t.owner().map(|p| p.who.clone())).flatten();
        let mut chosen = None;
        let me = Author::Human(self.cx.me.to_owned());
        let on = Some(current.as_ref() == Some(&me));
        let label = self.cx.tr("app.me");
        if self.pick(1, Lead::Who(snapshot, me.clone()), label, "", on) {
            chosen = Some(human(self.cx.me));
        }
        let mut sessions: Vec<_> = snapshot
            .project
            .sessions
            .values()
            .filter(|s| s.presence(now) != Presence::Gone)
            .collect();
        sessions.sort_by_key(|s| std::cmp::Reverse(s.last_active));
        for (i, session) in sessions.iter().take(12).enumerate() {
            let who = Author::Agent(session.id);
            let name = snapshot.short_name(&who);
            let hint = session.model.as_deref().or(session.client.as_deref());
            let on = Some(current.as_ref() == Some(&who));
            let lead = Lead::Who(snapshot, who);
            if self.pick(i + 2, lead, &name, hint.unwrap_or(""), on) {
                chosen = Some(Actor::Agent(session.id));
            }
        }
        let text = if sessions.is_empty() {
            "app.no_agent_here"
        } else {
            "app.assign_help"
        };
        note(self.ui, self.cx, self.cx.lang.tr(text));
        if let Some(to) = chosen {
            let assignable = |id: &&TaskId| {
                let task = snapshot.project.task(**id);
                task.is_some_and(|t| matches!(t.status, Status::Todo | Status::InProgress))
            };
            let commands = ids.iter().filter(assignable).map(|task| Command::Assign {
                task: *task,
                to: to.clone(),
                reason: String::new(),
            });
            self.run(commands.collect(), Cue::Press);
        }
    }

    fn priority(&mut self, snapshot: &Snapshot, ids: &[TaskId]) {
        let current = Self::common(snapshot, ids, |t| t.priority);
        for (i, priority) in Priority::ALL.into_iter().enumerate() {
            let label = self.cx.tr(priority_key(priority));
            let on = Some(current == Some(priority));
            if self.pick(i + 1, Lead::Priority(priority), label, "", on) {
                let patch = TaskPatch {
                    priority: Some(priority),
                    ..TaskPatch::default()
                };
                self.patch(snapshot, ids, &patch);
            }
        }
    }

    fn due(&mut self, snapshot: &Snapshot, ids: &[TaskId], menu: &OpenMenu) {
        let now = self.cx.moment(self.project).now;
        let today = self.cx.zone.day(now);
        let current = Self::common(snapshot, ids, |t| t.due.clone()).flatten();
        let lang = self.cx.lang;
        let mut chosen = None;
        for (i, (key, days)) in [
            ("date.today", 0),
            ("date.tomorrow", 1),
            ("app.in_a_week", 7),
        ]
        .into_iter()
        .enumerate()
        {
            let day = when::plus(today, days);
            let on = Some(current.as_deref() == Some(&when::iso(day)));
            let hint = when::short_day(lang, day);
            if self.pick(i + 1, Lead::None, lang.tr(key), &hint, on) {
                chosen = Some(Some(day));
            }
        }
        let on = Some(current.is_none());
        if self.pick(4, Lead::None, lang.tr("app.nothing"), "", on) {
            chosen = Some(None);
        }
        let selected = current.as_deref().and_then(when::parse);
        let month = menu.month.or(selected).unwrap_or(today);
        match calendar(self.ui, self.cx, self.base, month, today, selected) {
            Some(Pick::Day(day)) => chosen = Some(Some(day)),
            Some(Pick::Month(month)) => {
                self.cx.play(Cue::Press);
                if let Some(menu) = &mut self.cx.screen.menu {
                    menu.month = Some(month);
                }
            }
            None => {}
        }
        if let Some(day) = chosen {
            let patch = TaskPatch {
                due: Some(day.map(when::iso)),
                ..TaskPatch::default()
            };
            self.patch(snapshot, ids, &patch);
        }
    }

    fn group(&mut self, snapshot: &Snapshot, ids: &[TaskId]) {
        let project = &snapshot.project;
        let current = Self::common(snapshot, ids, |t| project.group_of(t).to_owned());
        let mut tops: Vec<_> = project.all_tasks().filter(|t| t.parent.is_none()).collect();
        tops.sort_by_key(|t| t.number);
        let mut seen = BTreeSet::new();
        let groups = tops.into_iter().map(|t| t.group.as_str());
        let groups: Vec<_> = groups
            .filter(|g| !g.is_empty() && seen.insert(*g))
            .collect();
        let mut chosen = None;
        for (i, group) in groups.iter().enumerate() {
            let on = Some(current.as_deref() == Some(*group));
            if self.pick(i + 2, Lead::None, group, "", on) {
                chosen = Some((*group).to_owned());
            }
        }
        let on = Some(current.as_deref() == Some(""));
        if self.pick(1, Lead::None, self.cx.lang.tr("app.no_group"), "", on) {
            chosen = Some(String::new());
        }
        if let Some(name) = self.write("app.new_group") {
            chosen = Some(name);
        }
        if let Some(group) = chosen {
            let patch = TaskPatch {
                group: Some(group),
                ..TaskPatch::default()
            };
            self.patch(snapshot, ids, &patch);
        }
    }

    fn tags(&mut self, snapshot: &Snapshot, task: &Task) {
        let all = all_tags(snapshot);
        let mut patch = TaskPatch::default();
        for (i, tag) in all.iter().enumerate() {
            let on = task.tags.contains(tag);
            if self.pick(i + 1, Lead::None, tag, "", Some(on)) {
                let list = if on {
                    &mut patch.remove_tags
                } else {
                    &mut patch.add_tags
                };
                list.push(tag.clone());
            }
        }
        if let Some(tag) = self.write("app.new_tag") {
            patch.add_tags.push(tag);
        }
        if patch != TaskPatch::default() {
            self.patch(snapshot, &[task.id], &patch);
            // On en change souvent plusieurs d'affilée.
            self.close = false;
        }
    }

    fn branch(&mut self, snapshot: &Snapshot, task: &Task) {
        let project = &snapshot.project;
        let lang = self.cx.lang;
        let repository = project.repository().unwrap_or_default();
        let name = project.branch_of(task);
        let state = self.project.github.state(name).cloned();
        let page = github_branch_page(repository, name)
            .filter(|_| !name.is_empty() && state.as_ref().is_none_or(|s| s.exists));
        if let Some(page) = page
            && self.pick(1, Lead::Icon(Icon::Branch), lang.tr("git.see"), "", None)
        {
            self.follow(page);
        }
        let pull = state.as_ref().and_then(|s| s.pull_request.as_ref());
        if let (Some(pull), Some(state)) = (pull, &state) {
            let label = git::state_text(lang, state);
            if self.pick(2, Lead::Icon(Icon::Link), &label, "", None) {
                self.follow(format!("{repository}/pull/{}", pull.number));
            }
        }
        if !name.is_empty() && self.pick(3, Lead::Icon(Icon::Copy), lang.tr("git.copy"), "", None) {
            self.close = true;
            self.cx.play(Cue::Press);
            self.cx.push(Action::Copy(name.to_owned()));
        }
        if self.project.github.to_connect().is_some()
            && self.pick(4, Lead::Icon(Icon::Link), lang.tr("git.connect"), "", None)
        {
            self.close = true;
            git::open_connection(self.cx, self.project.slot);
        }
        // Le nom d'une branche terminée fait partie de ce qui a été fait.
        if !task.status.is_open() {
            return;
        }
        let mut chosen = None;
        let own = !task.branch.is_empty();
        if own && self.pick(5, Lead::Icon(Icon::Trash), lang.tr("git.remove"), "", None) {
            chosen = Some(String::new());
        }
        if !own {
            let name = suggested_branch(&project.prefix, task.number, &task.title);
            let hint = lang.tr("git.suggested");
            if self.pick(6, Lead::Icon(Icon::Plus), &name, hint, None) {
                chosen = Some(name);
            }
        }
        if let Some(name) = self.write("git.name") {
            chosen = Some(name);
        }
        let parent = task.parent.and_then(|id| project.task(id));
        if let Some(parent) = parent.filter(|_| !own && !name.is_empty()) {
            let text = lang.tr_with("git.inherited", &[("title", &parent.title)]);
            note(self.ui, self.cx, &text);
        } else if name.is_empty() {
            note(self.ui, self.cx, lang.tr("git.none"));
        }
        if let Some(branch) = chosen {
            let patch = TaskPatch {
                branch: Some(branch),
                ..TaskPatch::default()
            };
            self.patch(snapshot, &[task.id], &patch);
        }
    }

    /// Ouvre une page dans le navigateur.
    fn follow(&mut self, page: String) {
        self.close = true;
        self.cx.play(Cue::Press);
        self.ui.ctx().open_url(egui::OpenUrl::new_tab(page));
    }

    /// Un champ au bas du menu, pour une valeur qui n'existe pas encore.
    fn write(&mut self, key: &'static str) -> Option<String> {
        let name = self.cx.tr(key);
        self.ui.add_space(4.0);
        let size = vec2(self.ui.available_width(), 34.0);
        let (rect, _) = self.ui.allocate_exact_size(size, Sense::hover());
        let draft = format!("menu:{key}");
        let mut text = self.cx.screen.draft(&draft).clone();
        let field = Field {
            id: self.base.with(key),
            name,
            hint: name,
            framed: true,
            icon: None,
            right: 0.0,
        };
        let (_, entered) = field.show(self.ui, rect.shrink2(vec2(4.0, 1.0)), &mut text);
        let written = text.trim().to_owned();
        let done = entered && !written.is_empty();
        *self.cx.screen.draft(&draft) = if done { String::new() } else { text };
        self.ui.add_space(4.0);
        done.then_some(written)
    }

    // --- La vue ---

    fn group_by(&mut self) {
        let by = self.project.view.group_by;
        let all = [GroupBy::Group, GroupBy::Phase, GroupBy::Owner];
        for (i, wanted) in all.into_iter().enumerate() {
            let label = self.cx.tr(group_by_key(wanted));
            if self.pick(i + 1, Lead::None, label, "", Some(by == wanted)) {
                self.view(move |view| view.group_by = wanted);
                self.close = true;
            }
        }
    }

    fn columns(&mut self) {
        let snapshot = self.project.snapshot.clone();
        let columns = snapshot.iter().flat_map(|s| Column::of(&s.project));
        for (i, column) in columns.enumerate() {
            let on = !self.project.view.hidden.contains(&column);
            let label = self.cx.tr(column_key(column));
            if self.pick(i + 1, Lead::None, label, "", Some(on)) {
                self.view(move |view| {
                    if !view.hidden.remove(&column) {
                        view.hidden.insert(column);
                    }
                });
            }
        }
        if !self.project.view.widths.is_empty() {
            let label = self.cx.tr("app.reset_widths");
            if self.pick(20, Lead::Icon(Icon::Columns), label, "", None) {
                self.view(|view| view.widths.clear());
            }
        }
    }

    fn filter(&mut self, snapshot: &Snapshot) {
        let project = &snapshot.project;
        let now = self.cx.moment(self.project).now;
        let filter = &self.project.view.filter;
        let lang = self.cx.lang;
        let mut phases = [0usize; Phase::ALL.len()];
        let mut owners: Vec<(Option<Author>, usize)> = Vec::new();
        let mut priorities = [0usize; 4];
        for task in project.all_tasks() {
            phases[project.phase(task, now) as usize] += 1;
            priorities[task.priority as usize] += 1;
            let who = task.last_owner();
            match owners.iter_mut().find(|(o, _)| o.as_ref() == who) {
                Some((_, n)) => *n += 1,
                None => owners.push((who.cloned(), 1)),
            }
        }
        owners.sort_by_cached_key(|(who, _)| match who {
            Some(who) => (false, snapshot.short_name(who).to_lowercase()),
            None => (true, String::new()),
        });
        let mut n = 0;
        let mut row = |menu: &mut Self, lead: Lead<'_>, label: &str, count: usize, on: bool| {
            n += 1;
            menu.pick(n, lead, label, &count.to_string(), Some(on))
        };
        for phase in Phase::ALL {
            let count = phases[phase as usize];
            let on = filter.phases.contains(&phase);
            if count == 0 && !on {
                continue;
            }
            if row(
                self,
                Lead::Phase(phase),
                lang.tr(phase_key(phase)),
                count,
                on,
            ) {
                self.view(move |v| flip(&mut v.filter.phases, phase));
            }
        }
        caption(self.ui, self.cx, lang.tr("app.filter_owner"), true);
        for (who, count) in owners {
            let on = filter.owners.contains(&who);
            let (lead, name) = match &who {
                Some(who) => {
                    let name = snapshot.short_name(who);
                    (Lead::Who(snapshot, who.clone()), name)
                }
                None => (Lead::None, lang.tr("app.nobody").to_owned()),
            };
            if row(self, lead, &name, count, on) {
                self.view(move |v| flip(&mut v.filter.owners, who));
            }
        }
        caption(self.ui, self.cx, lang.tr("app.filter_priority"), true);
        for priority in Priority::ALL {
            let on = filter.priorities.contains(&priority);
            let count = priorities[priority as usize];
            let label = lang.tr(priority_key(priority));
            if row(self, Lead::Priority(priority), label, count, on) {
                self.view(move |v| flip(&mut v.filter.priorities, priority));
            }
        }
        caption(self.ui, self.cx, lang.tr("app.filter_due"), true);
        for due in [DueFilter::Late, DueFilter::Soon, DueFilter::None] {
            let on = filter.due.contains(&due);
            n += 1;
            if self.pick(n, Lead::None, lang.tr(due_key(due)), "", Some(on)) {
                self.view(move |v| flip(&mut v.filter.due, due));
            }
        }
        let tags = all_tags(snapshot);
        if tags.is_empty() {
            return;
        }
        caption(self.ui, self.cx, lang.tr("app.filter_tag"), true);
        for tag in tags {
            let on = filter.tags.contains(&tag);
            n += 1;
            if self.pick(n, Lead::None, &tag, "", Some(on)) {
                self.view(move |v| flip(&mut v.filter.tags, tag));
            }
        }
    }

    // --- Projet ---

    fn project(&mut self, snapshot: &Snapshot) {
        let slot = self.slot();
        let lang = self.cx.lang;
        let tr = |key| lang.tr(key);
        let mut dialog = None;
        if self.pick(1, Lead::Icon(Icon::Link), tr("app.connect_ai"), "", None) {
            dialog = Some(Dialog::ConnectAi(slot));
        }
        if self.pick(2, Lead::Icon(Icon::Pencil), tr("app.rename"), "", None) {
            dialog = Some(Dialog::RenameProject(slot));
            let name = snapshot.project.name.clone();
            *self.cx.screen.draft("project-name") = name;
            self.cx.screen.focus = Some(crate::dialogs::name_field());
        }
        let label = tr("field.repository");
        let known = snapshot.project.repository().map(repository_label);
        let known = known.unwrap_or_default();
        if self.pick(5, Lead::Icon(Icon::Branch), label, known, None) {
            self.close = true;
            self.cx.play(Cue::Open);
            git::open_repository(self.cx, self.project);
        }
        if let Some(dialog) = dialog {
            self.close = true;
            self.cx.play(Cue::Open);
            self.cx.screen.dialog = Some(dialog);
        }
        if self.pick(3, Lead::Icon(Icon::Copy), tr("app.backup"), "", None) {
            self.close = true;
            self.cx.push(Action::Backup(slot));
        }
        if self.pick(
            4,
            Lead::Icon(Icon::Close),
            tr("app.remove_from_list"),
            "",
            None,
        ) {
            self.close = true;
            self.cx.push(Action::RemoveProject(slot));
        }
        caption(self.ui, self.cx, tr("app.who_closes"), true);
        let policies = [
            ClosingPolicy::MainTasks,
            ClosingPolicy::Human,
            ClosingPolicy::Agent,
        ];
        for (i, policy) in policies.into_iter().enumerate() {
            let on = snapshot.project.policy == policy;
            let key = match policy {
                ClosingPolicy::MainTasks => "app.policy_main",
                ClosingPolicy::Human => "app.policy_human",
                ClosingPolicy::Agent => "app.policy_agent",
            };
            if self.pick(10 + i, Lead::None, tr(key), "", Some(on)) && !on {
                let command = Command::ChangeProject {
                    name: None,
                    goal: None,
                    policy: Some(policy),
                    reason: String::new(),
                };
                self.run(vec![command], Cue::Press);
            }
        }
        let rule = policy_text(lang, snapshot.project.policy);
        note(self.ui, self.cx, &widgets::sentence(rule));
    }

    /// Un projet qui ne s'ouvre pas se retire quand même du menu.
    fn broken_project(&mut self) {
        let slot = self.slot();
        let label = self.cx.tr("app.remove_from_list");
        if self.pick(1, Lead::Icon(Icon::Close), label, "", None) {
            self.close = true;
            self.cx.push(Action::RemoveProject(slot));
        }
    }
}

fn flip<T: Ord>(set: &mut BTreeSet<T>, value: T) {
    if !set.remove(&value) {
        set.insert(value);
    }
}

pub fn all_tags(snapshot: &Snapshot) -> BTreeSet<String> {
    let tasks = snapshot.project.all_tasks();
    tasks.flat_map(|t| t.tags.iter().cloned()).collect()
}

// --- Calendrier ---

enum Pick {
    Day(jiff::civil::Date),
    Month(jiff::civil::Date),
}

fn calendar(
    ui: &mut Ui,
    cx: &Cx<'_>,
    base: Id,
    month: jiff::civil::Date,
    today: jiff::civil::Date,
    selected: Option<jiff::civil::Date>,
) -> Option<Pick> {
    let p = cx.p;
    let mut picked = None;
    ui.add_space(5.0);
    let width = ui.available_width();
    let (head, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
    ui.painter()
        .hline(head.x_range(), head.top(), egui::Stroke::new(1.0, p.line));
    let y = head.center().y + 3.0;
    let left = pos2(head.left() + 9.0, y);
    let title = when::month_text(cx.lang, month);
    widgets::put_text(
        ui.painter(),
        left,
        &title,
        theme::semibold(SMALL),
        p.ink,
        180.0,
    );
    for (x, forward, icon, key) in [
        (46.0, false, Icon::ChevronLeft, "app.month_before"),
        (18.0, true, Icon::ChevronRight, "app.month_after"),
    ] {
        let rect = Rect::from_center_size(pos2(head.right() - x, y), vec2(26.0, 26.0));
        if widgets::icon_button(ui, rect, base.with(key), icon, cx.tr(key)).clicked() {
            picked = Some(Pick::Month(when::other_month(month, forward)));
        }
    }
    let cell = width / 7.0;
    let (names, _) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
    for (i, key) in when::WEEKDAYS.into_iter().enumerate() {
        let at = pos2(names.left() + (i as f32 + 0.5) * cell, names.center().y);
        ui.painter().text(
            at,
            Align2::CENTER_CENTER,
            cx.tr(key),
            theme::regular(11.5),
            p.soft,
        );
    }
    let (grid, _) = ui.allocate_exact_size(vec2(width, 6.0 * 30.0 + 4.0), Sense::hover());
    for (i, day) in when::weeks(month).into_iter().enumerate() {
        let (column, line) = ((i % 7) as f32, (i / 7) as f32);
        let center = pos2(
            grid.left() + (column + 0.5) * cell,
            grid.top() + (line + 0.5) * 30.0,
        );
        let rect = Rect::from_center_size(center, vec2(30.0, 28.0));
        let name = when::long_day(cx.lang, day);
        let response = widgets::area(ui, rect, base.with(("day", when::iso(day))), &name);
        let painter = ui.painter();
        let on = selected == Some(day);
        let ink = if on {
            painter.rect_filled(rect, 7, p.ink);
            p.card
        } else {
            if response.hovered() || response.has_focus() {
                painter.rect_filled(rect, 7, p.over);
            }
            if day.month() == month.month() {
                p.ink
            } else {
                p.off
            }
        };
        if day == today && !on {
            let edge = egui::Stroke::new(1.2, p.accent);
            painter.rect_stroke(rect, 7, edge, egui::StrokeKind::Inside);
        }
        let font = theme::regular(SMALL);
        painter.text(
            center,
            Align2::CENTER_CENTER,
            day.day().to_string(),
            font,
            ink,
        );
        if response.clicked() {
            picked = Some(Pick::Day(day));
        }
    }
    picked
}

// --- Réglages ---

fn line_of<R>(
    ui: &mut Ui,
    cx: &Cx<'_>,
    label: &str,
    right: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(vec2(width, 38.0), Sense::hover());
    let left = pos2(row.left() + 9.0, row.center().y);
    let room = width - right - 24.0;
    widgets::put_text(
        ui.painter(),
        left,
        label,
        theme::regular(BODY),
        cx.p.ink,
        room,
    );
    let place = Rect::from_min_size(
        pos2(row.right() - 5.0 - right, row.center().y - 16.0),
        vec2(right, 32.0),
    );
    ui.scope_builder(egui::UiBuilder::new().id_salt(label).max_rect(place), add)
        .inner
}

fn choose(
    ui: &mut Ui,
    cx: &Cx<'_>,
    base: Id,
    label: &str,
    options: &[&str],
    chosen: usize,
) -> Option<usize> {
    let width = widgets::segmented_width(ui, options);
    line_of(ui, cx, label, width, |ui| {
        widgets::segmented(ui, cx.lang, base.with(label), label, options, chosen)
    })
}

fn settings(ui: &mut Ui, cx: &mut Cx<'_>, base: Id) {
    let settings = cx.settings;
    let lang = cx.lang;
    let tr = |key| lang.tr(key);

    let codes = Lang::ALL.map(|l| l.short_name());
    let chosen = Lang::ALL.iter().position(|l| *l == cx.lang).unwrap_or(0);
    if let Some(i) = choose(ui, cx, base, tr("app.language"), &codes, chosen) {
        cx.play(Cue::Press);
        cx.change_settings(move |s| s.lang = Some(Lang::ALL[i]));
    }
    let labels = ThemeChoice::ALL.map(|t| tr(t.label_key()));
    let chosen = ThemeChoice::ALL.iter().position(|t| *t == settings.theme);
    if let Some(i) = choose(ui, cx, base, tr("app.theme"), &labels, chosen.unwrap_or(0)) {
        cx.play(Cue::Press);
        cx.change_settings(move |s| s.theme = ThemeChoice::ALL[i]);
    }
    let labels = [tr("app.motion_full"), tr("app.motion_reduced")];
    let chosen = usize::from(settings.reduced_motion);
    if let Some(i) = choose(ui, cx, base, tr("app.motion"), &labels, chosen) {
        cx.play(Cue::Press);
        cx.change_settings(move |s| s.reduced_motion = i == 1);
    }
    let labels = SoundChoice::ALL.map(|s| tr(s.label_key()));
    let chosen = SoundChoice::ALL.iter().position(|s| *s == settings.sound);
    if let Some(i) = choose(ui, cx, base, tr("app.sounds"), &labels, chosen.unwrap_or(0)) {
        cx.change_settings(move |s| s.sound = SoundChoice::ALL[i]);
        if SoundChoice::ALL[i] != SoundChoice::Off {
            cx.push(Action::Listen(Sound::new(Cue::Call)));
        }
    }
    let mut volume = settings.volume;
    let name = tr("app.volume");
    let changed = line_of(ui, cx, name, 170.0, |ui| {
        ui.spacing_mut().slider_width = 160.0;
        let style = ui.visuals_mut();
        style.slider_trailing_fill = true;
        style.selection.bg_fill = cx.p.ink;
        style.handle_shape = egui::style::HandleShape::Circle;
        let slider = egui::Slider::new(&mut volume, 0..=100).show_value(false);
        let response = ui.add(slider);
        widgets::name_field(ui, &response, name);
        response.changed()
    });
    if changed {
        cx.change_settings(move |s| s.volume = volume);
        cx.push(Action::Listen(Sound::new(Cue::Press)));
    }

    // --- Mon nom ---
    let name = tr("app.my_name");
    let mut text = match cx.screen.drafts.get("my-name") {
        Some(text) => text.clone(),
        None => cx.me.to_owned(),
    };
    let left = line_of(ui, cx, name, 170.0, |ui| {
        let field = Field {
            id: base.with("my-name"),
            name,
            hint: name,
            framed: true,
            icon: None,
            right: 0.0,
        };
        let rect = ui.max_rect();
        field.show(ui, rect, &mut text).0.lost_focus()
    });
    if left {
        let written = text.trim().to_owned();
        cx.screen.drafts.remove("my-name");
        if !written.is_empty() {
            cx.change_settings(move |s| s.user = Some(written));
        }
    } else {
        cx.screen.drafts.insert("my-name".to_owned(), text);
    }

    caption(ui, cx, tr("app.listen"), true);
    for (i, (key, sound)) in [
        ("app.hear_news", Sound::new(Cue::News)),
        ("app.hear_call", Sound::new(Cue::Call)),
        ("app.hear_approve", Sound::new(Cue::Approve).with_steps(3)),
        ("app.hear_finished", Sound::new(Cue::Finished)),
        ("app.hear_stopped", Sound::new(Cue::Stopped)),
    ]
    .into_iter()
    .enumerate()
    {
        let id = base.with(100 + i);
        if option(ui, cx, id, Lead::Icon(Icon::Play), tr(key), "", None).clicked() {
            cx.push(Action::Listen(sound));
        }
    }
    rule(ui, cx);
    let logs = tr("crash.logs");
    let id = base.with("logs");
    let logs = option(ui, cx, id, Lead::Icon(Icon::Folder), logs, "", None);
    if logs.clicked() {
        cx.push(Action::ShowJournals);
        cx.screen.menu = None;
    }
    if cx.versions.is_available() {
        let id = base.with("versions");
        let label = tr("versions.title");
        let lead = Lead::Icon(Icon::Download);
        if option(ui, cx, id, lead, label, "", None).clicked() {
            cx.push(Action::ShowVersions);
            cx.screen.menu = None;
        }
    }
    let version = cx.tr_with("app.version", &[("n", cx.version)]);
    note(ui, cx, &version);
}
