//! Icônes dessinées au trait, sur une grille de 14 points. Aucune police d'icônes : elles suivent
//! la couleur et la finesse de l'écran.

use egui::{Color32, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, epaint::PathStroke, pos2, vec2};
use trackstorm_core::Phase;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Plus,
    Close,
    ChevronRight,
    ChevronDown,
    ChevronLeft,
    Check,
    Send,
    Search,
    Filter,
    Group,
    Columns,
    Sliders,
    Sound,
    Muted,
    Pencil,
    More,
    Folder,
    Database,
    Play,
    Copy,
    Image,
    Trash,
    Link,
    Branch,
    Download,
}

enum Part {
    Line(&'static [(f32, f32)]),
    Closed(&'static [(f32, f32)]),
    Circle(f32, f32, f32),
    Dot(f32, f32, f32),
    Box(f32, f32, f32, f32, f32),
}
use Part::{Box as Frame, Circle, Closed, Dot, Line};

impl Icon {
    fn parts(self) -> &'static [Part] {
        match self {
            Self::Plus => &[
                Line(&[(7.0, 2.5), (7.0, 11.5)]),
                Line(&[(2.5, 7.0), (11.5, 7.0)]),
            ],
            Self::Close => &[
                Line(&[(3.2, 3.2), (10.8, 10.8)]),
                Line(&[(10.8, 3.2), (3.2, 10.8)]),
            ],
            Self::ChevronRight => &[Line(&[(5.3, 3.4), (9.0, 7.0), (5.3, 10.6)])],
            Self::ChevronLeft => &[Line(&[(8.7, 3.4), (5.0, 7.0), (8.7, 10.6)])],
            Self::ChevronDown => &[Line(&[(3.4, 5.3), (7.0, 9.0), (10.6, 5.3)])],
            Self::Check => &[Line(&[(3.0, 7.4), (5.7, 10.1), (11.0, 4.2)])],
            Self::Send => &[
                Line(&[(7.0, 11.6), (7.0, 2.6)]),
                Line(&[(3.2, 6.3), (7.0, 2.6), (10.8, 6.3)]),
            ],
            Self::Search => &[Circle(6.0, 6.0, 4.0), Line(&[(9.1, 9.1), (12.0, 12.0)])],
            Self::Filter => &[Closed(&[
                (1.6, 2.8),
                (12.4, 2.8),
                (8.5, 7.4),
                (8.5, 11.2),
                (5.5, 9.7),
                (5.5, 7.4),
            ])],
            Self::Group => &[
                Line(&[(1.5, 3.2), (12.5, 3.2)]),
                Line(&[(4.5, 7.0), (12.5, 7.0)]),
                Line(&[(4.5, 10.8), (12.5, 10.8)]),
            ],
            Self::Columns => &[
                Frame(1.5, 2.0, 11.0, 10.0, 2.0),
                Line(&[(5.2, 2.0), (5.2, 12.0)]),
                Line(&[(8.8, 2.0), (8.8, 12.0)]),
            ],
            Self::Sliders => &[
                Line(&[(1.5, 4.4), (6.6, 4.4)]),
                Line(&[(10.4, 4.4), (12.5, 4.4)]),
                Circle(8.5, 4.4, 1.9),
                Line(&[(1.5, 9.6), (3.6, 9.6)]),
                Line(&[(7.4, 9.6), (12.5, 9.6)]),
                Circle(5.5, 9.6, 1.9),
            ],
            Self::Sound => &[
                Closed(&[
                    (1.8, 5.4),
                    (3.9, 5.4),
                    (6.8, 3.0),
                    (6.8, 11.0),
                    (3.9, 8.6),
                    (1.8, 8.6),
                ]),
                Line(&[(9.0, 5.2), (9.7, 7.0), (9.0, 8.8)]),
                Line(&[(10.9, 3.7), (12.2, 7.0), (10.9, 10.3)]),
            ],
            Self::Muted => &[
                Closed(&[
                    (1.8, 5.4),
                    (3.9, 5.4),
                    (6.8, 3.0),
                    (6.8, 11.0),
                    (3.9, 8.6),
                    (1.8, 8.6),
                ]),
                Line(&[(9.2, 5.5), (12.2, 8.5)]),
                Line(&[(12.2, 5.5), (9.2, 8.5)]),
            ],
            Self::Pencil => &[
                Closed(&[
                    (2.4, 11.6),
                    (3.0, 8.9),
                    (9.2, 2.7),
                    (11.3, 4.8),
                    (5.1, 11.0),
                ]),
                Line(&[(7.8, 4.1), (9.9, 6.2)]),
            ],
            Self::More => &[Dot(2.8, 7.0, 1.2), Dot(7.0, 7.0, 1.2), Dot(11.2, 7.0, 1.2)],
            Self::Folder => &[Closed(&[
                (1.6, 3.2),
                (5.2, 3.2),
                (6.6, 4.8),
                (12.4, 4.8),
                (12.4, 11.2),
                (1.6, 11.2),
            ])],
            Self::Database => &[
                Frame(2.2, 2.0, 9.6, 10.0, 3.0),
                Line(&[(2.2, 5.4), (11.8, 5.4)]),
                Line(&[(2.2, 8.8), (11.8, 8.8)]),
            ],
            Self::Play => &[Closed(&[(4.4, 2.9), (10.9, 7.0), (4.4, 11.1)])],
            Self::Copy => &[
                Frame(4.6, 4.6, 7.4, 7.4, 1.6),
                Line(&[(9.2, 2.2), (2.2, 2.2), (2.2, 9.2)]),
            ],
            Self::Image => &[
                Frame(1.6, 2.4, 10.8, 9.2, 1.8),
                Dot(4.8, 5.4, 1.0),
                Line(&[(2.2, 10.4), (5.6, 7.6), (7.2, 9.0), (9.4, 6.6), (12.0, 9.2)]),
            ],
            Self::Trash => &[
                Line(&[(2.4, 3.8), (11.6, 3.8)]),
                Line(&[(5.2, 3.8), (5.6, 2.2), (8.4, 2.2), (8.8, 3.8)]),
                Line(&[(3.5, 3.8), (4.1, 11.8), (9.9, 11.8), (10.5, 3.8)]),
            ],
            Self::Branch => &[
                Circle(3.6, 2.7, 1.5),
                Circle(3.6, 11.3, 1.5),
                Circle(10.6, 2.7, 1.5),
                Line(&[(3.6, 4.2), (3.6, 9.8)]),
                Line(&[(10.6, 4.2), (10.5, 5.6), (9.8, 6.7), (8.6, 7.2), (3.6, 7.2)]),
            ],
            Self::Download => &[
                Line(&[(7.0, 2.0), (7.0, 8.8)]),
                Line(&[(3.8, 5.8), (7.0, 9.0), (10.2, 5.8)]),
                Line(&[(2.4, 11.8), (11.6, 11.8)]),
            ],
            Self::Link => &[
                Line(&[(5.2, 8.8), (8.8, 5.2)]),
                Line(&[
                    (6.4, 3.8),
                    (8.0, 2.4),
                    (10.4, 2.6),
                    (11.6, 4.0),
                    (11.4, 6.0),
                    (10.2, 7.4),
                ]),
                Line(&[
                    (7.6, 10.2),
                    (6.0, 11.6),
                    (3.6, 11.4),
                    (2.4, 10.0),
                    (2.6, 8.0),
                    (3.8, 6.6),
                ]),
            ],
        }
    }

    /// Dessinée dans un carré de `size` points autour de `center`, tournée de `turn` radians.
    pub fn paint(
        self,
        painter: &egui::Painter,
        center: Pos2,
        size: f32,
        color: Color32,
        turn: f32,
    ) {
        let k = size / 14.0;
        let (sin, cos) = turn.sin_cos();
        let at = |x: f32, y: f32| {
            let v = vec2(x - 7.0, y - 7.0) * k;
            center + vec2(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
        };
        let width = 1.4 * k.max(0.85);
        let stroke = Stroke::new(width, color);
        for part in self.parts() {
            match *part {
                Line(points) => {
                    let points: Vec<_> = points.iter().map(|p| at(p.0, p.1)).collect();
                    // Bouts arrondis : epaint coupe net.
                    for end in [points[0], points[points.len() - 1]] {
                        painter.circle_filled(end, width / 2.0, color);
                    }
                    painter.add(Shape::line(points, stroke));
                }
                Closed(points) => {
                    let points = points.iter().map(|p| at(p.0, p.1)).collect();
                    painter.add(Shape::closed_line(points, stroke));
                }
                Circle(x, y, r) => {
                    painter.circle_stroke(at(x, y), r * k, stroke);
                }
                Dot(x, y, r) => {
                    painter.circle_filled(at(x, y), r * k, color);
                }
                Frame(x, y, w, h, r) => {
                    let rect = Rect::from_min_size(at(x, y), Vec2::new(w, h) * k);
                    painter.rect_stroke(rect, r * k, stroke, StrokeKind::Middle);
                }
            }
        }
    }
}

/// Le signe d'un état. `drawn` : part de la coche déjà tracée, de 0 à 1.
pub fn phase_glyph(
    painter: &egui::Painter,
    center: Pos2,
    phase: Phase,
    ink: Color32,
    cutout: Color32,
    scale: f32,
    drawn: f32,
) {
    let stroke = Stroke::new(1.5 * scale, ink);
    let at = |x: f32, y: f32| center + vec2(x - 7.0, y - 7.0) * scale;
    let ring = |r: f32| {
        painter.circle_stroke(center, r * scale, stroke);
    };
    match phase {
        Phase::Todo => {
            // Un cercle en pointillé : rien n'a commencé.
            let steps = 8;
            for i in 0..steps {
                let angle = |t: f32| std::f32::consts::TAU * (i as f32 + t) / steps as f32;
                let arc = (0..=3).map(|j| {
                    let a = angle(j as f32 / 6.0);
                    center + vec2(a.cos(), a.sin()) * 5.4 * scale
                });
                painter.add(Shape::line(arc.collect(), stroke));
            }
        }
        Phase::InProgress => {
            ring(5.4);
            let half = (0..=16).map(|i| {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 16.0;
                center + vec2(a.cos(), a.sin()) * 3.4 * scale
            });
            painter.add(Shape::convex_polygon(half.collect(), ink, PathStroke::NONE));
        }
        Phase::Review => {
            ring(5.4);
            painter.circle_filled(center, 2.3 * scale, ink);
        }
        Phase::Question => {
            ring(5.4);
            let hook = [
                (5.6, 5.7),
                (5.9, 4.8),
                (7.0, 4.4),
                (8.1, 4.8),
                (8.35, 5.8),
                (7.8, 6.6),
                (7.0, 7.2),
                (7.0, 7.9),
            ];
            let hook = hook.map(|(x, y)| at(x, y)).to_vec();
            painter.add(Shape::line(hook, Stroke::new(1.3 * scale, ink)));
            painter.circle_filled(at(7.0, 9.7), 0.8 * scale, ink);
        }
        Phase::Stopped => {
            ring(5.4);
            for x in [5.7, 8.3] {
                painter.line_segment([at(x, 5.2), at(x, 8.8)], stroke);
            }
        }
        Phase::Done => {
            painter.circle_filled(center, 6.1 * scale, ink);
            let check = [at(4.4, 7.2), at(6.2, 9.0), at(9.6, 5.2)];
            let stroke = Stroke::new(1.7 * scale, cutout);
            let first = (check[1] - check[0]).length();
            let whole = first + (check[2] - check[1]).length();
            let mut left = whole * drawn.clamp(0.0, 1.0);
            let mut line = vec![check[0]];
            for pair in check.windows(2) {
                let step = pair[1] - pair[0];
                let share = (left / step.length()).min(1.0);
                line.push(pair[0] + step * share);
                left -= step.length();
                if left <= 0.0 {
                    break;
                }
            }
            if drawn > 0.0 {
                painter.add(Shape::line(line, stroke));
            }
        }
        Phase::Cancelled => {
            ring(5.4);
            painter.line_segment([at(4.6, 7.0), at(9.4, 7.0)], stroke);
        }
    }
}

/// Quatre barres, de la moins à la plus pressée.
pub fn priority_bars(
    painter: &egui::Painter,
    center: Pos2,
    filled: usize,
    ink: Color32,
    empty: Color32,
) {
    for (i, height) in [3.5, 5.7, 7.9, 10.0].into_iter().enumerate() {
        let x = center.x - 6.6 + i as f32 * 3.5;
        let rect = Rect::from_min_max(
            pos2(x, center.y + 5.0 - height),
            pos2(x + 2.5, center.y + 5.0),
        );
        painter.rect_filled(rect, 1.0, if i < filled { ink } else { empty });
    }
}

/// L'icône de la fenêtre et de la barre des tâches : trois barres décalées, comme le logo.
pub fn window_icon() -> egui::IconData {
    app_icon(64)
}

/// La même, à la taille voulue. Celles du dossier `assets` en sont tirées (`tests/icons.rs`).
#[doc(hidden)]
pub fn app_icon(side: usize) -> egui::IconData {
    // Dessinée sur 64 points ; le bord adouci reste d'un pixel à toute taille.
    let scale = side as f32 / 64.0;
    let mut rgba = vec![0u8; side * side * 4];
    let inside = |x: f32, y: f32, rect: [f32; 4], r: f32| {
        let dx = (rect[0] + r - x).max(x - (rect[2] - r)).max(0.0);
        let dy = (rect[1] + r - y).max(y - (rect[3] - r)).max(0.0);
        ((r - dx.hypot(dy)) * scale + 0.5).clamp(0.0, 1.0)
    };
    for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let at = |pixel: usize| (pixel as f32 + 0.5) / scale;
        let (x, y) = (at(i % side), at(i / side));
        let mut color = [22.0, 23.0, 27.0];
        let ground = inside(x, y, [1.0, 1.0, 63.0, 63.0], 15.0);
        for (bar, ink) in [
            ([13.0, 15.0, 40.0, 24.0], [255.0, 255.0, 255.0]),
            ([24.0, 28.0, 51.0, 37.0], [255.0, 106.0, 51.0]),
            ([13.0, 41.0, 34.0, 50.0], [255.0, 255.0, 255.0]),
        ] {
            let part = inside(x, y, bar, 4.5);
            for (c, k) in color.iter_mut().zip(ink) {
                *c += (k - *c) * part;
            }
        }
        for (byte, c) in pixel.iter_mut().zip(color) {
            *byte = c as u8;
        }
        pixel[3] = (ground * 255.0) as u8;
    }
    egui::IconData {
        rgba,
        width: side as u32,
        height: side as u32,
    }
}

/// Le logo, à côté du nom.
pub fn logo(painter: &egui::Painter, left: Pos2, ink: Color32, accent: Color32) {
    for (x, y, w, color) in [
        (0.0, -7.0, 12.0, ink),
        (5.0, -1.8, 13.0, accent),
        (0.0, 3.4, 9.0, ink),
    ] {
        let rect = Rect::from_min_size(left + vec2(x, y), vec2(w, 3.8));
        painter.rect_filled(rect, 1.9, color);
    }
}
