# Lanceur, versions et mises à jour

Repris d'ArchiBald le 29 décembre 2026. Suivi : `tasks.md`, section 8.

## Pourquoi un lanceur

Avant lui, se mettre à jour demandait de surveiller GitHub, de télécharger une archive et de remplacer
des fichiers dont une IA se servait peut-être. Le lanceur se télécharge une fois. Ensuite, l'application
propose elle-même ses mises à jour, l'adresse donnée aux IA ne change plus, et une version qui déplaît se
quitte en rouvrant la précédente.

**Différence avec ArchiBald.** Là-bas, un projet peut être figé sur une version, et chaque projet s'ouvre
dans sa fenêtre. Ici, une fenêtre montre tous les projets : elle n'a qu'une version. On ne fige donc rien,
et le lanceur choisit une version qui sait ouvrir **tous** les projets qu'on lui donne.

## Le lanceur

Un petit programme sans fenêtre, sous plusieurs noms, à la façon de `rustup` :

| Nom | Ce qu'il fait |
|---|---|
| `trackstorm` | démarre l'application |
| `trackstorm-cli` | démarre la ligne de commande |
| `trackstorm-mcp` | démarre le serveur MCP |
| `trackstorm-launcher` | gère les versions : `list`, `available`, `install`, `install-file`, `uninstall`, `default`, `self-update` |

Ce sont deux exécutables : `trackstorm-launcher-gui`, sans console sous Windows, publié sous le nom
`trackstorm` ; `trackstorm-launcher`, publié sous les trois autres.

Les vrais programmes sont dans le dossier de données de la personne, sans droits d'administrateur :

```
versions/0.2.0/      trackstorm, trackstorm-cli, trackstorm-mcp, version.toml
versions/0.2.1/      …
launcher.toml        version par défaut, recherche quotidienne
```

`TRACKSTORM_HOME` remplace ce dossier. `version.toml` est écrit à la publication par `cargo xtask
manifest` : la version, le format de données qu'elle écrit, et le lanceur le plus ancien qui sait la
démarrer.

Sous Unix, le lanceur cède sa place (`exec`). Sous Windows, il démarre la version avec les mêmes flux
d'entrée et de sortie et rend son code de sortie : une IA qui parle au serveur MCP ne voit pas la
différence. La version démarrée reçoit le dossier du lanceur dans `TRACKSTORM_LAUNCHER`. Sans cette
variable (compilation depuis les sources), l'application ne parle jamais de versions.

## Quelle version démarre

1. Celle qu'on nomme : `+0.3.2` en premier argument, ou la variable `TRACKSTORM_VERSION`.
2. Celle que la personne a choisie par défaut, si elle sait ouvrir les projets donnés.
3. La plus récente installée qui le sait. Une préversion ne sert que s'il n'y a rien d'autre.

Un projet est donné par un argument (fichier ou adresse PostgreSQL, mot de passe dans
`TRACKSTORM_PGPASSWORD`) ou, pour la CLI, par `TRACKSTORM_PROJECT`. Seul son format est lu
(`Store::read_format`), sans rien écrire. S'il est illisible, le lanceur fait comme s'il n'était pas là :
la version démarrée dira ce qui ne va pas.

Si aucune version ne convient, l'application propose d'en installer une dans une boîte de dialogue. La
CLI et le serveur MCP n'ont personne à qui demander : ils écrivent la commande à lancer et sortent avec
le code 3.

Un projet **plus ancien** que la version démarrée s'ouvre partout : c'est l'application qui demande avant
de le mettre à jour. Une base partagée n'est donc jamais mise à jour parce que quelqu'un a installé une
nouvelle version.

## Proposer les mises à jour

- Une fois par jour au plus, l'application demande à GitHub la liste des versions publiées. Rien d'autre
  ne part, et cela se coupe dans la fenêtre des versions.
- Elle propose en bas du menu la version stable la plus récente de la **même majeure**. « Plus tard » la
  cache jusqu'à la prochaine recherche. Une majeure ou une préversion se choisit dans la fenêtre.
- À qui a choisi une version par défaut, elle ne propose rien : cette personne a décidé.
- L'installation se fait à côté, sans fermer l'application. La nouvelle version sert à la prochaine
  ouverture ; une IA connectée garde la sienne jusqu'à sa prochaine session.
- **Réglages › Versions de TrackStorm** : les versions installées (les retirer, en choisir une par défaut)
  et celles qui sont publiées. Celle qui tourne ne se retire pas.

## Installer sans risque

L'archive est comparée à `SHA256SUMS`, lui-même signé dès qu'il existe une clé (voir
[CONTRIBUTING.md](../CONTRIBUTING.md#signature-des-versions)). Elle est ensuite extraite dans un dossier
provisoire, puis renommée d'un coup en `versions/<X.Y.Z>/` : une installation interrompue ne laisse jamais
une version à moitié posée.

Sans réseau, `trackstorm-launcher install-file <archive>` installe une archive apportée à la main,
vérifiée par le `SHA256SUMS` posé à côté. Sans lui, il faut ajouter `--unverified`.

## Deux familles de versions

Le lanceur est une crate de ce dépôt, mais il est publié à part, avec son propre numéro.

| | Application | Lanceur |
|---|---|---|
| Tag | `v0.3.0` | `launcher-v0.1.0` |
| Numéro | `Cargo.toml` à la racine | `crates/trackstorm-launcher/Cargo.toml` |
| Notes | `CHANGELOG.md` et `CHANGELOG.fr.md` | les deux mêmes, à côté de son `Cargo.toml` |
| « Latest » sur GitHub | jamais | **toujours** : c'est lui qu'on télécharge |

- Le lanceur ne lit jamais `/releases/latest` : il trie la liste des versions par le début de leur tag, et
  n'installe que celles qui ont un `version.toml`. Les 0.1.0 et 0.1.1, d'avant lui, n'en ont pas.
- `trackstorm-launcher self-update` remplace ses fichiers en place. Sous Windows, un programme qui tourne
  ne s'écrase pas mais se renomme : l'ancien devient `….old`, retiré au démarrage suivant.
- **Contrat.** Un lanceur doit savoir démarrer toutes les versions publiées après lui. La disposition de
  `versions/<X.Y.Z>/`, `version.toml`, la table `schema_version`, `+X.Y.Z` et `TRACKSTORM_VERSION` ne
  changent qu'en ajoutant. Une version qui attend davantage monte `min_launcher` dans le `Cargo.toml`
  racine : l'application propose alors de mettre le lanceur à jour avant de démarrer.
- **macOS** : `TrackStorm.app` contient le lanceur et ses trois autres noms, dans `Contents/MacOS`.
