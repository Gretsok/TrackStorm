//! La fenêtre des versions, et la petite carte du menu qui en propose une nouvelle.

use crate::{
    state::{Action, Cx},
    theme::{self, BODY, SMALL},
    versions::Change,
    widgets::{self, Button, Look},
};
use egui::{Id, Rect, Response, Role, ScrollArea, Sense, Ui, WidgetInfo, pos2, vec2};
use trackstorm_sound::Cue;
use trackstorm_versions::{Release, Version};

const ROW: f32 = 40.0;
/// Hauteur de la carte du menu.
pub const OFFER: f32 = 102.0;

// --- La fenêtre ---

pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, screen: Rect, close: &mut bool) {
    let p = cx.p;
    widgets::paragraph(ui, cx.tr("versions.title"), theme::semibold(18.0), p.ink);
    widgets::paragraph(ui, cx.tr("versions.help"), theme::regular(SMALL), p.soft);
    ui.add_space(4.0);
    let newest = cx.versions.default().is_none();
    if toggle(ui, cx, "versions.newest", newest).clicked() {
        cx.play(Cue::Press);
        let kept = newest.then(|| cx.versions.next()).flatten();
        cx.push(Action::OpenByDefault(kept));
    }
    let daily = cx.versions.checks_daily();
    if toggle(ui, cx, "versions.check_daily", daily).clicked() {
        cx.play(Cue::Press);
        cx.push(Action::CheckVersionsDaily(!daily));
    }
    let tall = (screen.height() - 330.0).max(120.0);
    ScrollArea::vertical()
        .max_height(tall)
        .content_margin(0.0)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            section(ui, cx, "versions.installed");
            let installed: Vec<_> = cx.versions.installed().cloned().collect();
            let next = cx.versions.next();
            for version in &installed {
                installed_row(ui, cx, version, next.as_ref() == Some(version));
            }
            section(ui, cx, "versions.published");
            published(ui, cx);
        });
    ui.add_space(6.0);
    let done = Button::new(cx.tr("app.close"), Look::Main).big();
    *close |= done.show(ui).clicked();
}

/// Une case et ce qu'elle décide, sur toute la largeur.
fn toggle(ui: &mut Ui, cx: &Cx<'_>, key: &'static str, on: bool) -> Response {
    let size = vec2(ui.available_width(), 28.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let label = cx.tr(key);
    let response = ui.interact(rect, Id::unique("versions").with(key), Sense::click());
    let info = || WidgetInfo::selected(Role::CheckBox, true, on, label);
    response.widget_info(info);
    let painter = ui.painter();
    let center = pos2(rect.left() + 8.0, rect.center().y);
    widgets::tick_box(painter, cx.p, center, on);
    let left = pos2(rect.left() + 26.0, rect.center().y);
    let font = theme::regular(BODY);
    widgets::put_text(painter, left, label, font, cx.p.ink, rect.width() - 26.0);
    widgets::focus_ring(ui, &response, 6);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn section(ui: &mut Ui, cx: &Cx<'_>, key: &'static str) {
    ui.add_space(12.0);
    let font = theme::semibold(BODY);
    widgets::paragraph(ui, cx.tr(key), font, cx.p.ink);
    ui.add_space(2.0);
}

/// Une ligne : le numéro, une précision, et la place des boutons à droite.
fn row(ui: &mut Ui, cx: &Cx<'_>, version: &Version, detail: &str) -> Rect {
    let size = vec2(ui.available_width(), ROW);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    let line = egui::Stroke::new(1.0, cx.p.line);
    painter.hline(rect.x_range(), rect.top(), line);
    let text = version.to_string();
    let left = pos2(rect.left() + 2.0, rect.center().y);
    let font = theme::medium(BODY);
    let end = widgets::put_text(painter, left, &text, font, cx.p.ink, 180.0);
    let beside = pos2(end + 10.0, left.y);
    let font = theme::regular(SMALL);
    widgets::put_text(painter, beside, detail, font, cx.p.soft, 170.0);
    let id = Id::unique("version-line").with(&text);
    let heard = [&*text, detail].join(" ");
    widgets::spoken(ui, rect, id, heard.trim());
    rect
}

/// Un bouton d'une ligne : ce que dit un lecteur d'écran, ce qui est écrit, et son allure.
type RowButton = (String, &'static str, Look);

/// Pose ces boutons à droite de la ligne ; rend celui sur lequel on a cliqué.
fn buttons(ui: &mut Ui, line: Rect, all: &[RowButton]) -> Option<usize> {
    let wide = |b: &RowButton| Button::new(b.1, b.2).width(ui) + 4.0;
    let mut x = line.right() + 4.0 - all.iter().map(wide).sum::<f32>();
    let mut clicked = None;
    for (i, (name, text, look)) in all.iter().enumerate() {
        let button = Button::new(text, *look).name(name);
        let min = pos2(x, line.center().y - 15.0);
        let rect = Rect::from_min_size(min, vec2(button.width(ui), 30.0));
        x = rect.right() + 4.0;
        let id = Id::unique("version-button").with(name);
        if button.show_at(ui, rect, id).clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

fn installed_row(ui: &mut Ui, cx: &mut Cx<'_>, version: &Version, next: bool) {
    let running = cx.versions.is_running(version);
    let removing = Change::Remove(version.clone());
    let marks = [
        (running, "versions.this_one"),
        (next, "versions.is_default"),
        (cx.versions.change() == Some(&removing), "versions.removing"),
    ];
    let marks = marks.iter().filter(|m| m.0).map(|m| cx.tr(m.1));
    let line = row(ui, cx, version, &marks.collect::<Vec<_>>().join(" · "));
    if cx.versions.change().is_some() {
        return;
    }
    let text = version.to_string();
    let args = [("version", &*text)];
    let (mut all, mut actions) = (Vec::new(), Vec::new());
    if !next {
        let name = cx.tr_with("versions.make_default_name", &args);
        all.push((name, cx.tr("versions.make_default"), Look::Edged));
        actions.push(Action::OpenByDefault(Some(version.clone())));
    }
    if !running {
        let name = cx.tr_with("versions.remove_name", &args);
        all.push((name, cx.tr("versions.remove"), Look::Plain));
        actions.push(Action::RemoveVersion(version.clone()));
    }
    if let Some(i) = buttons(ui, line, &all) {
        cx.play(Cue::Press);
        cx.push(actions.swap_remove(i));
    }
}

fn published(ui: &mut Ui, cx: &mut Cx<'_>) {
    let soft = |ui: &mut Ui, cx: &Cx<'_>, key| {
        widgets::paragraph(ui, cx.tr(key), theme::regular(BODY), cx.p.soft);
    };
    let installable = cx.versions.installable();
    let installable = installable.map(|all| all.into_iter().cloned().collect::<Vec<_>>());
    match installable {
        _ if cx.versions.is_fetching() => soft(ui, cx, "versions.fetching"),
        Some(all) if all.is_empty() => soft(ui, cx, "versions.up_to_date"),
        Some(all) => {
            for release in &all {
                published_row(ui, cx, release);
            }
        }
        // La lecture a échoué, un message a dit pourquoi.
        None => {
            let again = Button::new(cx.tr("versions.fetch"), Look::Edged);
            if again.show(ui).clicked() {
                cx.push(Action::FetchVersions);
            }
        }
    }
}

fn published_row(ui: &mut Ui, cx: &mut Cx<'_>, release: &Release) {
    let version = &release.version;
    let installing = cx.versions.change() == Some(&Change::Install(version.clone()));
    let detail = if installing {
        cx.tr("versions.installing")
    } else if release.is_stable() {
        ""
    } else {
        cx.tr("versions.prerelease")
    };
    let line = row(ui, cx, version, detail);
    let text = version.to_string();
    let args = [("version", &*text)];
    let name = cx.tr_with("versions.notes_name", &args);
    let mut all = vec![(name, cx.tr("versions.notes"), Look::Plain)];
    if cx.versions.change().is_none() {
        let name = cx.tr_with("versions.install_name", &args);
        all.push((name, cx.tr("versions.install"), Look::Edged));
    }
    match buttons(ui, line, &all) {
        Some(0) => read_notes(ui, release),
        Some(_) => {
            cx.play(Cue::Press);
            cx.push(Action::InstallVersion(version.clone()));
        }
        None => {}
    }
}

fn read_notes(ui: &Ui, release: &Release) {
    let page = egui::OpenUrl::new_tab(&release.page);
    ui.ctx().open_url(page);
}

// --- La carte du menu ---

/// Une nouvelle version : l'installer, lire ce qu'elle apporte, ou la remettre à demain.
pub fn offer(ui: &mut Ui, cx: &mut Cx<'_>, rect: Rect) {
    let Some(release) = cx.versions.offer().cloned() else {
        return;
    };
    let p = cx.p;
    let base = Id::unique("version-offer");
    let painter = ui.painter();
    painter.add(p.rest().as_shape(rect, 10));
    painter.rect(rect, 10, p.lift, p.rim(), egui::StrokeKind::Outside);
    let left = rect.left() + 12.0;
    let room = rect.width() - 24.0;
    let text = release.version.to_string();
    let args = [("version", &*text)];

    let installing = cx.versions.change() == Some(&Change::Install(release.version.clone()));
    let title = match installing {
        true => cx.tr("versions.installing"),
        false => cx.tr("versions.new"),
    };
    let at = pos2(left, rect.top() + 18.0);
    widgets::put_text(painter, at, title, theme::regular(SMALL), p.soft, room);
    let name = format!("TrackStorm {text}");
    let at = pos2(left, rect.top() + 38.0);
    widgets::put_text(painter, at, &name, theme::medium(BODY), p.ink, room);
    let heard = Rect::from_min_size(rect.min, vec2(rect.width(), 50.0));
    let said = format!("{title}{}{name}", cx.lang.colon());
    widgets::spoken(ui, heard, base.with("text"), &said);

    if !installing {
        let notes = Button::new(cx.tr("versions.notes"), Look::Plain);
        let wide = notes.width(ui);
        let corner = pos2(rect.right() - 4.0 - wide, rect.top() + 4.0);
        let place = Rect::from_min_size(corner, vec2(wide, 28.0));
        let spoken = cx.tr_with("versions.notes_name", &args);
        let notes = notes.name(&spoken);
        if notes.show_at(ui, place, base.with("notes")).clicked() {
            read_notes(ui, &release);
        }
    }
    if cx.versions.change().is_some() {
        return;
    }
    let install = Button::new(cx.tr("versions.install"), Look::Edged);
    let wide = install.width(ui);
    let place = Rect::from_min_size(pos2(left, rect.bottom() - 42.0), vec2(wide, 30.0));
    let spoken = cx.tr_with("versions.install_name", &args);
    let install = install.name(&spoken);
    if install.show_at(ui, place, base.with("install")).clicked() {
        cx.play(Cue::Press);
        cx.push(Action::InstallVersion(release.version.clone()));
    }
    let later = Button::new(cx.tr("versions.later"), Look::Plain);
    let corner = pos2(place.right() + 4.0, place.top());
    let place = Rect::from_min_size(corner, vec2(later.width(ui), 30.0));
    if later.show_at(ui, place, base.with("later")).clicked() {
        cx.play(Cue::Close);
        cx.push(Action::DismissOffer);
    }
}
