//! Réglages conservés entre deux lancements. Un fichier absent ou illisible donne les valeurs par
//! défaut : jamais d'erreur au démarrage pour un réglage.

use crate::rows::View;
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    io::Write as _,
    path::{Path, PathBuf},
};
use trackstorm_i18n::Lang;
use trackstorm_store::{Location, PostgresConfig};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn preference(self) -> egui::ThemePreference {
        match self {
            Self::System => egui::ThemePreference::System,
            Self::Light => egui::ThemePreference::Light,
            Self::Dark => egui::ThemePreference::Dark,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::System => "app.theme_system",
            Self::Light => "app.theme_light",
            Self::Dark => "app.theme_dark",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SoundChoice {
    #[default]
    All,
    /// Seulement quand un agent a besoin de moi.
    ForMe,
    Off,
}

impl SoundChoice {
    pub const ALL: [Self; 3] = [Self::All, Self::ForMe, Self::Off];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::All => "app.sound_all",
            Self::ForMe => "app.sound_for_me",
            Self::Off => "app.sound_off",
        }
    }
}

/// Où vit un projet. Le mot de passe d'une base partagée n'y figure jamais : le type ne peut pas le
/// contenir.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SavedLocation {
    File {
        path: PathBuf,
    },
    Shared {
        host: String,
        port: u16,
        database: String,
        user: String,
        tls: bool,
    },
}

impl From<&Location> for SavedLocation {
    fn from(location: &Location) -> Self {
        match location {
            Location::Sqlite(path) => Self::File { path: path.clone() },
            Location::Postgres(c) => Self::Shared {
                host: c.host.clone(),
                port: c.port,
                database: c.database.clone(),
                user: c.user.clone(),
                tls: c.tls,
            },
        }
    }
}

impl SavedLocation {
    pub fn with_password(&self, password: &str) -> Location {
        match self {
            Self::File { path } => Location::Sqlite(path.clone()),
            Self::Shared {
                host,
                port,
                database,
                user,
                tls,
            } => Location::Postgres(PostgresConfig {
                host: host.clone(),
                port: *port,
                database: database.clone(),
                user: user.clone(),
                password: password.to_owned(),
                tls: *tls,
            }),
        }
    }

    /// Emplacement lisible, sans secret.
    pub fn address(&self) -> String {
        match self {
            Self::File { path } => path.display().to_string(),
            Self::Shared {
                host,
                port,
                database,
                user,
                ..
            } => format!("{user}@{host}:{port}/{database}"),
        }
    }
}

/// Un projet du menu, et la façon dont on le regarde.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedProject {
    /// Montré tant que le projet n'est pas ouvert.
    pub name: String,
    pub location: SavedLocation,
    #[serde(default)]
    pub view: View,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    /// `None` : langue du système.
    pub lang: Option<Lang>,
    /// `None` : celui du système d'exploitation.
    pub user: Option<String>,
    pub reduced_motion: bool,
    pub sound: SoundChoice,
    /// De 0 à 100 ; conservé quand le son est coupé.
    pub volume: u8,
    /// Taille intérieure de la fenêtre, en points.
    pub window: Option<[f32; 2]>,
    /// Le projet montré à la fermeture.
    pub current: usize,
    pub projects: Vec<SavedProject>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::default(),
            lang: None,
            user: None,
            reduced_motion: false,
            sound: SoundChoice::default(),
            volume: 60,
            window: None,
            current: 0,
            projects: Vec::new(),
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    /// Écrit à côté, puis remplace : une coupure ne laisse jamais un fichier à moitié écrit.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let text = toml::to_string(self).map_err(io::Error::other)?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let draft = path.with_extension("toml.new");
        let mut file = fs::File::create(&draft)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&draft, path)
    }

    pub fn lang(&self) -> Lang {
        self.lang.unwrap_or_else(|| {
            sys_locale::get_locales()
                .find_map(|l| Lang::from_locale(&l))
                .unwrap_or(Lang::En)
        })
    }
}

/// `trackstorm/settings.toml`, dans le dossier de configuration de la personne.
pub fn default_path() -> Option<PathBuf> {
    let folders = directories::ProjectDirs::from("", "", "TrackStorm")?;
    Some(folders.config_dir().join("settings.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Settings {
        Settings {
            lang: Some(Lang::Fr),
            sound: SoundChoice::ForMe,
            window: Some([900.0, 600.0]),
            projects: vec![
                SavedProject {
                    name: "Site".into(),
                    location: SavedLocation::File {
                        path: "C:/projets/site.trackstorm".into(),
                    },
                    view: View::default(),
                },
                SavedProject {
                    name: "Équipe".into(),
                    location: SavedLocation::Shared {
                        host: "db".into(),
                        port: 5432,
                        database: "suivi".into(),
                        user: "ana".into(),
                        tls: true,
                    },
                    view: View::default(),
                },
            ],
            ..Settings::default()
        }
    }

    #[test]
    fn settings_survive_a_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sous-dossier/settings.toml");
        sample().save(&path).unwrap();
        sample().save(&path).unwrap();
        assert_eq!(Settings::load(&path), sample());
        assert!(!path.with_extension("toml.new").exists());
    }

    #[test]
    fn a_broken_file_gives_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        assert_eq!(Settings::load(&path), Settings::default());
        fs::write(&path, "volume = \"fort\"").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
    }

    #[test]
    fn a_password_is_never_written() {
        let config = PostgresConfig::from_url("postgres://ana:s3cret@db/suivi").unwrap();
        let mut settings = sample();
        settings.projects[1].location = (&Location::Postgres(config)).into();
        let text = toml::to_string(&settings).unwrap();
        assert!(!text.contains("s3cret"), "{text}");
        assert_eq!(settings.projects[1].location.address(), "ana@db:5432/suivi");
    }
}
