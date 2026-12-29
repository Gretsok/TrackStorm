//! Une capture en grand : elle part de sa vignette et y retourne.

use crate::{
    motion,
    pictures::{Detail, Shown},
    state::Cx,
    theme::{self, BODY},
    widgets::{self, Button, Look},
};
use egui::{Color32, Id, Key, Rect, Sense, Ui, pos2, vec2};
use trackstorm_sound::Cue;

const CLOSE: f32 = 0.2;

pub fn show(ui: &Ui, cx: &mut Cx<'_>, screen: Rect) {
    let Some(zoom) = cx.screen.zoom.clone() else {
        return;
    };
    let ctx = ui.ctx().clone();
    let p = cx.p;
    let id = Id::unique("zoom").with((zoom.slot, zoom.number));
    let closing = cx.screen.zoom_closing;
    let leave = closing.map_or(0.0, |at| motion::progress(&ctx, at, CLOSE));
    if closing.is_some() && leave >= 1.0 {
        cx.screen.zoom = None;
        cx.screen.zoom_closing = None;
        return;
    }
    let enter = motion::settle(motion::appearance_progress(&ctx, id, 0.34));
    let open = enter * (1.0 - motion::ease_out(leave));
    let area = egui::Area::new(id)
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .constrain(false);
    let mut close = false;
    area.show(&ctx, |ui| {
        ui.set_clip_rect(screen);
        let ground = ui.interact(screen, id.with("ground"), Sense::click());
        close |= ground.clicked();
        ui.painter()
            .rect_filled(screen, 0.0, p.veil.gamma_multiply(open));
        let full = cx
            .pictures
            .get(&ctx, (zoom.slot, zoom.number, Detail::Full));
        // En attendant la grande, celle de la fiche : l'image ne clignote pas.
        let texture = match full {
            Shown::Ready(texture) => Some(texture),
            _ => match cx
                .pictures
                .get(&ctx, (zoom.slot, zoom.number, Detail::Card))
            {
                Shown::Ready(texture) => Some(texture),
                _ => None,
            },
        };
        let room = screen.shrink2(vec2(40.0, 72.0)).translate(vec2(0.0, -16.0));
        if let Some(texture) = &texture {
            let size = texture.resolution_vec2();
            let scale = (room.width() / size.x).min(room.height() / size.y);
            // Une petite image n'est pas agrandie au point de se brouiller.
            let scale = scale.min(2.0);
            let target = Rect::from_center_size(room.center(), size * scale);
            let rect = zoom.from.lerp_towards(&target, open);
            let shown = Color32::WHITE.gamma_multiply(open.min(0.35) / 0.35);
            let image = egui::Image::new(texture).corner_radius(10).tint(shown);
            image.paint_at(ui, rect);
        } else {
            let text = cx.tr("app.image_missing");
            let font = theme::regular(BODY);
            let at = egui::Align2::CENTER_CENTER;
            ui.painter()
                .text(room.center(), at, text, font, Color32::WHITE);
        }
        ui.set_opacity(open);
        let white = Color32::from_gray(240);
        let y = screen.bottom() - 40.0;
        let button = Button::new(cx.tr("app.close"), Look::Plain);
        let width = button.width(ui) + 10.0;
        let font = theme::regular(BODY);
        let text = widgets::line(
            ui.painter(),
            &zoom.caption,
            font,
            white,
            screen.width() - 200.0,
        );
        let total = text.size().x + 16.0 + width;
        let left = screen.center().x - total / 2.0;
        let end = widgets::put(ui.painter(), pos2(left, y), text);
        let rect = Rect::from_min_size(pos2(end + 16.0, y - 16.0), vec2(width, 32.0));
        let label = cx.tr("app.close");
        let response = widgets::area(ui, rect, id.with("close"), label);
        ui.painter().rect_filled(rect, 8, Color32::WHITE);
        let ink = Color32::from_rgb(21, 22, 26);
        let at = egui::Align2::CENTER_CENTER;
        ui.painter()
            .text(rect.center(), at, label, theme::medium(13.0), ink);
        widgets::focus_ring(ui, &response, 8);
        close |= response.clicked();
    });
    close |= ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
    if close && closing.is_none() {
        cx.play(Cue::Close);
        cx.screen.zoom_closing = Some(motion::now(&ctx));
        ctx.request_repaint();
    }
}
