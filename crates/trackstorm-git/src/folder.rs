//! Le dépôt où se trouve un dossier, lu dans ses fichiers : Git n'a pas besoin d'être installé, et
//! aucun programme du dépôt n'est lancé.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use trackstorm_core::normalize_repository;

/// Une configuration Git tient en quelques lignes.
const MAX_CONFIG: u64 = 1 << 20;

/// L'adresse du dépôt qui contient `folder` ([`normalize_repository`]), ou le nom de son dossier
/// s'il n'est relié à aucun autre. `None` : ce dossier n'est pas dans un dépôt.
pub fn repository_of(folder: &Path) -> Option<String> {
    let folder = std::path::absolute(folder).ok()?;
    let home = std::env::home_dir();
    let (root, git) = folder
        .ancestors()
        // Un dépôt posé sur le dossier personnel garde des réglages, pas un projet.
        .take_while(|f| home.as_deref() != Some(f))
        .find_map(|f| Some((f, git_folder(f)?)))?;
    let known = remote(&read(&git.join("config"))?).and_then(|url| normalize_repository(&url));
    let name = || normalize_repository(&root.file_name()?.to_string_lossy());
    known.or_else(name).filter(|r| !r.is_empty())
}

/// Là où un dépôt range ses réglages. Dans une copie de travail (`git worktree`) ou un sous-module,
/// `.git` est un fichier qui dit où ils sont.
fn git_folder(folder: &Path) -> Option<PathBuf> {
    let git = folder.join(".git");
    if git.is_dir() {
        return Some(git);
    }
    let text = read(&git)?;
    let elsewhere = folder.join(text.strip_prefix("gitdir:")?.trim());
    match read(&elsewhere.join("commondir")) {
        Some(common) => Some(elsewhere.join(common.trim())),
        None => Some(elsewhere),
    }
}

fn read(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    let file = fs::File::open(path).ok()?;
    file.take(MAX_CONFIG).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// L'adresse de `origin`, sinon du premier dépôt distant.
fn remote(config: &str) -> Option<String> {
    let mut section = None;
    let mut first = None;
    for line in config.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            let header = header.split(']').next().unwrap_or_default();
            let named = header.split_once(' ').filter(|(kind, _)| {
                // `[remote "origin"]`
                kind.eq_ignore_ascii_case("remote")
            });
            section = named.map(|(_, name)| name.trim().trim_matches('"').to_owned());
            continue;
        }
        let (Some(name), Some((key, value))) = (&section, line.split_once('=')) else {
            continue;
        };
        if !key.trim().eq_ignore_ascii_case("url") {
            continue;
        }
        let url = value.trim().trim_matches('"').to_owned();
        if name == "origin" {
            return Some(url);
        }
        first.get_or_insert(url);
    }
    first
}
