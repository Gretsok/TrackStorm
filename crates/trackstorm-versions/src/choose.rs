//! Quelle version installée démarre, et laquelle proposer. Rien que du calcul : ni disque, ni
//! réseau.

use crate::release::{Release, ReleaseFamily};
use semver::Version;

/// Une version de l'application installée, et le format de données qu'elle écrit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledVersion {
    pub version: Version,
    pub format: i64,
}

/// Tout ce qui décide de la version, du plus fort au plus faible.
#[derive(Clone, Debug, Default)]
pub struct VersionRequest {
    /// `+0.3.2` en premier argument, ou `TRACKSTORM_VERSION`.
    pub explicit: Option<Version>,
    /// Format du projet à ouvrir ; le plus récent s'il y en a plusieurs.
    pub format: Option<i64>,
    /// Version par défaut choisie par la personne.
    pub default: Option<Version>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VersionChoice {
    Use(Version),
    /// Aucune version installée ne convient : voilà ce qu'il faudrait installer.
    Missing(WantedVersion),
}

/// Une version qui conviendrait, installée ou non.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WantedVersion {
    Exact(Version),
    /// Une version qui écrit au moins ce format (projet plus récent que tout ce qui est installé).
    Format(i64),
    /// N'importe laquelle : la plus récente convient.
    Any,
}

/// Choisit la version installée qui démarre : celle par défaut si elle sait ouvrir le projet, sinon
/// la plus récente qui le sait. Un projet plus ancien convient à toutes : l'application demandera
/// avant de le mettre à jour. Une préversion n'est choisie que si on la nomme (explicitement ou
/// comme version par défaut), ou s'il n'y a rien d'autre.
pub fn choose_version(installed: &[InstalledVersion], request: &VersionRequest) -> VersionChoice {
    let find = |v: &Version| installed.iter().find(|i| i.version == *v);
    if let Some(explicit) = &request.explicit {
        return match find(explicit) {
            Some(found) => VersionChoice::Use(found.version.clone()),
            None => VersionChoice::Missing(WantedVersion::Exact(explicit.clone())),
        };
    }
    let opens = |i: &&InstalledVersion| request.format.is_none_or(|format| i.format >= format);
    let newest = |stable: bool| {
        let accepted = installed.iter().filter(opens);
        accepted
            .filter(|i| !stable || i.version.pre.is_empty())
            .max_by(|a, b| a.version.cmp(&b.version))
    };
    let default = request.default.as_ref().and_then(find).filter(opens);
    let chosen = default.or_else(|| newest(true)).or_else(|| newest(false));
    match (chosen, request.format) {
        (Some(chosen), _) => VersionChoice::Use(chosen.version.clone()),
        (None, Some(format)) => VersionChoice::Missing(WantedVersion::Format(format)),
        (None, None) => VersionChoice::Missing(WantedVersion::Any),
    }
}

/// La version à proposer d'elle-même : la plus récente de la même majeure que `installed`. Jamais de
/// majeure ni de préversion : on va les chercher dans la fenêtre des versions.
pub fn find_update<'a>(installed: &[Version], available: &'a [Release]) -> Option<&'a Release> {
    let stable = installed.iter().filter(|v| v.pre.is_empty()).max();
    let newest = stable.or_else(|| installed.iter().max())?;
    Release::latest_stable(available, |r| {
        r.family == ReleaseFamily::App
            && r.version.major == newest.major
            && r.version > *newest
            && !installed.contains(&r.version)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    fn installed() -> Vec<InstalledVersion> {
        [
            ("0.2.0", 2),
            ("0.3.1", 3),
            ("0.3.0", 3),
            ("0.4.0-beta.1", 4),
        ]
        .map(|(version, format)| InstalledVersion {
            version: v(version),
            format,
        })
        .to_vec()
    }

    fn choose(explicit: Option<&str>, format: Option<i64>, default: Option<&str>) -> VersionChoice {
        let request = VersionRequest {
            explicit: explicit.map(v),
            format,
            default: default.map(v),
        };
        choose_version(&installed(), &request)
    }

    fn uses(version: &str) -> VersionChoice {
        VersionChoice::Use(v(version))
    }

    fn release(version: &str) -> Release {
        Release {
            family: ReleaseFamily::App,
            version: v(version),
            prerelease: !v(version).pre.is_empty(),
            page: String::new(),
            assets: Vec::new(),
        }
    }

    #[test]
    fn a_named_version_wins_over_everything() {
        assert_eq!(choose(Some("0.2.0"), Some(3), Some("0.3.1")), uses("0.2.0"));
        let missing = VersionChoice::Missing(WantedVersion::Exact(v("0.9.0")));
        assert_eq!(choose(Some("0.9.0"), None, None), missing);
    }

    #[test]
    fn the_default_starts_unless_it_cannot_open_the_project() {
        assert_eq!(choose(None, None, None), uses("0.3.1"));
        assert_eq!(choose(None, None, Some("0.2.0")), uses("0.2.0"));
        assert_eq!(choose(None, Some(2), Some("0.2.0")), uses("0.2.0"));
        assert_eq!(choose(None, Some(3), Some("0.2.0")), uses("0.3.1"));
        // Retirée depuis : la plus récente prend sa place.
        assert_eq!(choose(None, None, Some("0.1.0")), uses("0.3.1"));
        assert_eq!(
            choose(None, None, Some("0.4.0-beta.1")),
            uses("0.4.0-beta.1")
        );
    }

    #[test]
    fn a_prerelease_starts_by_itself_only_when_nothing_else_can() {
        assert_eq!(choose(None, Some(4), None), uses("0.4.0-beta.1"));
        let missing = VersionChoice::Missing(WantedVersion::Format(5));
        assert_eq!(choose(None, Some(5), None), missing);
        assert_eq!(
            choose_version(&[], &VersionRequest::default()),
            VersionChoice::Missing(WantedVersion::Any)
        );
    }

    #[test]
    fn only_a_newer_stable_version_of_the_same_major_is_offered() {
        let available = ["1.0.0", "0.4.0-beta.2", "0.3.2", "0.3.1", "0.2.1"].map(release);
        let offered = |installed: &[&str]| {
            let installed: Vec<_> = installed.iter().map(|s| v(s)).collect();
            find_update(&installed, &available).map(|r| r.version.to_string())
        };
        assert_eq!(offered(&["0.2.0"]).as_deref(), Some("0.3.2"));
        assert_eq!(offered(&["0.2.0", "0.3.2"]), None);
        // Qui essaie une préversion reçoit toujours les correctifs de sa version stable.
        assert_eq!(
            offered(&["0.3.1", "0.4.0-beta.1"]).as_deref(),
            Some("0.3.2")
        );
        assert_eq!(offered(&["1.0.0"]), None);
        assert_eq!(offered(&[]), None);
    }

    #[test]
    fn a_launcher_is_never_offered_as_the_application() {
        let mut launcher = release("0.9.0");
        launcher.family = ReleaseFamily::Launcher;
        assert_eq!(find_update(&[v("0.2.0")], &[launcher]), None);
    }
}
