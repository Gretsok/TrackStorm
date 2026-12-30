//! Des dossiers comme Git les laisse, écrits à la main : les tests n'ont pas besoin de Git.

use std::{fs, path::Path};
use trackstorm_git::repository_of;

const GITHUB: &str = "https://github.com/exemple/relais";

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn config(remotes: &[(&str, &str)]) -> String {
    let mut text = "[core]\n\tbare = false\n\turl = piege\n".to_owned();
    for (name, url) in remotes {
        text += &format!("[remote \"{name}\"]\n\tfetch = +refs/heads/*\n\turl = {url}\n");
    }
    text + "[branch \"main\"]\n\tremote = origin\n"
}

#[test]
fn a_folder_is_in_the_repository_above_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("relais");
    let inside = root.join("src/outils");
    fs::create_dir_all(&inside).unwrap();
    assert_eq!(repository_of(&inside), None);

    write(&root.join(".git/config"), &config(&[]));
    assert_eq!(repository_of(&inside).as_deref(), Some("relais"));
    let mirror = ("miroir", "https://gitlab.com/exemple/relais.git");
    write(&root.join(".git/config"), &config(&[mirror]));
    assert_eq!(
        repository_of(&root).as_deref(),
        Some("https://gitlab.com/exemple/relais")
    );
    let secret = "https://lea:ghp_secret@github.com/exemple/relais.git";
    write(
        &root.join(".git/config"),
        &config(&[mirror, ("origin", secret)]),
    );
    assert_eq!(repository_of(&inside).as_deref(), Some(GITHUB));
    // Relié à un dossier de ce poste : son chemin ne sort pas d'ici.
    let local = ("origin", "C:/travail/relais.git");
    write(&root.join(".git/config"), &config(&[local]));
    assert_eq!(repository_of(&inside).as_deref(), Some("relais"));
}

#[test]
fn a_worktree_and_a_submodule_know_their_repository() {
    let dir = tempfile::tempdir().unwrap();
    let git = dir.path().join("relais/.git");
    let origin = ("origin", "git@github.com:exemple/relais.git");
    write(&git.join("config"), &config(&[origin]));
    let worktree = git.join("worktrees/file");
    write(&worktree.join("commondir"), "../..\n");
    let copy = dir.path().join("ailleurs/file");
    write(
        &copy.join(".git"),
        &format!("gitdir: {}\n", worktree.display()),
    );
    assert_eq!(repository_of(&copy).as_deref(), Some(GITHUB));

    let other = ("origin", "https://github.com/exemple/outil");
    write(&git.join("modules/outil/config"), &config(&[other]));
    let module = dir.path().join("relais/outil");
    write(&module.join(".git"), "gitdir: ../.git/modules/outil\n");
    let found = repository_of(&module);
    assert_eq!(found.as_deref(), Some("https://github.com/exemple/outil"));
}

#[test]
fn a_broken_repository_is_none() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join(".git"), "n'importe quoi");
    assert_eq!(repository_of(dir.path()), None);
}
