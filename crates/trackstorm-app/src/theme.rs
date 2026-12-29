//! Identité visuelle : seul fichier où naît une couleur.
//!
//! Beaucoup de blanc, une seule police, des filets fins. L'orange dit ce qui attend la personne, le
//! bleu ce qui avance, le vert ce qui est fait, le rouge ce qui est en retard. Tout le reste est
//! neutre. Chaque état a aussi un signe et un mot : la couleur n'est jamais seule à parler.

use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak,
    Shadow, Stroke, TextStyle, Theme, Visuals,
    epaint::{Margin, text::VariationCoords},
    style::WidgetVisuals,
    vec2,
};
use std::sync::Arc;
use trackstorm_core::Phase;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    pub dark: bool,
    /// Derrière tout.
    pub ground: Color32,
    /// Feuille et fiche.
    pub card: Color32,
    /// Ce qui se soulève : menus, cartes, curseur d'un choix.
    pub lift: Color32,
    /// Creux : recherche, fond d'un choix.
    pub well: Color32,
    /// Survol, posé par-dessus n'importe quel fond.
    pub over: Color32,
    pub row_hover: Color32,
    pub row_picked: Color32,
    pub ink: Color32,
    pub ink_hover: Color32,
    pub soft: Color32,
    pub line: Color32,
    pub grid: Color32,
    /// Contour d'un champ ou d'un bouton.
    pub edge: Color32,
    pub track: Color32,
    pub off: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub ask: Color32,
    pub ask_soft: Color32,
    pub run: Color32,
    pub run_soft: Color32,
    pub done: Color32,
    pub late: Color32,
    /// Focus clavier et choix.
    pub focus: Color32,
    pub veil: Color32,
    /// Une teinte par agent, dans l'ordre d'arrivée.
    pub agents: [Color32; 6],
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Palette {
    pub const LIGHT: Self = Self {
        dark: false,
        ground: rgb(0xF3F3F5),
        card: rgb(0xFFFFFF),
        lift: rgb(0xFFFFFF),
        well: rgb(0xF1F1F4),
        over: Color32::from_rgba_premultiplied(1, 1, 2, 14),
        row_hover: rgb(0xFAFAFB),
        row_picked: rgb(0xF1F5FE),
        ink: rgb(0x16171B),
        ink_hover: rgb(0x33353C),
        soft: rgb(0x666973),
        line: rgb(0xE6E6EA),
        grid: rgb(0xEBEBEF),
        edge: rgb(0xD5D6DC),
        track: rgb(0xDEDFE4),
        off: rgb(0xA4A7B0),
        accent: rgb(0xFF6A33),
        on_accent: rgb(0x1F0B02),
        ask: rgb(0xAF3A0B),
        ask_soft: rgb(0xFFF0E8),
        run: rgb(0x2458C5),
        run_soft: rgb(0xEBF1FE),
        done: rgb(0x187A46),
        late: rgb(0xC2281D),
        focus: rgb(0x2F66DB),
        veil: Color32::from_rgba_premultiplied(13, 13, 16, 230),
        agents: [
            rgb(0x2458C5),
            rgb(0x0B6B7C),
            rgb(0x9A2B77),
            rgb(0x7A5504),
            rgb(0x5B3FC4),
            rgb(0x2C6B2F),
        ],
    };

    pub const DARK: Self = Self {
        dark: true,
        ground: rgb(0x0C0D0F),
        card: rgb(0x141518),
        lift: rgb(0x1F2125),
        well: rgb(0x1D1E22),
        over: Color32::from_rgba_premultiplied(17, 17, 17, 17),
        row_hover: rgb(0x18191D),
        row_picked: rgb(0x182135),
        ink: rgb(0xEEEFF2),
        ink_hover: rgb(0xD2D4DA),
        soft: rgb(0x9B9EA9),
        line: rgb(0x26282D),
        grid: rgb(0x222429),
        edge: rgb(0x3A3D45),
        track: rgb(0x34373E),
        off: rgb(0x6E727D),
        accent: rgb(0xFF7A47),
        on_accent: rgb(0x1F0B02),
        ask: rgb(0xFFA680),
        ask_soft: rgb(0x2B1A13),
        run: rgb(0x93B5FF),
        run_soft: rgb(0x18233F),
        done: rgb(0x46C487),
        late: rgb(0xFF9184),
        focus: rgb(0x7FA8FF),
        veil: Color32::from_rgba_premultiplied(4, 5, 6, 237),
        agents: [
            rgb(0x93B5FF),
            rgb(0x62CBDF),
            rgb(0xF09CD0),
            rgb(0xE5BE62),
            rgb(0xB9A3FF),
            rgb(0x8FD18F),
        ],
    };

    pub fn of(ctx: &Context) -> &'static Self {
        match ctx.theme() {
            Theme::Dark => &Self::DARK,
            Theme::Light => &Self::LIGHT,
        }
    }

    /// Filet qui borde une surface posée sur le fond.
    pub fn rim(&self) -> Stroke {
        let color = if self.dark {
            Color32::from_white_alpha(18)
        } else {
            Color32::from_black_alpha(20)
        };
        Stroke::new(1.0, color)
    }

    fn shadow(&self, offset: i8, blur: u8, light: u8, dark: u8) -> Shadow {
        Shadow {
            offset: [0, offset],
            blur,
            spread: 0,
            color: Color32::from_black_alpha(if self.dark { dark } else { light }),
        }
    }

    /// Une carte posée.
    pub fn rest(&self) -> Shadow {
        self.shadow(1, 3, 15, 90)
    }

    /// Une carte survolée.
    pub fn raised(&self) -> Shadow {
        self.shadow(6, 18, 24, 120)
    }

    /// Un menu, une fiche par-dessus la feuille.
    pub fn float(&self) -> Shadow {
        self.shadow(12, 34, 41, 150)
    }

    /// Encre et fond d'un état.
    pub fn phase(&self, phase: Phase) -> (Color32, Option<Color32>) {
        match phase {
            Phase::Question | Phase::Review | Phase::Stopped => (self.ask, Some(self.ask_soft)),
            Phase::InProgress => (self.run, Some(self.run_soft)),
            Phase::Todo | Phase::Done | Phase::Cancelled => (self.soft, None),
        }
    }

    /// Le signe d'un état : le vert n'apparaît que là, par touches.
    pub fn glyph(&self, phase: Phase) -> Color32 {
        if phase == Phase::Done {
            self.done
        } else {
            self.phase(phase).0
        }
    }

    /// Teinte d'un agent, et fond de sa pastille.
    pub fn agent(&self, number: i64) -> (Color32, Color32) {
        let rank = usize::try_from(number.max(1) - 1).unwrap_or(0) % self.agents.len();
        let ink = self.agents[rank];
        (ink, self.card.lerp_to_gamma(ink, 0.14))
    }
}

/// Sur le voile sombre d'une capture en grand, le même dans les deux thèmes.
pub const OVER_VEIL: Color32 = Color32::from_gray(240);
/// Le mot d'un bouton blanc posé sur ce voile.
pub const VEIL_BUTTON_INK: Color32 = Color32::from_rgb(21, 22, 26);

pub const RADIUS_CONTROL: u8 = 8;
pub const RADIUS_SURFACE: u8 = 12;

pub const BODY: f32 = 14.0;
pub const SMALL: f32 = 13.0;

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

pub fn install(ctx: &Context) {
    ctx.set_fonts(fonts());
    for (theme, palette) in [
        (Theme::Light, &Palette::LIGHT),
        (Theme::Dark, &Palette::DARK),
    ] {
        ctx.set_visuals_of(theme, visuals(palette));
    }
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, regular(12.0)),
            (TextStyle::Body, regular(BODY)),
            (TextStyle::Button, medium(BODY)),
            (TextStyle::Heading, semibold(18.0)),
            (
                TextStyle::Monospace,
                FontId::new(SMALL, FontFamily::Monospace),
            ),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(12.0, 6.0);
        style.spacing.interact_size.y = 32.0;
        style.spacing.menu_margin = Margin::same(5);
        style.spacing.scroll = egui::style::ScrollStyle::floating();
        style.interaction.selectable_labels = false;
    });
}

static INTER: &[u8] = include_bytes!("../assets/fonts/InterVariable.ttf");

/// Une graisse de la police variable. Une coordonnée oubliée rendrait tout en normal, sans erreur :
/// un test le vérifie.
fn inter(weight: f32) -> FontData {
    let tweak = FontTweak {
        coords: VariationCoords::new([(b"wght", weight)]),
        ..FontTweak::default()
    };
    FontData::from_static(INTER).tweak(tweak)
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    // Les polices d'egui restent en secours, pour les symboles et les emoji.
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    for (name, weight, family) in [
        ("inter", 400.0, FontFamily::Proportional),
        ("inter-medium", 500.0, FontFamily::Name("medium".into())),
        ("inter-semibold", 600.0, FontFamily::Name("semibold".into())),
    ] {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(inter(weight)));
        let list = fonts.families.entry(family).or_insert(fallback.clone());
        list.insert(0, name.to_owned());
    }
    fonts
}

fn visuals(p: &Palette) -> Visuals {
    let mut v = if p.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let widget = |fill: Color32, border: Color32, text: Color32| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(1.0, border),
        corner_radius: CornerRadius::same(RADIUS_CONTROL),
        fg_stroke: Stroke::new(1.0, text),
        expansion: 0.0,
    };
    v.widgets.noninteractive = widget(p.card, p.line, p.ink);
    v.widgets.inactive = widget(p.track, p.edge, p.ink);
    v.widgets.hovered = widget(p.edge, p.edge, p.ink);
    v.widgets.active = widget(p.edge, p.focus, p.ink);
    v.widgets.open = widget(p.well, p.edge, p.ink);
    v.selection.bg_fill = p.focus.gamma_multiply(0.28);
    v.selection.stroke = Stroke::new(1.0, p.focus);
    v.hyperlink_color = p.run;
    v.weak_text_color = Some(p.soft);
    v.extreme_bg_color = p.card;
    v.error_fg_color = p.late;
    v.panel_fill = p.ground;
    v.window_fill = p.lift;
    v.window_stroke = p.rim();
    v.window_corner_radius = CornerRadius::same(RADIUS_SURFACE);
    v.menu_corner_radius = CornerRadius::same(RADIUS_SURFACE);
    v.window_shadow = p.float();
    v.popup_shadow = p.float();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color32) -> f32 {
        let f = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn contrasts_meet_wcag_aa() {
        for p in [&Palette::LIGHT, &Palette::DARK] {
            let check = |name: &str, ink: Color32, ground: Color32, least: f32| {
                let r = contrast(ink, ground);
                assert!(r >= least, "sombre={} {name} : {r:.2}", p.dark);
            };
            let grounds = [p.ground, p.card, p.lift, p.well, p.row_hover, p.row_picked];
            for ground in grounds {
                for (name, ink) in [
                    ("encre", p.ink),
                    ("encre douce", p.soft),
                    ("demande", p.ask),
                    ("en cours", p.run),
                    ("retard", p.late),
                    ("fait", p.done),
                ] {
                    check(name, ink, ground, 4.5);
                }
                check("focus", p.focus, ground, 3.0);
            }
            check("demande sur son fond", p.ask, p.ask_soft, 4.5);
            check("encre sur demande", p.ink, p.ask_soft, 4.5);
            check("en cours sur son fond", p.run, p.run_soft, 4.5);
            check("compteur", p.on_accent, p.accent, 4.5);
            check("bouton principal", p.card, p.ink, 4.5);
            check("bouton principal survolé", p.card, p.ink_hover, 4.5);
            for number in 1..=6 {
                let (ink, fill) = p.agent(number);
                check("pastille", ink, fill, 4.5);
            }
        }
    }

    #[test]
    fn each_weight_is_really_there() {
        let ctx = Context::default();
        install(&ctx);
        ctx.run_ui(Default::default(), |_| {})
            .textures_delta
            .clear();
        let width = |font: FontId| {
            ctx.fonts_mut(|f| {
                let galley = f.layout_no_wrap("Recevoir les captures".into(), font, Color32::WHITE);
                galley.size().x
            })
        };
        let (r, m, s) = (
            width(regular(40.0)),
            width(medium(40.0)),
            width(semibold(40.0)),
        );
        assert!(r < m && m < s, "{r} {m} {s}");
    }
}
