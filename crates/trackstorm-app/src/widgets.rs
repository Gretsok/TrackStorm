//! Petits composants, dessinés à la main pour être nets et légers. Chacun a un nom lisible par un
//! lecteur d'écran, répond au clavier et montre son focus.

use crate::{
    icons::{Icon, phase_glyph},
    motion,
    snapshot::Snapshot,
    theme::{self, BODY, Palette, RADIUS_CONTROL, SMALL},
};
use egui::{
    Align2, Color32, CornerRadius, FontId, Galley, Id, Painter, Pos2, Rect, Response, Role, Sense,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo,
    epaint::text::{LayoutJob, TextWrapping},
    pos2, vec2,
};
use std::sync::Arc;
use trackstorm_core::{Author, Phase};
use trackstorm_i18n::Lang;

/// Texte sur une ligne, coupé par « … » au-delà de `width`.
pub fn line(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> Arc<Galley> {
    // Un compte rendu peut contenir des retours à la ligne : une cellule n'en montre qu'une.
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut job = LayoutJob::simple_singleline(text, font, color);
    job.wrap = TextWrapping {
        max_width: width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    painter.layout_job(job)
}

/// Pose un texte centré en hauteur sur `left` ; rend le bord droit.
pub fn put(painter: &Painter, left: Pos2, galley: Arc<Galley>) -> f32 {
    let size = galley.size();
    let at = pos2(left.x, (left.y - size.y / 2.0).round());
    painter.galley(at, galley, Color32::PLACEHOLDER);
    left.x + size.x
}

pub fn put_text(
    painter: &Painter,
    left: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> f32 {
    put(painter, left, line(painter, text, font, color, width))
}

/// Anneau de focus : visible au clavier, jamais après un simple clic.
pub fn focus_ring(ui: &Ui, response: &Response, radius: u8) {
    if response.has_focus() {
        let color = Palette::of(ui.ctx()).focus;
        ui.painter().rect_stroke(
            response.rect.shrink(1.0),
            CornerRadius::same(radius),
            Stroke::new(2.0, color),
            StrokeKind::Inside,
        );
    }
}

/// Zone cliquable avec son nom. Le reste se dessine par-dessus.
pub fn area(ui: &Ui, rect: Rect, id: Id, name: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Fond qui apparaît au survol.
pub fn hover_fill(ui: &Ui, response: &Response, radius: u8) {
    let t = motion::hover_progress(response);
    if t > 0.0 {
        let over = Palette::of(ui.ctx()).over.gamma_multiply(t);
        ui.painter().rect_filled(response.rect, radius, over);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// L'action principale : une seule par endroit.
    Main,
    /// Bordé.
    Edged,
    /// Sans bord.
    Plain,
}

pub struct Button<'a> {
    text: &'a str,
    name: Option<&'a str>,
    look: Look,
    icon: Option<Icon>,
    height: f32,
    badge: Option<usize>,
    show_text: bool,
}

impl<'a> Button<'a> {
    pub fn new(text: &'a str, look: Look) -> Self {
        Self {
            text,
            name: None,
            look,
            icon: None,
            height: 32.0,
            badge: None,
            show_text: true,
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Ce que dit un lecteur d'écran, si le texte affiché ne suffit pas.
    pub fn name(mut self, name: &'a str) -> Self {
        self.name = Some(name);
        self
    }

    pub fn big(mut self) -> Self {
        self.height = 36.0;
        self
    }

    pub fn badge(mut self, count: usize) -> Self {
        self.badge = (count > 0).then_some(count);
        self
    }

    /// Icône seule quand la place manque.
    pub fn text_if(mut self, show: bool) -> Self {
        self.show_text = show || self.icon.is_none();
        self
    }

    fn font(&self) -> FontId {
        theme::medium(if self.height > 33.0 { BODY } else { SMALL })
    }

    fn colors(&self, p: &Palette) -> (Color32, Color32) {
        match self.look {
            Look::Main => (p.card, p.card),
            Look::Edged => (p.ink, p.ink),
            Look::Plain => (p.ink, p.soft),
        }
    }

    fn padding(&self) -> f32 {
        match self.look {
            Look::Plain => 9.0,
            _ if self.height > 33.0 => 16.0,
            _ => 13.0,
        }
    }

    pub fn width(&self, ui: &Ui) -> f32 {
        let p = Palette::of(ui.ctx());
        let text = line(ui.painter(), self.text, self.font(), p.ink, f32::INFINITY);
        let text = if self.show_text { text.size().x } else { 0.0 };
        let icon = if self.icon.is_some() { 14.0 } else { 0.0 };
        let gap = if self.icon.is_some() && self.show_text {
            7.0
        } else {
            0.0
        };
        let badge = if self.badge.is_some() { 25.0 } else { 0.0 };
        (self.padding() * 2.0 + icon + gap + text + badge).ceil()
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let (rect, _) = ui.allocate_exact_size(vec2(self.width(ui), self.height), Sense::hover());
        let id = ui.next_auto_id().with(self.text);
        ui.skip_ahead_auto_ids(1);
        self.show_at(ui, rect, id)
    }

    pub fn show_at(self, ui: &mut Ui, rect: Rect, id: Id) -> Response {
        let p = Palette::of(ui.ctx());
        let response = area(ui, rect, id, self.name.unwrap_or(self.text));
        let hover = motion::hover_progress(&response);
        let down = response.is_pointer_button_down_on();
        let scale = motion::press_scale(ui.ctx(), id, down);
        let transform = motion::scaled_about(rect.center(), scale);
        let (ink, icon_ink) = self.colors(p);
        motion::paint_transformed(ui, transform, |ui| {
            let painter = ui.painter();
            match self.look {
                Look::Main => {
                    let fill = p.ink.lerp_to_gamma(p.ink_hover, hover);
                    painter.rect_filled(rect, RADIUS_CONTROL, fill);
                }
                Look::Edged => {
                    painter.rect(
                        rect,
                        RADIUS_CONTROL,
                        p.over.gamma_multiply(hover),
                        Stroke::new(1.0, p.edge),
                        StrokeKind::Inside,
                    );
                }
                Look::Plain => {
                    painter.rect_filled(rect, RADIUS_CONTROL, p.over.gamma_multiply(hover));
                }
            }
            let mut x = rect.left() + self.padding();
            if let Some(icon) = self.icon {
                icon.paint(painter, pos2(x + 7.0, rect.center().y), 14.0, icon_ink, 0.0);
                x += 21.0;
            }
            if self.show_text {
                let room = rect.right() - x - 4.0;
                let left = pos2(x, rect.center().y);
                x = put_text(painter, left, self.text, self.font(), ink, room) + 7.0;
            }
            if let Some(count) = self.badge {
                let center = pos2(x + 9.0, rect.center().y);
                count_in(painter, center, count, p.run_soft, p.run);
            }
        });
        focus_ring(ui, &response, RADIUS_CONTROL);
        response
    }
}

/// Compteur orange : ce qui attend une personne, et rien d'autre.
pub fn counter(painter: &Painter, p: &Palette, center: Pos2, count: usize) -> Rect {
    count_in(painter, center, count, p.accent, p.on_accent)
}

fn count_in(painter: &Painter, center: Pos2, count: usize, fill: Color32, ink: Color32) -> Rect {
    let text = if count > 99 {
        "99+".to_owned()
    } else {
        count.to_string()
    };
    let galley = line(painter, &text, theme::semibold(12.0), ink, 40.0);
    let size = vec2((galley.size().x + 11.0).max(20.0), 20.0);
    let rect = Rect::from_center_size(center, size);
    painter.rect_filled(rect, 10.0, fill);
    put(
        painter,
        pos2(center.x - galley.size().x / 2.0, center.y),
        galley,
    );
    rect
}

/// Bouton fait d'une seule icône.
pub fn icon_button(ui: &Ui, rect: Rect, id: Id, icon: Icon, name: &str) -> Response {
    let p = Palette::of(ui.ctx());
    let response = area(ui, rect, id, name).on_hover_text(name);
    hover_fill(ui, &response, 7);
    let t = motion::hover_progress(&response);
    let ink = p.soft.lerp_to_gamma(p.ink, t);
    icon.paint(ui.painter(), rect.center(), 14.0, ink, 0.0);
    focus_ring(ui, &response, 7);
    response
}

/// Choix entre quelques mots ; le curseur glisse vers celui qu'on prend.
pub fn segmented(
    ui: &mut Ui,
    lang: Lang,
    id: Id,
    name: &str,
    labels: &[&str],
    chosen: usize,
) -> Option<usize> {
    let p = Palette::of(ui.ctx());
    let widths = segment_widths(ui, labels);
    let size = vec2(
        widths.iter().sum::<f32>() + 4.0 + 2.0 * (labels.len() as f32 - 1.0),
        32.0,
    );
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 9.0, p.well);
    let mut x = rect.left() + 2.0;
    let places: Vec<_> = widths
        .iter()
        .map(|w| {
            let place = Rect::from_min_size(pos2(x, rect.top() + 2.0), vec2(*w, 28.0));
            x += w + 2.0;
            place
        })
        .collect();
    if let Some(place) = places.get(chosen) {
        // Rapporté au bord du choix : un défilement ne doit pas faire courir le curseur.
        let inside = place.translate(-rect.min.to_vec2());
        let knob = motion::glide_rect(ui.ctx(), id.with("knob"), inside);
        lifted(
            ui.painter(),
            p,
            knob.translate(rect.min.to_vec2()),
            7,
            p.lift,
        );
    }
    let mut picked = None;
    for (i, (label, place)) in labels.iter().zip(places).enumerate() {
        let response = ui.interact(place, id.with(i), Sense::click());
        response.widget_info(|| {
            WidgetInfo::selected(
                Role::RadioButton,
                true,
                i == chosen,
                format!("{name}{}{label}", lang.colon()),
            )
        });
        let hover = motion::hover_progress(&response);
        let ink = if i == chosen {
            p.ink
        } else {
            p.soft.lerp_to_gamma(p.ink, hover)
        };
        let painter = ui.painter();
        painter.text(
            place.center(),
            Align2::CENTER_CENTER,
            *label,
            theme::medium(SMALL),
            ink,
        );
        focus_ring(ui, &response, 7);
        if response.clicked() && i != chosen {
            picked = Some(i);
        }
    }
    picked
}

fn segment_widths(ui: &Ui, labels: &[&str]) -> Vec<f32> {
    let measure = |label: &&str| {
        let galley = line(
            ui.painter(),
            label,
            theme::medium(SMALL),
            Color32::BLACK,
            f32::INFINITY,
        );
        (galley.size().x + 24.0).ceil()
    };
    labels.iter().map(measure).collect()
}

pub fn segmented_width(ui: &Ui, labels: &[&str]) -> f32 {
    segment_widths(ui, labels).iter().sum::<f32>() + 4.0 + 2.0 * (labels.len() as f32 - 1.0)
}

/// Surface posée : une ombre légère et un filet.
pub fn lifted(painter: &Painter, p: &Palette, rect: Rect, radius: u8, fill: Color32) {
    painter.add(p.rest().as_shape(rect, radius));
    painter.rect(rect, radius, fill, p.rim(), StrokeKind::Outside);
}

/// Largeur de la pastille d'un état.
pub fn pill_width(painter: &Painter, label: &str) -> f32 {
    let text = line(
        painter,
        label,
        theme::medium(SMALL),
        Color32::BLACK,
        f32::INFINITY,
    );
    text.size().x + 35.0
}

/// Pastille d'un état : un signe, un mot, une couleur. `beat` de 0 à 1 : elle vient de changer.
pub fn pill(
    painter: &Painter,
    p: &Palette,
    left: Pos2,
    phase: Phase,
    label: &str,
    room: f32,
    drawn: f32,
) -> Rect {
    let (ink, fill) = p.phase(phase);
    let width = pill_width(painter, label).min(room);
    let rect = Rect::from_min_size(pos2(left.x, left.y - 12.0), vec2(width, 24.0));
    if let Some(fill) = fill {
        painter.rect_filled(rect, 7.0, fill);
    }
    let center = pos2(rect.left() + 13.0, rect.center().y);
    phase_glyph(painter, center, phase, p.glyph(phase), p.card, 1.0, drawn);
    let at = pos2(rect.left() + 26.0, rect.center().y);
    put_text(painter, at, label, theme::medium(SMALL), ink, width - 33.0);
    rect
}

/// Pastille d'une personne (ronde) ou d'un agent (carrée), avec son initiale.
pub fn avatar(
    painter: &Painter,
    p: &Palette,
    center: Pos2,
    size: f32,
    snapshot: &Snapshot,
    who: &Author,
) {
    let name = snapshot.short_name(who);
    let initial = name.chars().find(|c| c.is_alphanumeric()).unwrap_or('?');
    let initial = initial.to_uppercase().collect::<String>();
    let (ink, fill, radius) = match who {
        Author::Human(_) => (p.card, p.ink, size / 2.0),
        Author::Agent(id) => {
            let number = snapshot.project.session(*id).map_or(1, |s| s.number);
            let (ink, fill) = p.agent(number);
            (ink, fill, size * 0.32)
        }
        Author::System => (p.soft, p.well, size * 0.32),
    };
    painter.rect_filled(
        Rect::from_center_size(center, Vec2::splat(size)),
        radius,
        fill,
    );
    let font = theme::semibold((size * 0.52).round());
    painter.text(center, Align2::CENTER_CENTER, initial, font, ink);
}

/// Un trait par point à vérifier. `shown` : points déjà remplis à l'écran, pour les voir se
/// remplir un à un. Au-delà de douze, une seule barre reste lisible.
pub fn segments(painter: &Painter, p: &Palette, rect: Rect, total: usize, shown: f32) {
    if total == 0 {
        return;
    }
    let pieces = if total > 12 { 1 } else { total };
    let gap = if rect.width() > 100.0 { 3.0 } else { 2.0 };
    let width = (rect.width() - gap * (pieces as f32 - 1.0)) / pieces as f32;
    let shown = shown * pieces as f32 / total as f32;
    for i in 0..pieces {
        let left = rect.left() + i as f32 * (width + gap);
        let piece = Rect::from_min_size(pos2(left, rect.top()), vec2(width, rect.height()));
        painter.rect_filled(piece, 2.0, p.track);
        let part = (shown - i as f32).clamp(0.0, 1.0);
        if part > 0.0 {
            let full = Rect::from_min_size(piece.min, vec2(width * part, piece.height()));
            painter.rect_filled(full, 2.0, p.done);
        }
    }
}

/// Case à cocher d'une ligne.
pub fn tick_box(painter: &Painter, p: &Palette, center: Pos2, on: bool) {
    let rect = Rect::from_center_size(center, Vec2::splat(15.0));
    if on {
        painter.rect_filled(rect, 4.5, p.focus);
        Icon::Check.paint(painter, center, 11.0, p.card, 0.0);
    } else {
        painter.rect_stroke(rect, 4.5, Stroke::new(1.4, p.off), StrokeKind::Inside);
    }
}

/// Champ d'une ligne dans son cadre. Rend la réponse et si la personne a validé.
pub struct Field<'a> {
    pub id: Id,
    pub name: &'a str,
    pub hint: &'a str,
    pub framed: bool,
    pub icon: Option<Icon>,
    /// Place gardée à droite, pour un bouton.
    pub right: f32,
}

impl Field<'_> {
    pub fn show(&self, ui: &mut Ui, rect: Rect, text: &mut String) -> (Response, bool) {
        let p = Palette::of(ui.ctx());
        let has_focus = ui.memory(|m| m.has_focus(self.id));
        if self.framed {
            let stroke = if has_focus {
                Stroke::new(1.5, p.focus)
            } else {
                Stroke::new(1.0, p.edge)
            };
            let painter = ui.painter();
            painter.rect(rect, RADIUS_CONTROL, p.card, stroke, StrokeKind::Inside);
        } else if self.icon.is_some() {
            ui.painter().rect_filled(rect, RADIUS_CONTROL, p.well);
            if has_focus {
                let stroke = Stroke::new(1.5, p.focus);
                let painter = ui.painter();
                painter.rect_stroke(rect, RADIUS_CONTROL, stroke, StrokeKind::Inside);
            }
        }
        let mut left = 11.0;
        if let Some(icon) = self.icon {
            let center = pos2(rect.left() + 16.0, rect.center().y);
            icon.paint(ui.painter(), center, 14.0, p.soft, 0.0);
            left = 30.0;
        }
        let inside = Rect::from_min_max(
            pos2(rect.left() + left, rect.top()),
            pos2(rect.right() - 8.0 - self.right, rect.bottom()),
        );
        let size = if self.icon.is_some() { SMALL } else { BODY };
        let edit = egui::TextEdit::singleline(text)
            .id(self.id)
            .font(theme::regular(size))
            .text_color(p.ink)
            .hint_text(egui::RichText::new(self.hint).color(p.soft))
            .frame(egui::Frame::NONE)
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(inside.width());
        let response = ui.put(inside, edit.min_size(inside.size()));
        name_field(ui, &response, self.name);
        let entered = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        (response, entered)
    }
}

/// Nom d'un champ de texte pour les lecteurs d'écran.
pub fn name_field(ui: &Ui, response: &Response, name: &str) {
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_label(name.to_owned());
    });
}

/// Une phrase à part, à partir d'un texte fait pour entrer dans une autre.
pub fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).chain(['.']).collect()
}

/// Paragraphe sur plusieurs lignes, dans la largeur disponible.
pub fn paragraph(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> Response {
    let text = egui::RichText::new(text).font(font).color(color);
    ui.add(egui::Label::new(text).wrap().selectable(true))
}

/// Dit à un lecteur d'écran un texte peint directement.
pub fn spoken(ui: &Ui, rect: Rect, id: Id, text: &str) {
    let response = ui.interact(rect, id, egui::Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, text));
}

/// Un enfant posé exactement dans `rect`.
pub fn within<R>(ui: &mut Ui, rect: Rect, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let builder = UiBuilder::new().id_salt(name).max_rect(rect);
    ui.scope_builder(builder, |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(rect));
        add(ui)
    })
    .inner
}
