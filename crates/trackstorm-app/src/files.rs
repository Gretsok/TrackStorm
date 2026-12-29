//! Dialogues de fichiers et programmes du système, derrière un trait pour que les tests n'en ouvrent
//! aucun.

use std::{
    io,
    path::{Path, PathBuf},
};

pub const EXTENSION: &str = "trackstorm";

pub trait Files {
    fn pick(&mut self, title: &str, frame: &eframe::Frame) -> Option<PathBuf>;
    fn save(&mut self, title: &str, name: &str, frame: &eframe::Frame) -> Option<PathBuf>;
    /// Un fichier ou un dossier, dans le programme prévu par le système.
    fn open(&mut self, path: &Path) -> io::Result<()>;
}

pub struct NativeFiles;

impl NativeFiles {
    fn dialog(title: &str, frame: &eframe::Frame) -> rfd::FileDialog {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter("TrackStorm", &[EXTENSION])
            .set_directory(projects_dir())
            .set_parent(frame)
    }
}

impl Files for NativeFiles {
    fn pick(&mut self, title: &str, frame: &eframe::Frame) -> Option<PathBuf> {
        Self::dialog(title, frame).pick_file()
    }

    fn save(&mut self, title: &str, name: &str, frame: &eframe::Frame) -> Option<PathBuf> {
        let name = format!("{}.{EXTENSION}", file_name(name));
        Self::dialog(title, frame)
            .set_file_name(name)
            .save_file()
            .map(with_extension)
    }

    fn open(&mut self, path: &Path) -> io::Result<()> {
        open::that_detached(path)
    }
}

/// Dossier proposé pour les nouveaux projets.
fn projects_dir() -> PathBuf {
    let dirs = directories::UserDirs::new();
    dirs.map(|d| d.document_dir().unwrap_or(d.home_dir()).to_owned())
        .unwrap_or_default()
}

/// Un nom de projet peut contenir ce qu'un nom de fichier refuse.
fn file_name(name: &str) -> String {
    let safe = |c: char| {
        if r#"<>:"/\|?*"#.contains(c) || c.is_control() {
            '-'
        } else {
            c
        }
    };
    let name: String = name.chars().map(safe).collect();
    name.trim().trim_matches('.').to_owned()
}

/// L'extension des projets, si elle manque. « Boutique 1.2 » garde son point.
pub fn with_extension(path: PathBuf) -> PathBuf {
    let already = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
    if already || path.as_os_str().is_empty() {
        return path;
    }
    let mut name = path.into_os_string();
    name.push(".");
    name.push(EXTENSION);
    name.into()
}

/// Le préfixe des numéros : les initiales des mots, ou le début d'un seul mot. « Site vitrine »
/// donne SV, « Boutique » donne BOU.
pub fn prefix_of(name: &str) -> String {
    let plain = trackstorm_core::fold(name);
    let words = plain.split(|c: char| !c.is_ascii_alphanumeric());
    let words: Vec<_> = words
        .filter(|w| w.starts_with(|c: char| c.is_ascii_alphabetic()))
        .collect();
    let prefix: String = match &words[..] {
        [] => "T".into(),
        [one] => one.chars().take(3).collect(),
        many => many
            .iter()
            .filter_map(|w| w.chars().next())
            .take(4)
            .collect(),
    };
    prefix.to_uppercase()
}

/// Nom d'un projet qu'on n'a pas encore ouvert.
pub fn stem(path: &Path) -> String {
    path.file_stem()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Copie gardée à côté d'un projet avant de changer son format.
pub fn upgrade_copy(path: &Path, suffix: &str) -> Option<PathBuf> {
    let name = stem(path);
    (1..100)
        .map(|n| {
            let number = if n == 1 {
                String::new()
            } else {
                format!(" {n}")
            };
            path.with_file_name(format!("{name} ({suffix}{number}).{EXTENSION}"))
        })
        .find(|p| !p.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extension_is_added_once() {
        let check = |before: &str, after: &str| {
            assert_eq!(with_extension(before.into()), PathBuf::from(after));
        };
        check("a/Boutique 1.2", "a/Boutique 1.2.trackstorm");
        check("b.TrackStorm", "b.TrackStorm");
    }

    #[test]
    fn a_prefix_comes_from_the_name() {
        for (name, prefix) in [
            ("Site vitrine", "SV"),
            ("Boutique", "BOU"),
            ("Été à la mer", "EALM"),
            ("2027", "T"),
            ("日本", "T"),
            ("ab", "AB"),
        ] {
            assert_eq!(prefix_of(name), prefix, "{name}");
        }
    }

    #[test]
    fn a_project_name_makes_a_safe_file_name() {
        assert_eq!(file_name("Site : v1/v2 ?"), "Site - v1-v2 -");
    }
}
