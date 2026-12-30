//! Ce qu'une tâche attend de la personne, avec de quoi répondre tout de suite. Le même encadré dans
//! « Ce qui t'attend » et dans la fiche.

use crate::{
    icons::Icon,
    motion,
    said::expected_phase,
    snapshot::Snapshot,
    state::{Action, Cx, ProjectState, Prompt},
    theme::{self, BODY, Palette, RADIUS_CONTROL, SMALL},
    widgets::{self, Button, Look},
};
use egui::{Id, PointerButton, Response, Sense, Stroke, StrokeKind, Ui, vec2};
use trackstorm_core::{Command, Expected, Phase, Status, Task, TaskPatch};
use trackstorm_sound::{Cue, Sound};
use trackstorm_text::Phrases;

/// Clé du brouillon d'une réponse.
pub fn draft_key(slot: u64, task: &Task, prompt: Prompt) -> String {
    format!("ask:{slot}:{}:{prompt:?}", task.id)
}

/// `steady` : rien n'a bougé à l'instant autour de cette demande, voir `motion::is_steady`.
pub fn show(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    task: &Task,
    expected: Expected,
    steady: bool,
) {
    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
    // Les boutons sont ceux de cette demande, pas de sa place : quand elle s'en va, la suivante
    // n'hérite ni du clic commencé, ni du focus du clavier.
    let own = (project.slot, task.id, format!("{expected:?}"));
    ui.push_id(own, |ui| match expected {
        Expected::Answer(number) => question(ui, cx, project, snapshot, task, number, steady),
        Expected::Review => review(ui, cx, project, task, steady),
        Expected::Resume => resume(ui, cx, snapshot, task),
        Expected::FixPrerequisite => fix_prerequisite(ui, cx, project, snapshot, task, steady),
        Expected::DoIt => do_it(ui, cx, project, snapshot, task, steady),
    });
}

/// Un clic qui décide à la place de la personne. À la souris, il ne compte pas sur ce qui vient de
/// se déplacer sous le pointeur ; le clavier vise un bouton précis.
pub fn decides(response: &Response, steady: bool) -> bool {
    response.clicked() && (steady || !response.clicked_by(PointerButton::Primary))
}

fn strong(ui: &mut Ui, cx: &Cx<'_>, text: &str) {
    widgets::paragraph(ui, text, theme::medium(15.0), cx.p.ink);
}

fn quiet(ui: &mut Ui, cx: &Cx<'_>, text: &str) {
    widgets::paragraph(ui, text, theme::regular(SMALL), cx.p.soft);
}

fn question(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    task: &Task,
    number: i64,
    steady: bool,
) {
    let Some(question) = task.questions.iter().find(|q| q.number == number) else {
        return;
    };
    strong(ui, cx, &question.asked.text);
    let who = snapshot.short_name(&question.asked.by);
    let key = if question.blocking {
        "app.asked_blocking"
    } else {
        "app.asked"
    };
    let text = cx.tr_with(key, &[("who", &who)]);
    quiet(ui, cx, &text);
    let slot = project.slot;
    let prompt = Prompt::Answer(number);
    if question.options.is_empty() || cx.screen.prompt == Some((task.id, prompt)) {
        prompt_box(ui, cx, slot, task, prompt, !question.options.is_empty());
        return;
    }
    let long = question.options.iter().any(|o| o.chars().count() > 34);
    let mut chosen = None;
    let mut other = false;
    let mut buttons = |ui: &mut Ui| {
        for (i, option) in question.options.iter().enumerate() {
            let id = Id::unique("option")
                .with((slot, number, i))
                .with(ui.scope_id());
            if decides(&choice(ui, cx.p, id, option, i == 0, long), steady) {
                chosen = Some(option.clone());
            }
        }
        let label = cx.tr("app.other_answer");
        other = Button::new(label, Look::Plain).big().show(ui).clicked();
    };
    if long {
        ui.vertical(buttons);
    } else {
        ui.horizontal_wrapped(&mut buttons);
    }
    if let Some(text) = chosen {
        let command = Command::Answer {
            question: number,
            text,
        };
        cx.run(slot, command, Cue::Send);
    }
    if other {
        open_prompt(cx, slot, task, prompt);
    }
}

/// Une réponse proposée. Longue, elle garde tout son texte, sur plusieurs lignes.
fn choice(ui: &mut Ui, p: &Palette, id: Id, text: &str, main: bool, full: bool) -> Response {
    let look = if main { Look::Main } else { Look::Edged };
    if !full {
        let button = Button::new(text, look).big();
        let size = vec2(button.width(ui).min(ui.available_width()), 36.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        return button.show_at(ui, rect, id);
    }
    let width = ui.available_width();
    let ink = if main { p.card } else { p.ink };
    let text = text.to_owned();
    let galley = ui
        .painter()
        .layout(text.clone(), theme::medium(BODY), ink, width - 28.0);
    let size = vec2(width, galley.size().y + 18.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let response = widgets::area(ui, rect, id, &text);
    let hover = motion::hover_progress(&response);
    let painter = ui.painter();
    if main {
        let fill = p.ink.lerp_to_gamma(p.ink_hover, hover);
        painter.rect_filled(rect, RADIUS_CONTROL, fill);
    } else {
        let fill = p.over.gamma_multiply(hover);
        let edge = Stroke::new(1.0, p.edge);
        painter.rect(rect, RADIUS_CONTROL, fill, edge, StrokeKind::Inside);
    }
    painter.galley(rect.min + vec2(14.0, 9.0), galley, ink);
    widgets::focus_ring(ui, &response, RADIUS_CONTROL);
    response
}

fn review(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState, task: &Task, steady: bool) {
    strong(ui, cx, cx.tr("app.review_ask"));
    if let Some(summary) = &task.summary {
        widgets::paragraph(ui, &summary.text, theme::regular(BODY), cx.p.ink);
    }
    let slot = project.slot;
    if cx.screen.prompt == Some((task.id, Prompt::SendBack)) {
        return prompt_box(ui, cx, slot, task, Prompt::SendBack, true);
    }
    ui.horizontal_wrapped(|ui| {
        let button = Button::new(cx.tr("app.approve"), Look::Main).big();
        if decides(&button.show(ui), steady) {
            approve(cx, slot, task);
        }
        let label = cx.tr("app.something_missing");
        if Button::new(label, Look::Edged).big().show(ui).clicked() {
            open_prompt(cx, slot, task, Prompt::SendBack);
        }
    });
}

pub fn approve(cx: &mut Cx<'_>, slot: u64, task: &Task) {
    cx.push(Action::Do {
        slot,
        commands: vec![Command::Close {
            task: task.id,
            comment: String::new(),
        }],
        sound: Some(Sound::new(Cue::Approve).with_steps(task.criteria.len().min(4))),
        draft: None,
    });
}

fn resume(ui: &mut Ui, cx: &mut Cx<'_>, snapshot: &Snapshot, task: &Task) {
    strong(ui, cx, cx.tr("app.stopped_ask"));
    if let Some(point) = &task.resume_point {
        let text = cx.tr_with("app.resume_from", &[("text", &point.text)]);
        widgets::paragraph(ui, &text, theme::regular(BODY), cx.p.ink);
    }
    if cx.screen.relay == Some(task.id) {
        return relay(ui, cx, snapshot, task);
    }
    if Button::new(cx.tr("app.relaunch"), Look::Main)
        .big()
        .show(ui)
        .clicked()
    {
        cx.play(Cue::Press);
        cx.screen.relay = Some(task.id);
    }
}

/// La consigne à coller dans n'importe quelle IA reliée au projet.
pub fn relay(ui: &mut Ui, cx: &mut Cx<'_>, snapshot: &Snapshot, task: &Task) {
    let phrases = Phrases {
        lang: cx.lang,
        project: &snapshot.project,
    };
    let text = phrases.resume_prompt(task);
    quiet(ui, cx, cx.tr("app.paste_in_agent"));
    copy_box(ui, cx, &text, false);
}

/// Un texte à copier, et son bouton.
pub fn copy_box(ui: &mut Ui, cx: &mut Cx<'_>, text: &str, code: bool) {
    let p = cx.p;
    let frame = egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.edge))
        .corner_radius(9)
        .inner_margin(egui::Margin::symmetric(13, 10));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let font = if code {
            egui::FontId::new(12.5, egui::FontFamily::Monospace)
        } else {
            theme::regular(BODY)
        };
        widgets::paragraph(ui, text, font, p.ink);
        ui.add_space(2.0);
        let time = motion::now(ui.ctx());
        let copied = cx.screen.copied.as_ref();
        let copied = copied.is_some_and(|(t, at)| t == text && time - at < 2.0);
        let (key, icon) = if copied {
            ("app.copied", Icon::Check)
        } else {
            ("app.copy", Icon::Copy)
        };
        if Button::new(cx.tr(key), Look::Edged)
            .icon(icon)
            .show(ui)
            .clicked()
        {
            cx.play(Cue::Press);
            cx.push(Action::Copy(text.to_owned()));
        }
    });
}

fn fix_prerequisite(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    task: &Task,
    steady: bool,
) {
    let tasks = task
        .requires
        .iter()
        .filter_map(|id| snapshot.project.task(*id));
    let cancelled: Vec<_> = tasks.filter(|t| t.status == Status::Cancelled).collect();
    for lost in &cancelled {
        let text = cx.tr_with("app.prerequisite_cancelled", &[("title", &lost.title)]);
        strong(ui, cx, &text);
    }
    quiet(ui, cx, cx.tr("app.prerequisite_help"));
    let button = Button::new(cx.tr("app.remove_link"), Look::Main).big();
    if decides(&button.show(ui), steady) {
        let patch = TaskPatch {
            remove_requires: cancelled.iter().map(|t| t.id).collect(),
            ..TaskPatch::default()
        };
        cx.run(project.slot, crate::sheet::update(task, patch), Cue::Press);
    }
}

fn do_it(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    project: &ProjectState,
    snapshot: &Snapshot,
    task: &Task,
    steady: bool,
) {
    let slot = project.slot;
    strong(ui, cx, cx.tr("app.yours"));
    let prompt = cx
        .screen
        .prompt
        .filter(|(id, _)| *id == task.id)
        .map(|p| p.1);
    if let Some(prompt @ (Prompt::Finish | Prompt::Release)) = prompt {
        return prompt_box(ui, cx, slot, task, prompt, true);
    }
    let todo = task.status == Status::Todo;
    let ready = snapshot.project.obstacles_to_start(task).is_empty();
    ui.horizontal_wrapped(|ui| {
        if todo && ready {
            let button = Button::new(cx.tr("app.start"), Look::Main).big();
            if decides(&button.show(ui), steady) {
                cx.run(slot, claim(task), Cue::Press);
            }
        }
        let look = if todo && ready {
            Look::Edged
        } else {
            Look::Main
        };
        if Button::new(cx.tr("app.finished"), look)
            .big()
            .show(ui)
            .clicked()
        {
            open_prompt(cx, slot, task, Prompt::Finish);
        }
        if !todo {
            let label = cx.tr("app.give_back");
            if Button::new(label, Look::Edged).big().show(ui).clicked() {
                open_prompt(cx, slot, task, Prompt::Release);
            }
        }
    });
}

pub fn claim(task: &Task) -> Command {
    Command::Claim {
        task: task.id,
        scope: String::new(),
        reason: String::new(),
        branch: String::new(),
    }
}

pub fn open_prompt(cx: &mut Cx<'_>, slot: u64, task: &Task, prompt: Prompt) {
    cx.play(Cue::Press);
    cx.screen.prompt = Some((task.id, prompt));
    cx.screen.focus = Some(prompt_field(slot, task, prompt));
}

fn prompt_field(slot: u64, task: &Task, prompt: Prompt) -> Id {
    Id::unique("prompt").with((slot, task.id, prompt))
}

/// Un mot à écrire avant le geste.
pub fn prompt_box(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    slot: u64,
    task: &Task,
    prompt: Prompt,
    can_go_back: bool,
) {
    let label = cx.tr(match prompt {
        Prompt::Answer(_) => "app.your_answer",
        Prompt::SendBack => "app.what_is_missing",
        Prompt::Finish => "app.what_was_done",
        Prompt::Cancel => "app.why_cancel",
        Prompt::Reopen => "app.why_reopen",
        Prompt::Release => "app.where_to_resume",
    });
    let key = draft_key(slot, task, prompt);
    widgets::paragraph(ui, label, theme::medium(BODY), cx.p.ink);
    let mut text = cx.screen.draft(&key).clone();
    let id = prompt_field(slot, task, prompt);
    let edit = egui::TextEdit::multiline(&mut text)
        .id(id)
        .font(theme::regular(BODY))
        .text_color(cx.p.ink)
        // Les marges d'un champ sans cadre viennent de ce cadre-là, pas de `margin`.
        .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(11, 9)))
        .desired_rows(2)
        // Entrée envoie ; Majuscule et Entrée vont à la ligne.
        .return_key(egui::KeyboardShortcut::new(
            egui::Modifiers::SHIFT,
            egui::Key::Enter,
        ))
        .desired_width(f32::INFINITY);
    let ground = ui.painter().add(egui::Shape::Noop);
    let response = ui.add(edit);
    widgets::name_field(ui, &response, label);
    let p = cx.p;
    let stroke = if response.has_focus() {
        Stroke::new(1.5, p.focus)
    } else {
        Stroke::new(1.0, p.edge)
    };
    let shape = egui::epaint::RectShape::new(
        response.rect,
        RADIUS_CONTROL,
        p.card,
        stroke,
        StrokeKind::Inside,
    );
    ui.painter().set(ground, shape);
    let entered =
        response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
    let mut send = entered;
    ui.horizontal(|ui| {
        send |= Button::new(cx.tr("app.send"), Look::Main)
            .big()
            .show(ui)
            .clicked();
        if can_go_back
            && Button::new(cx.tr("app.back"), Look::Plain)
                .big()
                .show(ui)
                .clicked()
        {
            cx.play(Cue::Press);
            cx.screen.prompt = None;
        }
    });
    let written = text.trim().to_owned();
    *cx.screen.draft(&key) = text;
    if !send {
        return;
    }
    if written.is_empty() {
        cx.screen.focus = Some(id);
        return cx.play(Cue::Refuse);
    }
    let task = task.id;
    let (command, cue) = match prompt {
        Prompt::Answer(question) => (
            Command::Answer {
                question,
                text: written,
            },
            Cue::Send,
        ),
        Prompt::SendBack => (
            Command::SendBack {
                task,
                reason: written,
                criteria: Vec::new(),
            },
            Cue::Send,
        ),
        Prompt::Finish => (
            Command::Close {
                task,
                comment: written,
            },
            Cue::Approve,
        ),
        Prompt::Cancel => (
            Command::Cancel {
                task,
                reason: written,
            },
            Cue::Close,
        ),
        Prompt::Reopen => (
            Command::Reopen {
                task,
                reason: written,
            },
            Cue::Press,
        ),
        Prompt::Release => (
            Command::Release {
                task,
                handoff: written,
            },
            Cue::Send,
        ),
    };
    cx.push(Action::Do {
        slot,
        commands: vec![command],
        sound: Some(Sound::new(cue)),
        draft: Some(key),
    });
}

/// La pastille au-dessus de la demande.
pub fn phase_of(expected: Expected) -> Phase {
    expected_phase(expected)
}

/// Deux filets et un titre : un encadré de demande.
pub fn boxed(ui: &mut Ui, p: &Palette, soft: bool, add: impl FnOnce(&mut Ui)) {
    let ground = ui.painter().add(egui::Shape::Noop);
    let margin = if soft {
        egui::Margin::symmetric(16, 14)
    } else {
        egui::Margin::symmetric(18, 16)
    };
    let inner = egui::Frame::NONE.inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
    let rect = inner.response.rect;
    let mut shapes = Vec::new();
    if soft {
        shapes.push(egui::Shape::rect_filled(rect, 12, p.ask_soft));
    } else {
        shapes.push(p.rest().as_shape(rect, 12).into());
        let shape = egui::epaint::RectShape::new(rect, 12, p.lift, p.rim(), StrokeKind::Outside);
        shapes.push(shape.into());
    }
    ui.painter().set(ground, egui::Shape::Vec(shapes));
}
