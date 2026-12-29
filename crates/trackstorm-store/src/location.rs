//! Où vit la base d'un projet : un fichier, ou une base PostgreSQL.

use crate::StoreError;
use std::{fmt, path::PathBuf};

/// Variable d'environnement qui fournit le mot de passe PostgreSQL quand l'adresse n'en contient
/// pas : il n'apparaît alors ni dans l'historique du shell ni dans la liste des processus.
pub const PASSWORD_VARIABLE: &str = "TRACKSTORM_PGPASSWORD";

/// Où vit la base d'un projet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    Sqlite(PathBuf),
    Postgres(PostgresConfig),
}

impl Location {
    /// Ce que désigne l'argument `<projet>` d'une commande : un fichier SQLite, ou une adresse
    /// `postgres://…` que `password` complète si elle n'a pas de mot de passe.
    pub fn from_argument(argument: &str, password: Option<&str>) -> Result<Self, StoreError> {
        if !argument.starts_with("postgres://") && !argument.starts_with("postgresql://") {
            return Ok(Self::Sqlite(argument.into()));
        }
        let mut config = PostgresConfig::from_url(argument)?;
        if config.password.is_empty() {
            config.password = password.unwrap_or_default().to_owned();
        }
        Ok(Self::Postgres(config))
    }

    /// Nom lisible de l'emplacement, sans le mot de passe : chemin du fichier, ou
    /// `utilisateur@hôte:port/base`.
    pub fn display_name(&self) -> String {
        match self {
            Self::Sqlite(path) => path.display().to_string(),
            Self::Postgres(c) => format!("{}@{}:{}/{}", c.user, c.host, c.port, c.database),
        }
    }

    /// Le dossier synchronisé où se trouve le fichier, s'il y en a un : deux postes y écriraient le
    /// même fichier SQLite sans se voir, et l'abîmeraient.
    pub fn synchronised_folder(&self) -> Option<&'static str> {
        const SERVICES: [&str; 5] = [
            "OneDrive",
            "Dropbox",
            "Google Drive",
            "iCloudDrive",
            "Nextcloud",
        ];
        let Self::Sqlite(path) = self else {
            return None;
        };
        let path = std::path::absolute(path).unwrap_or_else(|_| path.clone());
        let folders: Vec<_> = path
            .parent()?
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
            .collect();
        SERVICES.into_iter().find(|service| {
            let service = service.to_lowercase();
            // « OneDrive - Société » est le dossier d'un compte professionnel.
            let personal = |f: &String| *f == service || f.starts_with(&format!("{service} - "));
            folders.iter().any(personal)
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct PostgresConfig {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    pub password: String,
    /// Exige une connexion chiffrée.
    pub tls: bool,
}

// Écrit à la main pour ne jamais afficher le mot de passe dans un journal.
impl fmt::Debug for PostgresConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PostgresConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("database", &self.database)
            .field("user", &self.user)
            .field("password", &"***")
            .field("tls", &self.tls)
            .finish()
    }
}

fn percent_decode(s: &str) -> Result<String, StoreError> {
    let bad = || StoreError::InvalidLocation("invalid percent-encoding in URL".into());
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3).ok_or_else(bad)?;
            out.push(u8::from_str_radix(hex, 16).map_err(|_| bad())?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| bad())
}

impl PostgresConfig {
    /// Lit `postgres://utilisateur:motdepasse@hôte:port/base?sslmode=require`. Le port vaut 5432
    /// par défaut. La connexion est chiffrée, avec contrôle du certificat, sauf si l'hôte est cette
    /// machine (`localhost`, `127.0.0.1`, `::1`) ; `sslmode=require`, `verify-ca` ou `verify-full`
    /// l'exige même là, `sslmode=disable` y renonce partout. `prefer` et `allow` ne changent rien :
    /// on ne passe jamais en clair vers une autre machine sans que ce soit écrit.
    ///
    /// Les messages d'erreur ne répètent jamais l'URL (elle contient le mot de passe).
    pub fn from_url(url: &str) -> Result<Self, StoreError> {
        let err = |m: &str| StoreError::InvalidLocation(m.to_owned());
        let rest = url
            .strip_prefix("postgresql://")
            .or_else(|| url.strip_prefix("postgres://"))
            .ok_or_else(|| err("URL must start with postgres:// or postgresql://"))?;
        let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (authority, database) = rest
            .split_once('/')
            .ok_or_else(|| err("URL has no database name"))?;
        let database = percent_decode(database)?;
        if database.is_empty() {
            return Err(err("URL has no database name"));
        }
        let (userinfo, hostport) = authority.rsplit_once('@').unwrap_or(("", authority));
        let (user, password) = userinfo.split_once(':').unwrap_or((userinfo, ""));
        let user = percent_decode(user)?;
        if user.is_empty() {
            return Err(err("URL has no user"));
        }
        let (host, port) = if let Some(v6) = hostport.strip_prefix('[') {
            let (host, after) = v6.split_once(']').ok_or_else(|| err("invalid IPv6 host"))?;
            (host, after.strip_prefix(':'))
        } else {
            match hostport.rsplit_once(':') {
                Some((h, p)) => (h, Some(p)),
                None => (hostport, None),
            }
        };
        if host.is_empty() {
            return Err(err("URL has no host"));
        }
        let port = match port {
            None | Some("") => 5432,
            Some(p) => p.parse().map_err(|_| err("invalid port"))?,
        };
        let host = percent_decode(host)?;
        let local = ["localhost", "127.0.0.1", "::1"];
        let distant = !local.iter().any(|name| host.eq_ignore_ascii_case(name));
        let mut tls = distant;
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            if let Some(("sslmode", mode)) = pair.split_once('=') {
                tls = match mode {
                    "disable" => false,
                    "allow" | "prefer" => distant,
                    "require" | "verify-ca" | "verify-full" => true,
                    _ => return Err(err("unknown sslmode")),
                };
            }
        }
        Ok(Self {
            host,
            port,
            database,
            user,
            password: percent_decode(password)?,
            tls,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_url_full() {
        let c = PostgresConfig::from_url(
            "postgres://bob:p%40ss%3Aw@db.example.com:6543/my%20base?sslmode=require&x=1",
        )
        .unwrap();
        assert_eq!(c.user, "bob");
        assert_eq!(c.password, "p@ss:w");
        assert_eq!(c.host, "db.example.com");
        assert_eq!(c.port, 6543);
        assert_eq!(c.database, "my base");
        assert!(c.tls);
    }

    #[test]
    fn from_url_defaults_and_ipv6() {
        let c = PostgresConfig::from_url("postgresql://u@[::1]/d").unwrap();
        assert_eq!((c.host.as_str(), c.port, c.tls), ("::1", 5432, false));
        assert!(c.password.is_empty());
    }

    #[test]
    fn from_url_encrypts_unless_local_or_refused() {
        for (url, tls) in [
            ("postgres://u@db.example.com/d", true),
            ("postgres://u@db.example.com/d?sslmode=prefer", true),
            ("postgres://u@db.example.com/d?sslmode=allow", true),
            ("postgres://u@db.example.com/d?sslmode=disable", false),
            ("postgres://u@localhost.example.com/d", true),
            ("postgres://u@LocalHost/d", false),
            ("postgres://u@127.0.0.1/d?sslmode=prefer", false),
            ("postgres://u@[::1]/d", false),
            ("postgres://u@localhost/d?sslmode=require", true),
        ] {
            assert_eq!(PostgresConfig::from_url(url).unwrap().tls, tls, "{url}");
        }
    }

    #[test]
    fn from_url_rejects_garbage_without_leaking() {
        for bad in [
            "mysql://u:secret@h/d",
            "postgres://u:secret@h",
            "postgres://:secret@h/d",
        ] {
            let e = PostgresConfig::from_url(bad).unwrap_err().to_string();
            assert!(!e.contains("secret"), "{e}");
        }
    }

    #[test]
    fn debug_and_display_hide_password() {
        let loc = Location::Postgres(PostgresConfig {
            host: "h".into(),
            port: 1,
            database: "d".into(),
            user: "u".into(),
            password: "topsecret".into(),
            tls: false,
        });
        assert!(!format!("{loc:?}").contains("topsecret"));
        assert!(!loc.display_name().contains("topsecret"));
        assert_eq!(loc.display_name(), "u@h:1/d");
    }

    #[test]
    fn synchronised_folders_are_recognised() {
        let folder = |path: &str| Location::Sqlite(path.into()).synchronised_folder();
        assert_eq!(
            folder("C:/Users/lea/OneDrive/x.trackstorm"),
            Some("OneDrive")
        );
        assert_eq!(
            folder("C:/Users/lea/OneDrive - Acme/x.trackstorm"),
            Some("OneDrive")
        );
        assert_eq!(folder("/home/lea/Dropbox/a/x.trackstorm"), Some("Dropbox"));
        assert_eq!(folder("/home/lea/dropbox-api/x.trackstorm"), None);
        assert_eq!(folder("C:/Projets/OneDrive.trackstorm"), None);
    }
}
