//! Le dépôt Git d'un projet et la branche d'une tâche : une seule façon de les écrire, et rien qui
//! puisse porter un mot de passe, un chemin de ce poste ou une commande.

use crate::view::fold;

const GITHUB: &str = "https://github.com/";
/// Assez pour reconnaître la tâche, assez court pour se lire dans une colonne.
const SUGGESTED_LENGTH: usize = 48;

/// L'adresse d'un dépôt, sous la forme `https://hôte/chemin` ; ou un simple nom, pour un dépôt qui
/// n'est nulle part ailleurs que sur un poste. Vide : aucun dépôt. `None` : ce n'en est pas un.
pub fn normalize_repository(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return Some(String::new());
    }
    let (address, has_scheme) = match text.split_once("://") {
        Some((scheme, rest)) => {
            let known = ["https", "http", "ssh", "git", "git+ssh", "git+https"];
            if !known.contains(&scheme.to_ascii_lowercase().as_str()) {
                return None;
            }
            (rest.to_owned(), true)
        }
        // `git@hôte:chemin`, la forme courte de SSH. Une lettre seule est un disque de Windows.
        None => match text.split_once(':') {
            Some((host, path)) if host.len() > 1 && !host.contains('/') => {
                (format!("{host}/{path}"), true)
            }
            Some(_) => return None,
            None => (text.to_owned(), false),
        },
    };
    let address = address.trim_end_matches('/');
    let address = address.strip_suffix(".git").unwrap_or(address);
    let mut parts: Vec<_> = address.split('/').collect();
    if !has_scheme {
        match parts[..] {
            [name] => return is_plain_name(name).then(|| name.to_owned()),
            // `exemple/relais`, comme GitHub CLI l'écrit.
            [owner, _] if !owner.contains('.') => parts.insert(0, "github.com"),
            _ => {}
        }
    }
    let (host, path) = parts.split_first()?;
    // Jamais d'identifiant : une adresse copiée en contient parfois un, avec son token.
    let host = host.rsplit('@').next()?;
    let host = host.split(':').next()?.to_ascii_lowercase();
    let valid_host = host.contains('.')
        && !host.starts_with('.')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    let valid_path = !path.is_empty() && path.iter().all(|part| is_path_part(part));
    (valid_host && valid_path).then(|| format!("https://{host}/{}", path.join("/")))
}

fn is_path_part(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with('.')
        && part
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn is_plain_name(name: &str) -> bool {
    name.starts_with(char::is_alphanumeric)
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
}

/// `exemple/relais`, si ce dépôt est sur GitHub.
pub fn github_repository(repository: &str) -> Option<&str> {
    let path = repository.strip_prefix(GITHUB)?;
    (path.split('/').count() == 2).then_some(path)
}

/// Le nom d'un dépôt pour une personne : sans son hôte.
pub fn repository_label(repository: &str) -> &str {
    let address = repository.strip_prefix("https://");
    let path = address.and_then(|a| Some(a.split_once('/')?.1));
    path.unwrap_or(repository)
}

/// La page d'une branche sur GitHub.
pub fn github_branch_page(repository: &str, branch: &str) -> Option<String> {
    let repository = github_repository(repository)?;
    let mut page = format!("{GITHUB}{repository}/tree/");
    for byte in branch.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_./".contains(&byte) {
            page.push(char::from(byte));
        } else {
            page.push_str(&format!("%{byte:02X}"));
        }
    }
    Some(page)
}

/// Un nom de branche que Git accepte. Moins de signes que Git n'en permet : ce nom, écrit par
/// d'autres, finit souvent dans une ligne de commande.
pub(crate) fn valid_branch(name: &str) -> bool {
    let allowed = |c: char| c.is_alphanumeric() || "-_./+#@=".contains(c);
    let valid_part = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && !part.ends_with('.')
            && !part.ends_with(".lock")
            && !part.contains("..")
    };
    name != "@"
        && !name.starts_with(['-', '#', '='])
        && name.chars().all(allowed)
        && name.split('/').all(valid_part)
}

/// Le nom donné à la branche d'une tâche : sa référence, puis le début de son titre.
pub fn suggested_branch(prefix: &str, number: i64, title: &str) -> String {
    let mut name = format!("{}-{number}", prefix.to_ascii_lowercase());
    for word in words(title) {
        if name.len() + 1 + word.len() > SUGGESTED_LENGTH {
            break;
        }
        name.push('-');
        name.push_str(&word);
    }
    name
}

/// Les mots d'un texte tels qu'un nom de branche les écrit.
fn words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Ce nom de branche ou de dépôt dit-il `text`, écrit tel quel ou à la façon d'une branche ? Un
/// secret mis par erreur dans un titre se retrouve ainsi dans la branche.
pub fn name_tells(name: &str, text: &str) -> bool {
    let written = words(text).join("-");
    // Trop court, il serait partout.
    name.contains(text) || written.len() > 2 && words(name).join("-").contains(&written)
}
