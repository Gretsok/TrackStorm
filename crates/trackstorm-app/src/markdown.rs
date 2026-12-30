//! Le peu de Markdown qu'un plan emploie : titres, listes, cases, code, tableaux. Lire et dessiner
//! sont séparés, pour que la lecture se teste sans fenêtre. Rien ici ne va chercher une image ni ne
//! suit un lien : une IA a pu écrire ce texte.

use crate::{
    icons::phase_glyph,
    theme::{self, BODY, Palette, SMALL},
    widgets,
};
use egui::{
    FontFamily, FontId, Label, Rect, Role, Sense, Stroke, TextFormat, Ui, UiBuilder, WidgetInfo,
    pos2, text::LayoutJob, vec2,
};
use trackstorm_core::Phase;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub strong: bool,
    pub italic: bool,
    pub code: bool,
}

/// Un morceau de texte d'un seul style.
pub type Span = (String, Style);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    Bullet,
    Number(String),
    Box(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading(u8, Vec<Span>),
    Paragraph(Vec<Span>),
    Item {
        depth: usize,
        mark: Mark,
        text: Vec<Span>,
    },
    Quote(Vec<Span>),
    Code(String),
    Table(Vec<Vec<Vec<Span>>>),
    Rule,
}

/// Au-delà, les listes sortiraient de la page.
const DEEPEST: usize = 5;
const MOST_COLUMNS: usize = 8;

pub fn parse(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    // Les lignes du paragraphe en cours : un retour à la ligne simple n'en commence pas un autre.
    let mut running: Vec<&str> = Vec::new();
    let mut lines = text.lines().peekable();
    // Retraits des listes ouvertes, du plus à gauche au plus à droite.
    let mut indents: Vec<usize> = Vec::new();
    while let Some(line) = lines.next() {
        let bare = line.trim();
        let indent = indent_of(line);
        if let Some(fence) = fence(bare) {
            flush(&mut running, &mut blocks);
            let inside = lines.by_ref().take_while(|l| !l.trim().starts_with(fence));
            let inside: Vec<_> = inside.collect();
            blocks.push(Block::Code(inside.join("\n")));
            continue;
        }
        if bare.is_empty() {
            flush(&mut running, &mut blocks);
            continue;
        }
        if let Some((level, title)) = heading(bare) {
            flush(&mut running, &mut blocks);
            indents.clear();
            blocks.push(Block::Heading(level, spans(title)));
            continue;
        }
        if is_rule(bare) {
            flush(&mut running, &mut blocks);
            blocks.push(Block::Rule);
            continue;
        }
        if bare.starts_with('|') && lines.peek().is_some_and(|l| is_table_line(l)) {
            flush(&mut running, &mut blocks);
            lines.next();
            let mut rows = vec![cells(bare)];
            while let Some(next) = lines.next_if(|l| l.trim().starts_with('|')) {
                rows.push(cells(next.trim()));
            }
            blocks.push(Block::Table(rows));
            continue;
        }
        if let Some((mark, text)) = item(bare) {
            flush(&mut running, &mut blocks);
            while indents.last().is_some_and(|last| indent < *last) {
                indents.pop();
            }
            if indents.last().is_none_or(|last| indent > *last) {
                indents.push(indent);
            }
            blocks.push(Block::Item {
                depth: (indents.len() - 1).min(DEEPEST),
                mark,
                text: spans(text),
            });
            continue;
        }
        if let Some(quoted) = bare.strip_prefix('>') {
            flush(&mut running, &mut blocks);
            let quoted = quoted.trim_start();
            match blocks.last_mut() {
                Some(Block::Quote(text)) if !quoted.is_empty() => {
                    text.push((" ".into(), Style::default()));
                    text.extend(spans(quoted));
                }
                _ => blocks.push(Block::Quote(spans(quoted))),
            }
            continue;
        }
        // La suite d'un point, écrite en retrait dessous.
        if running.is_empty()
            && indent > 0
            && let Some(Block::Item { text, .. }) = blocks.last_mut()
        {
            text.push((" ".into(), Style::default()));
            text.extend(spans(bare));
            continue;
        }
        indents.clear();
        running.push(bare);
    }
    flush(&mut running, &mut blocks);
    blocks
}

fn flush(running: &mut Vec<&str>, blocks: &mut Vec<Block>) {
    if !running.is_empty() {
        blocks.push(Block::Paragraph(spans(&running.join(" "))));
        running.clear();
    }
}

fn indent_of(line: &str) -> usize {
    let blank = line.chars().take_while(|c| c.is_whitespace());
    blank.map(|c| if c == '\t' { 4 } else { 1 }).sum()
}

fn fence(line: &str) -> Option<&'static str> {
    ["```", "~~~"].into_iter().find(|f| line.starts_with(f))
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let level = line.bytes().take_while(|b| *b == b'#').count();
    let title = line[level..].strip_prefix(' ')?;
    let title = title.trim().trim_end_matches('#').trim_end();
    (1..=6).contains(&level).then_some((level as u8, title))
}

fn is_rule(line: &str) -> bool {
    let mut marks = line.chars().filter(|c| !c.is_whitespace());
    let Some(first @ ('-' | '*' | '_')) = marks.next() else {
        return false;
    };
    let mut others = 0;
    marks.all(|c| {
        others += 1;
        c == first
    }) && others >= 2
}

/// `|---|:--:|`, qui sépare les titres d'un tableau de ses lignes.
fn is_table_line(line: &str) -> bool {
    let line = line.trim();
    line.starts_with('|') && line.contains('-') && line.chars().all(|c| "|-: ".contains(c))
}

fn cells(line: &str) -> Vec<Vec<Span>> {
    let line = line.trim_matches('|');
    let cells = line.split('|').take(MOST_COLUMNS);
    cells.map(|cell| spans(cell.trim())).collect()
}

fn item(line: &str) -> Option<(Mark, &str)> {
    for bullet in ["- ", "* ", "+ ", "• "] {
        let Some(rest) = line.strip_prefix(bullet) else {
            continue;
        };
        let rest = rest.trim_start();
        for (tick, on) in [("[ ]", false), ("[x]", true), ("[X]", true)] {
            if let Some(text) = rest.strip_prefix(tick) {
                return Some((Mark::Box(on), text.trim_start()));
            }
        }
        return Some((Mark::Bullet, rest));
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let rest = line[digits..].strip_prefix(['.', ')'])?;
    let text = rest.strip_prefix(' ')?;
    let number = || Mark::Number(format!("{}.", &line[..digits]));
    (1..=4).contains(&digits).then(|| (number(), text.trim()))
}

/// Coupe une ligne là où son style change. Un signe seul reste du texte.
fn spans(text: &str) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let mut style = Style::default();
    let mut rest = text;
    let mut before: Option<char> = None;
    let mut add = |text: &str, style: Style| match spans.last_mut() {
        Some((last, s)) if *s == style => last.push_str(text),
        _ if text.is_empty() => {}
        _ => spans.push((text.to_owned(), style)),
    };
    while let Some(c) = rest.chars().next() {
        let after = |mark: &str| rest[mark.len()..].chars().next();
        // Un signe ouvre contre un mot, et ferme contre un autre : `2 * 3` n'est pas en italique.
        let opens = |mark: &str| {
            after(mark).is_some_and(|c| !c.is_whitespace()) && rest[mark.len()..].contains(mark)
        };
        let closes = || before.is_some_and(|c: char| !c.is_whitespace());
        let in_word = before.is_some_and(char::is_alphanumeric);
        let double = ["**", "__"].into_iter().find(|m| rest.starts_with(m));
        let mut taken = c.len_utf8();
        if let Some(inside) = rest.strip_prefix('`')
            && let Some(end) = inside.find('`')
        {
            add(
                &inside[..end],
                Style {
                    code: true,
                    ..style
                },
            );
            taken = end + 2;
        } else if let Some(mark) = double
            && (if style.strong { closes() } else { opens(mark) })
        {
            style.strong = !style.strong;
            taken = mark.len();
        } else if (c == '*' || c == '_' && (style.italic || !in_word))
            && double.is_none()
            && (if style.italic {
                closes()
            } else {
                opens(&rest[..1])
            })
        {
            style.italic = !style.italic;
        } else if let Some((said, address, length)) = link(rest) {
            // L'adresse se lit : un texte pourrait en cacher une autre.
            add(said, style);
            if said != address {
                add(&format!(" ({address})"), style);
            }
            taken = length;
        } else if let Some(escaped) = rest.strip_prefix('\\')
            && let Some(c) = escaped.chars().next().filter(char::is_ascii_punctuation)
        {
            add(&escaped[..c.len_utf8()], style);
            taken = 1 + c.len_utf8();
        } else {
            add(&rest[..taken], style);
        }
        before = rest[..taken].chars().next_back();
        rest = &rest[taken..];
    }
    spans
}

/// `[texte](adresse)` au début de `text` : le texte, l'adresse, et la longueur du tout.
fn link(text: &str) -> Option<(&str, &str, usize)> {
    let inside = text.strip_prefix('[')?;
    let (said, after) = inside.split_once("](")?;
    let (address, _) = after.split_once(')')?;
    let plain = !said.contains(['[', ']']) && !address.contains(char::is_whitespace);
    let length = 1 + said.len() + 2 + address.len() + 1;
    (plain && !said.is_empty() && !address.is_empty()).then_some((said, address, length))
}

/// Le texte d'une ligne, sans son style.
fn plain(spans: &[Span]) -> String {
    spans.iter().map(|(text, _)| text.as_str()).collect()
}

fn job(p: &Palette, spans: &[Span], size: f32, strong: bool) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (text, style) in spans {
        let font = if style.code {
            FontId::new(size - 1.0, FontFamily::Monospace)
        } else if strong || style.strong {
            theme::semibold(size)
        } else {
            theme::regular(size)
        };
        let mut format = TextFormat::simple(font, p.ink);
        format.italics = style.italic;
        if style.code {
            format.background = p.well;
        }
        format.line_height = Some(size * 1.55);
        job.append(text, 0.0, format);
    }
    job
}

fn text(ui: &mut Ui, spans: &[Span], size: f32, strong: bool) {
    let job = job(Palette::of(ui.ctx()), spans, size, strong);
    ui.add(Label::new(job).wrap().selectable(true));
}

/// Dessine un texte déjà lu, dans la largeur disponible.
pub fn show(ui: &mut Ui, blocks: &[Block]) {
    let p = Palette::of(ui.ctx());
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut before: Option<&Block> = None;
    for (i, block) in blocks.iter().enumerate() {
        let in_a_list = matches!(before, Some(Block::Item { .. }));
        let air = match block {
            _ if before.is_none() => 0.0,
            Block::Heading(1, _) => 24.0,
            Block::Heading(..) => 20.0,
            Block::Item { .. } if in_a_list => 3.0,
            Block::Item { .. } if matches!(before, Some(Block::Heading(..))) => 6.0,
            _ => 10.0,
        };
        ui.add_space(air);
        before = Some(block);
        ui.push_id(i, |ui| one(ui, p, block));
    }
}

fn one(ui: &mut Ui, p: &Palette, block: &Block) {
    match block {
        Block::Heading(level, title) => {
            let size = match level {
                1 => 19.0,
                2 => 16.0,
                _ => BODY,
            };
            text(ui, title, size, true);
        }
        Block::Paragraph(said) => text(ui, said, BODY, false),
        Block::Item {
            depth,
            mark,
            text: said,
        } => point(ui, p, *depth, mark, said),
        Block::Quote(said) => {
            let quoted = shifted(ui, 14.0, |ui| text(ui, said, BODY, false));
            let x = quoted.left() + 1.0;
            let line = Stroke::new(2.0, p.edge);
            ui.painter().vline(x, quoted.y_range(), line);
        }
        Block::Code(code) => {
            let frame = egui::Frame::new()
                .fill(p.well)
                .corner_radius(8)
                .inner_margin(egui::Margin::symmetric(13, 10));
            frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                let font = FontId::new(12.5, FontFamily::Monospace);
                widgets::paragraph(ui, code, font, p.ink);
            });
        }
        Block::Table(rows) => table(ui, p, rows),
        Block::Rule => {
            let size = vec2(ui.available_width(), 9.0);
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let line = Stroke::new(1.0, p.line);
            ui.painter().hline(rect.x_range(), rect.center().y, line);
        }
    }
}

/// Dessine `add` en retrait de `left` points ; rend la place prise, retrait compris.
fn shifted(ui: &mut Ui, left: f32, add: impl FnOnce(&mut Ui)) -> Rect {
    let whole = ui.available_rect_before_wrap();
    let inside = whole.with_min_x(whole.left() + left);
    let builder = UiBuilder::new().max_rect(inside);
    let drawn = ui.scope_builder(builder, add).response.rect;
    drawn.with_min_x(whole.left())
}

fn point(ui: &mut Ui, p: &Palette, depth: usize, mark: &Mark, said: &[Span]) {
    const MARK: f32 = 24.0;
    let left = depth as f32 * 22.0;
    let top = ui.cursor().top();
    let rect = shifted(ui, left + MARK, |ui| text(ui, said, BODY, false));
    let center = pos2(rect.left() + left + 8.0, top + BODY * 1.55 / 2.0);
    match mark {
        Mark::Bullet => {
            ui.painter().circle_filled(center, 2.2, p.soft);
        }
        Mark::Number(number) => {
            let at = pos2(rect.left() + left, center.y);
            let font = theme::regular(BODY);
            widgets::put_text(ui.painter(), at, number, font, p.soft, MARK + 12.0);
        }
        Mark::Box(on) => {
            // Le signe d'une tâche, pas une case : celle-ci ne se coche qu'en réécrivant le plan.
            let phase = if *on { Phase::Done } else { Phase::Todo };
            let painter = ui.painter();
            phase_glyph(painter, center, phase, p.glyph(phase), p.card, 1.0, 1.0);
            let square = Rect::from_center_size(center, vec2(15.0, 15.0));
            let id = ui.scope_id().with("box");
            let response = ui.interact(square, id, Sense::hover());
            response.widget_info(|| WidgetInfo::selected(Role::CheckBox, false, *on, plain(said)));
        }
    }
}

fn table(ui: &mut Ui, p: &Palette, rows: &[Vec<Vec<Span>>]) {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let whole = ui.available_rect_before_wrap();
    let width = whole.width() / columns as f32;
    let line = Stroke::new(1.0, p.line);
    for (i, row) in rows.iter().enumerate() {
        let top = ui.cursor().top();
        let mut bottom = top;
        for (j, cell) in row.iter().enumerate() {
            let left = whole.left() + j as f32 * width;
            let max = pos2(left + width - 14.0, f32::INFINITY);
            let place = Rect::from_min_max(pos2(left, top + 6.0), max);
            let builder = UiBuilder::new().id_salt((i, j)).max_rect(place);
            let mut inside = ui.new_child(builder);
            text(&mut inside, cell, SMALL, i == 0);
            bottom = bottom.max(inside.min_rect().bottom());
        }
        let row = Rect::from_min_max(whole.left_top().max(pos2(whole.left(), top)), {
            pos2(whole.right(), bottom + 6.0)
        });
        ui.allocate_rect(row, Sense::hover());
        ui.painter().hline(row.x_range(), row.bottom() - 0.5, line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(text: &str) -> Span {
        (text.into(), Style::default())
    }
    fn strong(text: &str) -> Span {
        let style = Style {
            strong: true,
            ..Style::default()
        };
        (text.into(), style)
    }

    #[test]
    fn a_plan_is_read_block_by_block() {
        let text = "# Ouverture\n\nOn ouvre\nle 7 janvier.\n\n## Étapes\n- [x] Accueil\n- [ ] \
                    Paiement\n  - par carte\n    suite\n- Livraison\n\n1. d'abord\n2) ensuite\n\n> \
                    Rester\n> simple\n---\n```sh\ncargo run\n\nls\n```\nFin";
        let item = |depth, mark, text| Block::Item {
            depth,
            mark,
            text: vec![say(text)],
        };
        let with_more = Block::Item {
            depth: 1,
            mark: Mark::Bullet,
            text: vec![say("par carte suite")],
        };
        let mut read = parse(text);
        // Une suite s'ajoute en morceaux ; seul le texte compte.
        for block in &mut read {
            if let Block::Item { text, .. } | Block::Quote(text) = block {
                *text = vec![say(&plain(text))];
            }
        }
        assert_eq!(
            read,
            [
                Block::Heading(1, vec![say("Ouverture")]),
                Block::Paragraph(vec![say("On ouvre le 7 janvier.")]),
                Block::Heading(2, vec![say("Étapes")]),
                item(0, Mark::Box(true), "Accueil"),
                item(0, Mark::Box(false), "Paiement"),
                with_more,
                item(0, Mark::Bullet, "Livraison"),
                item(0, Mark::Number("1.".into()), "d'abord"),
                item(0, Mark::Number("2.".into()), "ensuite"),
                Block::Quote(vec![say("Rester simple")]),
                Block::Rule,
                Block::Code("cargo run\n\nls".into()),
                Block::Paragraph(vec![say("Fin")]),
            ]
        );
    }

    #[test]
    fn styles_open_and_close_against_words() {
        assert_eq!(
            spans("Du **pain** chaud"),
            [say("Du "), strong("pain"), say(" chaud")]
        );
        let italic = Style {
            italic: true,
            ..Style::default()
        };
        assert_eq!(spans("*vite*"), [("vite".into(), italic)]);
        let code = Style {
            code: true,
            ..Style::default()
        };
        assert_eq!(
            spans("lance `cargo *run*`"),
            [say("lance "), ("cargo *run*".into(), code)]
        );
        // Ce qui n'est pas du style reste tel quel.
        for text in [
            "2 * 3 * 4",
            "un_nom_long",
            "seul ** ici",
            "`ouvert",
            "[x]",
            "a*",
        ] {
            assert_eq!(spans(text), [say(text)], "{text}");
        }
        assert_eq!(spans(r"\*tel quel\*"), [say("*tel quel*")]);
    }

    #[test]
    fn a_link_shows_where_it_goes() {
        assert_eq!(
            spans("voir [la page](https://exemple.fr/a) ici"),
            [say("voir la page (https://exemple.fr/a) ici")]
        );
        assert_eq!(spans("[a](a)"), [say("a")]);
    }

    #[test]
    fn a_table_has_cells() {
        let read = parse("| Quoi | Quand |\n|---|:--|\n| Pain | **Lundi** |\nFin");
        let row = |a: Span, b: Span| vec![vec![a], vec![b]];
        assert_eq!(
            read,
            [
                Block::Table(vec![
                    row(say("Quoi"), say("Quand")),
                    row(say("Pain"), strong("Lundi"))
                ]),
                Block::Paragraph(vec![say("Fin")]),
            ]
        );
        // Sans ligne de séparation, ce n'est que du texte.
        assert_eq!(parse("| seul |"), [Block::Paragraph(vec![say("| seul |")])]);
    }

    /// Un texte tordu ne fait ni planter ni attendre.
    #[test]
    fn any_text_is_read() {
        let pieces = [
            "**", "*", "_", "`", "[", "](", ")", "é", " ", "\n", "|", "- ", "#", "\\",
        ];
        let mut seed = 7_usize;
        for _ in 0..400 {
            let mut text = String::new();
            for _ in 0..40 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
                text.push_str(pieces[(seed >> 8) % pieces.len()]);
            }
            parse(&text);
        }
        parse("- a\n\t- b\n  c\n \t\n```");
        let start = std::time::Instant::now();
        parse(&"**a [b](".repeat(2_500));
        assert!(start.elapsed().as_secs() < 5);
    }
}
