//! De courts messages en bas de l'écran : un refus, une erreur, une chose faite. Ils s'en vont
//! seuls, et un lecteur d'écran les lit.

use crate::{
    icons::Icon,
    motion,
    state::{Action, Cx},
    theme::{self, BODY},
    widgets,
};
use egui::{Id, Rect, Sense, Ui, pos2, vec2};

const STAY: f64 = 7.0;

pub struct Notice {
    pub id: u64,
    pub text: String,
    pub error: bool,
    pub since: f64,
    /// Attend d'être fermé : un risque pour les données ne s'efface pas seul.
    pub lasting: bool,
}

#[derive(Default)]
pub struct Notices {
    list: Vec<Notice>,
    next: u64,
}

impl Notices {
    pub fn add(&mut self, text: String, error: bool, now: f64) {
        self.push(text, error, now, false);
    }

    /// Une chose faite pendant qu'on regardait peut-être ailleurs : reste jusqu'à ce qu'on la ferme.
    pub fn keep(&mut self, text: String) {
        self.push(text, false, 0.0, true);
    }

    /// Un avertissement, qui reste jusqu'à ce qu'on le ferme.
    pub fn warn(&mut self, text: String) {
        self.push(text, true, 0.0, true);
    }

    fn push(&mut self, text: String, error: bool, since: f64, lasting: bool) {
        // Le même message deux fois de suite n'en dit pas plus.
        self.list.retain(|n| n.text != text);
        self.next += 1;
        self.list.push(Notice {
            id: self.next,
            text,
            error,
            since,
            lasting,
        });
        let extra = self.list.len().saturating_sub(4);
        self.list.drain(..extra);
    }

    pub fn dismiss(&mut self, id: u64) {
        self.list.retain(|n| n.id != id);
    }

    pub fn forget_old(&mut self, now: f64) {
        self.list.retain(|n| n.lasting || now - n.since < STAY);
    }

    pub fn show(&self, ui: &Ui, cx: &mut Cx<'_>, screen: Rect) {
        let p = cx.p;
        let ctx = ui.ctx().clone();
        let mut bottom = screen.bottom() - 20.0;
        for notice in self.list.iter().rev() {
            let id = Id::unique("notice").with(notice.id);
            if !notice.lasting {
                let left = STAY - (motion::now(&ctx) - notice.since);
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.05)));
            }
            let width = (screen.width() - 40.0).min(420.0);
            let font = theme::regular(BODY);
            let job =
                egui::text::LayoutJob::simple(notice.text.clone(), font, p.card, width - 78.0);
            let galley = ctx.fonts_mut(|f| f.layout_job(job));
            let size = vec2(galley.size().x + 78.0, galley.size().y + 24.0);
            bottom -= size.y;
            let real = Rect::from_min_size(pos2(screen.right() - 20.0 - size.x, bottom), size);
            bottom -= 8.0;
            let t = motion::appearance_progress(&ctx, id, 0.3);
            let area = egui::Area::new(id)
                .order(egui::Order::Tooltip)
                .fixed_pos(real.min)
                .constrain(false);
            area.show(&ctx, |ui| {
                ui.allocate_exact_size(size, Sense::hover());
                ui.set_opacity(motion::ease_out(t));
                let rise = 14.0 * (1.0 - motion::spring(t));
                let transform = egui::emath::TSTransform::from_translation(vec2(0.0, rise));
                motion::paint_transformed(ui, transform, |ui| {
                    let painter = ui.painter();
                    painter.add(p.float().as_shape(real, 11));
                    painter.rect_filled(real, 11, p.ink);
                    let y = real.center().y;
                    let icon = if notice.error {
                        Icon::Close
                    } else {
                        Icon::Check
                    };
                    let ink = if notice.error { p.accent } else { p.card };
                    icon.paint(painter, pos2(real.left() + 21.0, y), 14.0, ink, 0.0);
                    let at = pos2(real.left() + 38.0, real.top() + 12.0);
                    painter.galley(at, galley, p.card);
                    let center = pos2(real.right() - 20.0, y);
                    let button = Rect::from_center_size(center, vec2(26.0, 26.0));
                    let name = cx.tr("app.dismiss");
                    let response = widgets::area(ui, button, id.with("close"), name);
                    let hover = motion::hover_progress(&response);
                    let fill = p.card.gamma_multiply(0.16 * hover);
                    ui.painter().rect_filled(button, 7, fill);
                    Icon::Close.paint(ui.painter(), center, 11.0, p.card, 0.0);
                    if response.clicked() {
                        cx.push(Action::DismissNotice(notice.id));
                    }
                    let text = ui.interact(real, id.with("text"), Sense::hover());
                    ctx.accesskit_node_builder(text.id, |node| {
                        node.set_role(egui::accesskit::Role::Status);
                        node.set_label(notice.text.clone());
                        node.set_live(egui::accesskit::Live::Polite);
                    });
                });
            });
        }
    }
}
