//! `cargo xtask` : les outils du dépôt pour publier une version.
//!
//! Le numéro est dans `[workspace.package]` du `Cargo.toml` racine. Les changements s'écrivent au
//! fil de l'eau sous « Unreleased » / « Non publié » des deux journaux. Voir CONTRIBUTING.md.

mod calendar;
mod changelog;
mod manifest;
mod release;
mod semver;

use changelog::{Changelog, ENGLISH, FRENCH, Language};
use semver::{Version, VersionPart};
use std::{
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};
use trackstorm_store::FORMAT;

/// Un journal par langue.
const CHANGELOGS: [(&str, Language); 2] = [("CHANGELOG.md", ENGLISH), ("CHANGELOG.fr.md", FRENCH)];

const USAGE: &str = "\
cargo xtask <commande>

  version                       Affiche la version.
  check [--release] [--after <tag>]
                                Contrôle les journaux et leur accord avec la version.
                                --release : la version a ses notes dans les deux langues, et le
                                format des données publié est à jour.
                                --after <tag> : la version suit ce tag (« none » : aucun tag).
  notes [<version>]             Écrit les notes de la version (par défaut : la version courante).
  bump <patch|minor|major|X.Y.Z>
                                Fait des changements en attente une nouvelle version : numéro,
                                journaux datés du jour, Cargo.lock. Refuse un correctif qui
                                changerait le format des données.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["version"] => Repository::load()
            .and_then(|r| r.version())
            .map(|v| println!("{v}")),
        ["check", options @ ..] => check(options),
        ["notes"] => print_notes(None),
        ["notes", version] => print_notes(Some(version)),
        ["bump", target] => bump(target),
        ["help" | "--help" | "-h"] => {
            print!("{USAGE}");
            Ok(())
        }
        _ => Err(format!("commande inconnue\n\n{USAGE}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("erreur : {error}");
            ExitCode::FAILURE
        }
    }
}

/// Le dépôt tel qu'il est sur le disque.
struct Repository {
    root: PathBuf,
    /// Le `Cargo.toml` racine.
    manifest: String,
    /// Un par langue, dans l'ordre de [`CHANGELOGS`].
    changelogs: [Changelog; 2],
}

impl Repository {
    fn load() -> Result<Self, String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .ok_or("dossier du dépôt introuvable")?
            .to_path_buf();
        let manifest = read_file(&root.join("Cargo.toml"))?;
        let read = |(file, language): (&str, Language)| {
            Changelog::parse(&read_file(&root.join(file))?, language).map_err(in_file(file))
        };
        let changelogs = [read(CHANGELOGS[0])?, read(CHANGELOGS[1])?];
        Ok(Self {
            root,
            manifest,
            changelogs,
        })
    }

    fn version(&self) -> Result<Version, String> {
        manifest::version(&self.manifest)
    }

    /// La dernière version publiée ; la même dans les deux journaux ([`Self::check`]).
    fn latest(&self) -> Option<&Version> {
        self.changelogs[0].latest()
    }

    /// Les notes d'une version, en anglais puis en français.
    fn notes(&self, version: &Version) -> Result<[&str; 2], String> {
        let notes = |i: usize| {
            let notes = self.changelogs[i].notes(version);
            notes.map_err(in_file(CHANGELOGS[i].0))
        };
        Ok([notes(0)?, notes(1)?])
    }

    /// Ce que le dépôt doit respecter, à tout moment.
    fn check(&self) -> Result<Version, String> {
        let version = self.version()?;
        let [english, french] = &self.changelogs;
        if english.versions() != french.versions() {
            return Err("les deux journaux ne listent pas les mêmes versions".to_owned());
        }
        for published in english.versions() {
            self.notes(published)?;
        }
        if let Some(latest) = self.latest()
            && *latest != version
        {
            return Err(format!(
                "Cargo.toml annonce {version}, les journaux s'arrêtent à {latest} : \
                 passer par `cargo xtask bump`"
            ));
        }
        Ok(version)
    }
}

/// Situe une erreur dans le journal qui la cause.
fn in_file(file: &str) -> impl Fn(String) -> String {
    move |error| format!("{file} : {error}")
}

fn read_file(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{} : {e}", path.display()))
}

fn write_file(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("{} : {e}", path.display()))
}

/// Un numéro, avec ou sans le « v » des tags.
fn parse_version(text: &str) -> Result<Version, String> {
    text.strip_prefix('v').unwrap_or(text).parse()
}

/// Un correctif ne change jamais le format des données : on peut toujours revenir en arrière.
/// `published` est le format de la dernière version publiée.
fn ensure_patch_keeps_format(
    current: &Version,
    next: &Version,
    published: i64,
    format: i64,
) -> Result<(), String> {
    let patch = next.major == current.major && next.minor == current.minor;
    if patch && format != published {
        return Err(format!(
            "{next} serait un correctif, mais le format des données est passé de {published} à \
             {format} depuis {current} : un correctif ne change jamais le format, monter la \
             mineure (`cargo xtask bump minor`)"
        ));
    }
    Ok(())
}

fn check(options: &[&str]) -> Result<(), String> {
    let files = Repository::load()?;
    let version = files.check()?;
    let mut release = false;
    let mut options = options.iter();
    while let Some(option) = options.next() {
        match *option {
            "--release" => release = true,
            "--after" => {
                let tag = options.next().ok_or("--after attend un tag")?;
                if *tag == "none" {
                    continue;
                }
                let previous = parse_version(tag)?;
                if version <= previous {
                    return Err(format!(
                        "la version {version} doit suivre la dernière publiée, {previous} : \
                         passer par `cargo xtask bump`"
                    ));
                }
            }
            other => return Err(format!("option inconnue : {other}")),
        }
    }
    if release {
        if files.latest() != Some(&version) {
            return Err(format!(
                "la version {version} n'a pas de notes : passer par `cargo xtask bump`"
            ));
        }
        let published = manifest::published_format(&files.manifest)?;
        if published != FORMAT {
            return Err(format!(
                "le format des données est {FORMAT}, mais {} annonce {published} : il a changé \
                 après `cargo xtask bump`, le refaire",
                manifest::METADATA
            ));
        }
    }
    println!("journaux en ordre, version {version}");
    Ok(())
}

fn print_notes(version: Option<&str>) -> Result<(), String> {
    let files = Repository::load()?;
    let version = match version {
        Some(text) => parse_version(text)?,
        None => files.version()?,
    };
    let [english, french] = files.notes(&version)?;
    let repository = manifest::repository(&files.manifest)?;
    let page = release::format_release_page(&format!("v{version}"), english, french, &repository);
    print!("{page}");
    Ok(())
}

fn bump(target: &str) -> Result<(), String> {
    let mut files = Repository::load()?;
    let current = files.check()?;
    let next = match target {
        "patch" => current.next(VersionPart::Patch),
        "minor" => current.next(VersionPart::Minor),
        "major" => current.next(VersionPart::Major),
        text => parse_version(text)?,
    };
    // La toute première version garde le numéro déjà écrit.
    if next <= current && files.latest().is_some() {
        return Err(format!("{next} ne suit pas la version actuelle, {current}"));
    }
    if files.latest().is_some() {
        let published = manifest::published_format(&files.manifest)?;
        ensure_patch_keeps_format(&current, &next, published, FORMAT)?;
    }
    let date = calendar::today();
    let repository = manifest::repository(&files.manifest)?;
    let mut changelogs = Vec::new();
    for (changelog, (file, language)) in files.changelogs.iter_mut().zip(CHANGELOGS) {
        changelog.release(&next, &date).map_err(in_file(file))?;
        changelogs.push((file, changelog.render(language, &repository)));
    }
    let manifest = manifest::set_published_format(&files.manifest, FORMAT)?;
    let manifest = manifest::set_version(&manifest, &next)?;
    write_file(&files.root.join("Cargo.toml"), &manifest)?;
    // Écrits seulement maintenant : un refus dans un journal n'en laisse aucun à moitié changé.
    for (file, text) in &changelogs {
        write_file(&files.root.join(file), text)?;
    }
    // Le Cargo.lock suit, sans réseau : seules les versions des crates du workspace changent.
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let status = Command::new(cargo)
        .args(["update", "--workspace", "--offline", "--quiet"])
        .current_dir(&files.root)
        .status()
        .map_err(|e| format!("cargo update : {e}"))?;
    if !status.success() {
        return Err("cargo update --workspace a échoué".to_owned());
    }
    println!("{current} → {next} ({date}) : Cargo.toml, Cargo.lock, journaux");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        s.parse().unwrap()
    }

    #[test]
    fn a_patch_never_changes_the_data_format() {
        assert!(ensure_patch_keeps_format(&v("0.1.0"), &v("0.1.1"), 3, 3).is_ok());
        let refused = ensure_patch_keeps_format(&v("0.1.0"), &v("0.1.1"), 3, 4).unwrap_err();
        assert!(refused.contains("bump minor"), "{refused}");
        assert!(ensure_patch_keeps_format(&v("0.1.0"), &v("0.2.0"), 3, 4).is_ok());
        assert!(ensure_patch_keeps_format(&v("0.1.3"), &v("1.0.0"), 3, 4).is_ok());
    }

    /// Le dépôt lui-même : journaux et métadonnées se lisent.
    #[test]
    fn the_repository_is_in_order() {
        let files = Repository::load().unwrap();
        files.check().unwrap();
        assert!(manifest::published_format(&files.manifest).unwrap() <= FORMAT);
    }
}
