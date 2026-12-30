//! Le dépôt du projet et la branche de ses tâches, à l'écran. Sans dépôt, rien de tout cela ne
//! s'affiche.

use crate::{
    ask::copy_box,
    icons::Icon,
    settings::SavedLocation,
    state::{Action, Cx, Dialog, ProjectState},
    theme::{self, BODY, Palette, SMALL},
    widgets::{self, Button, Field, Look},
};
use egui::{Color32, Id, Painter, Pos2, Rect, Response, Sense, Ui, pos2, vec2};
use trackstorm_core::{Command, Task, normalize_repository, repository_label};
use trackstorm_git::{Access, BranchState, INSTALL_PAGE, LOGIN, PullState};
use trackstorm_i18n::Lang;
use trackstorm_sound::{Cue, Sound};

/// Où en est une branche, en mots.
pub fn state_text(lang: Lang, state: &BranchState) -> String {
    match &state.pull_request {
        Some(pull) => {
            let key = match pull.state {
                PullState::Draft => "git.draft",
                PullState::Open => "git.open",
                PullState::Merged => "git.merged",
                PullState::Closed => "git.closed",
            };
            lang.tr_with(key, &[("n", &pull.number.to_string())])
        }
        None if state.exists => lang.tr("git.pushed").to_owned(),
        None => lang.tr("git.absent").to_owned(),
    }
}

/// Le numéro de la demande de fusion et son signe, contre `right` ; rend la largeur prise. Le signe
/// change avec l'état : la couleur seule ne le dirait pas à tout le monde.
pub fn paint_pull(painter: &Painter, p: &Palette, right: Pos2, state: Option<&BranchState>) -> f32 {
    let Some(pull) = state.and_then(|s| s.pull_request.as_ref()) else {
        return 0.0;
    };
    let ink = match pull.state {
        PullState::Open => p.run,
        PullState::Merged => p.done,
        PullState::Draft | PullState::Closed => p.soft,
    };
    let text = format!("#{}", pull.number);
    let font = theme::medium(SMALL);
    let number = widgets::line(painter, &text, font, ink, 70.0);
    let width = number.size().x + 15.0;
    let left = right.x - width;
    let center = pos2(left + 5.0, right.y);
    match pull.state {
        PullState::Merged => Icon::Check.paint(painter, center, 11.0, ink, 0.0),
        PullState::Closed => Icon::Close.paint(painter, center, 9.0, ink, 0.0),
        PullState::Open => {
            painter.circle_filled(center, 3.0, ink);
        }
        PullState::Draft => {
            painter.circle_stroke(center, 3.0, egui::Stroke::new(1.3, ink));
        }
    }
    widgets::put(painter, pos2(left + 13.0, right.y), number);
    width
}

/// L'encre d'un nom de branche : discrète tant qu'elle n'est nulle part, ou si c'est celle de la
/// tâche principale.
pub fn name_ink(p: &Palette, task: &Task, state: Option<&BranchState>) -> Color32 {
    let elsewhere = state.is_some_and(|s| !s.exists);
    if task.branch.is_empty() || elsewhere {
        p.soft
    } else {
        p.ink
    }
}

/// La petite icône à côté d'une branche quand ce poste n'a pas accès à GitHub.
pub fn connect_icon(ui: &Ui, cx: &mut Cx<'_>, slot: u64, right: Pos2, id: Id, name: &str) {
    let rect = Rect::from_center_size(pos2(right.x - 12.0, right.y), vec2(26.0, 26.0));
    if widgets::icon_button(ui, rect, id, Icon::Link, name).clicked() {
        open_connection(cx, slot);
    }
}

pub fn open_connection(cx: &mut Cx<'_>, slot: u64) {
    cx.play(Cue::Open);
    cx.screen.github_checked = false;
    cx.screen.dialog = Some(Dialog::ConnectGitHub(slot));
}

// --- Fenêtres ---

pub const REPOSITORY_DRAFT: &str = "repository";

/// Le champ où s'écrit l'adresse du dépôt.
pub fn repository_field() -> Id {
    Id::unique("project-repository")
}

pub fn open_repository(cx: &mut Cx<'_>, project: &ProjectState) {
    let snapshot = project.snapshot.as_ref();
    let known = snapshot.and_then(|s| s.project.repository());
    *cx.screen.draft(REPOSITORY_DRAFT) = known.unwrap_or_default().to_owned();
    cx.screen.repository_found = false;
    cx.screen.focus = Some(repository_field());
    cx.screen.dialog = Some(Dialog::Repository(project.slot));
    // Un projet rangé à côté de son code dit lui-même où il est.
    if known.is_none()
        && let SavedLocation::File { path } = &project.location
        && let Some(folder) = path.parent()
    {
        cx.push(Action::FindRepository(project.slot, folder.to_owned()));
    }
}

pub fn repository(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState, close: &mut bool) {
    let p = cx.p;
    let slot = project.slot;
    let title = cx.tr("field.repository");
    widgets::paragraph(ui, title, theme::semibold(18.0), p.ink);
    let help = cx.tr("git.help");
    widgets::paragraph(ui, help, theme::regular(BODY), p.ink);
    ui.add_space(2.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    let mut text = cx.screen.draft(REPOSITORY_DRAFT).clone();
    let field = Field {
        id: repository_field(),
        name: title,
        hint: cx.tr("git.hint"),
        framed: true,
        icon: None,
        right: 0.0,
    };
    let (response, entered) = field.show(ui, rect, &mut text);
    if response.changed() {
        cx.screen.repository_found = false;
    }
    let written = normalize_repository(&text);
    *cx.screen.draft(REPOSITORY_DRAFT) = text;
    if written.is_none() {
        let wrong = cx.tr("refusal.invalid_repository");
        widgets::paragraph(ui, wrong, theme::regular(SMALL), p.late);
    } else if cx.screen.repository_found {
        let found = cx.tr("git.found");
        widgets::paragraph(ui, found, theme::regular(SMALL), p.soft);
    }
    ui.add_space(4.0);
    let known = project.snapshot.as_ref();
    let known = known.is_some_and(|s| s.project.repository().is_some());
    ui.horizontal_wrapped(|ui| {
        let save = Button::new(cx.tr("app.save"), Look::Main).big();
        let save = save.show(ui).clicked() || entered;
        if let (true, Some(repository)) = (save, written.filter(|r| !r.is_empty())) {
            *close = true;
            link(cx, slot, repository);
        }
        if known {
            let forget = Button::new(cx.tr("git.forget"), Look::Edged).big();
            if forget.show(ui).clicked() {
                *close = true;
                link(cx, slot, String::new());
            }
        }
        let back = Button::new(cx.tr("app.back"), Look::Plain).big();
        *close |= back.show(ui).clicked();
    });
}

fn link(cx: &mut Cx<'_>, slot: u64, repository: String) {
    cx.push(Action::Do {
        slot,
        commands: vec![Command::LinkRepository { repository }],
        sound: Some(Sound::new(Cue::Press)),
        draft: None,
    });
}

pub fn connection(ui: &mut Ui, cx: &mut Cx<'_>, project: &ProjectState, close: &mut bool) {
    let p = cx.p;
    let snapshot = project.snapshot.as_ref();
    let repository = snapshot.and_then(|s| s.project.repository());
    let repository = repository_label(repository.unwrap_or_default());
    let github = &project.github;
    let body = |ui: &mut Ui, text: &str| -> Response {
        widgets::paragraph(ui, text, theme::regular(BODY), p.ink)
    };
    let title = cx.tr("git.connect");
    widgets::paragraph(ui, title, theme::semibold(18.0), p.ink);
    if github.answer() == Some(Ok(())) {
        body(ui, cx.tr("git.connected"));
        ui.add_space(6.0);
        let done = Button::new(cx.tr("app.close"), Look::Main).big();
        *close |= done.show(ui).clicked();
        return;
    }
    body(ui, cx.tr("git.why"));
    ui.add_space(6.0);
    match github.to_connect() {
        Some(Access::SignedOut) => {
            body(ui, cx.tr("git.signed_out"));
        }
        Some(Access::Forbidden) => {
            body(
                ui,
                &cx.tr_with("git.forbidden", &[("repository", repository)]),
            );
        }
        _ => {
            body(ui, cx.tr("git.install"));
            let install = Button::new(cx.tr("git.install_page"), Look::Edged);
            if install.show(ui).clicked() {
                cx.play(Cue::Press);
                ui.ctx().open_url(egui::OpenUrl::new_tab(INSTALL_PAGE));
            }
            ui.add_space(4.0);
            body(ui, cx.tr("git.login"));
        }
    }
    copy_box(ui, cx, LOGIN, true);
    let local = cx.tr("git.local");
    widgets::paragraph(ui, local, theme::regular(SMALL), p.soft);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let check = Button::new(cx.tr("git.check"), Look::Main).big();
        if check.show(ui).clicked() && !github.is_waiting() {
            cx.play(Cue::Press);
            cx.screen.github_checked = true;
            cx.push(Action::CheckGitHub(project.slot));
        }
        let back = Button::new(cx.tr("app.close"), Look::Plain).big();
        *close |= back.show(ui).clicked();
        // Toujours là, même vide : la fenêtre ne saute pas quand la réponse arrive.
        let said = match github.answer() {
            _ if !cx.screen.github_checked => "",
            _ if github.is_waiting() => cx.tr("git.checking"),
            Some(Err(Access::Unreachable)) => cx.tr("git.unreachable"),
            _ => cx.tr("git.still_not"),
        };
        if !said.is_empty() {
            ui.add_space(4.0);
            widgets::paragraph(ui, said, theme::regular(SMALL), p.soft);
        }
    });
}
