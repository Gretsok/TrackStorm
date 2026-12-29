//! Au lancement qui suit un plantage : le dire, montrer le journal, proposer de le signaler.

use crate::{
    journal::Crash,
    state::{Action, Cx},
    theme::{self, BODY, SMALL},
    widgets::{self, Button, Look},
};
use egui::{Id, Sense, Ui, vec2};
use std::fmt::Write as _;
use trackstorm_i18n::Lang;

const REPORT_PAGE: &str = "https://github.com/Gretsok/TrackStorm/issues/new";

pub fn show(ui: &mut Ui, cx: &mut Cx<'_>, crash: &Crash, close: &mut bool) {
    let p = cx.p;
    widgets::paragraph(ui, cx.tr("crash.title"), theme::semibold(18.0), p.ink);
    let text = cx.tr_with("crash.text", &[("version", &crash.version)]);
    widgets::paragraph(ui, &text, theme::regular(BODY), p.ink);
    let hint = cx.tr("crash.report_hint");
    widgets::paragraph(ui, hint, theme::regular(SMALL), p.soft);
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        let keep_on = Button::new(cx.tr("crash.continue"), Look::Main).big();
        let size = vec2(keep_on.width(ui), 36.0);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let id = Id::unique("crash-continue");
        *close |= keep_on.show_at(ui, rect, id).clicked();
        // Entrée suffit pour reprendre le travail. La première image ne fait que mesurer la fenêtre,
        // et rien n'y prend le clavier : ce sera à la suivante.
        if ui.is_sizing_pass() {
            cx.screen.focus = Some(id);
        }
        let report = Button::new(cx.tr("crash.report"), Look::Edged).big();
        if report.show(ui).clicked() {
            let page = egui::OpenUrl::new_tab(report_url(cx.lang, crash));
            ui.ctx().open_url(page);
        }
        let journal = Button::new(cx.tr("crash.open_journal"), Look::Edged).big();
        if journal.show(ui).clicked() {
            cx.push(Action::ShowCrashJournal);
        }
    });
}

/// La page GitHub déjà remplie. Rien n'y part de soi-même : la personne relit et envoie. Ni le
/// message du plantage ni le journal, qui pourraient citer le projet.
fn report_url(lang: Lang, crash: &Crash) -> String {
    let args = [
        ("version", crash.version.as_str()),
        ("place", crash.place.as_str()),
        ("system", std::env::consts::OS),
    ];
    let title = lang.tr_with("crash.report_title", &args);
    let body = lang.tr_with("crash.report_body", &args);
    let [title, body] = [title, body].map(|text| percent_encoded(&text));
    format!("{REPORT_PAGE}?title={title}&body={body}")
}

fn percent_encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/:".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_says_where_and_nothing_of_the_project() {
        let crash = Crash {
            journal: "C:/Users/Ana/journaux/trackstorm-1.txt".into(),
            version: "0.5.0".into(),
            place: "crates/trackstorm-app/src/sheet.rs:12:9".into(),
        };
        for lang in Lang::ALL {
            let url = report_url(lang, &crash);
            assert!(url.starts_with("https://github.com/Gretsok/TrackStorm/issues/new?title="));
            assert!(
                url.contains("sheet.rs:12:9") && url.contains("0.5.0"),
                "{url}"
            );
            assert!(
                !url.contains("Ana") && !url.contains([' ', '\n', '#']),
                "{url}"
            );
            assert_eq!(url.matches('&').count(), 1, "{url}");
        }
    }
}
