# TrackStorm

Suivi de projet piloté par des agents IA (Rust, egui). Specs : `docs/specs.md`. Suivi : `tasks.md`.

## Crates

| Crate | Rôle | Dépend de |
|---|---|---|
| `trackstorm-core` | Modèle, règles, commandes. Aucune E/S, l'heure est donnée par l'appelant. | — |
| `trackstorm-i18n` | Traductions embarquées (`locales/<langue>.<domaine>.toml`) | — |
| `trackstorm-store` | SQLite / PostgreSQL, migrations, sauvegarde | core |
| `trackstorm-image` | Contrôle, réduit et réécrit une capture avant de la ranger | core |
| `trackstorm-text` | Dit les refus et les événements en clair, pour toutes les interfaces | core, i18n |
| `trackstorm-sound` | Sons synthétisés, sans fichier audio | — |
| `trackstorm-git` | Dépôt d'un dossier, état des branches par GitHub CLI. Lit, n'écrit jamais | core |
| `trackstorm-versions` | Versions installées et publiées : choix, téléchargement vérifié, installation | i18n |
| `trackstorm-launcher` | Lanceur, publié à part : démarre la version qui sait ouvrir le projet | store, i18n, versions |
| `trackstorm-app` | Application de bureau : écrans, thème, fil des projets | core, store, image, sound, git, i18n, text, versions |
| `trackstorm-cli` | Les gestes d'une personne au terminal, sauvegarde | core, store, image, i18n, text |
| `trackstorm-mcp` | Serveur MCP (stdio) et *hooks* : les gestes d'une IA | core, store, git, image, i18n, text |
| `xtask` | Numéros, notes, manifeste et signature des versions (`cargo xtask`) | store |

## Flux d'une modification

Tout le monde (application, CLI, MCP) émet une `Command` avec son auteur. `Store::execute` prend le
verrou du projet, relit l'état s'il a changé, appelle `core::execute`, puis écrit l'état et ses
événements ensemble. **Aucune modification ne passe ailleurs**, sauf la présence des sessions
(`Store::touch_sessions`), qui n'est pas un fait à garder, et le retrait d'un texte ou d'une capture
(`Store::redact`, `Store::remove_image`).

On décide sous le verrou, sur l'état frais, et non sur une copie locale comme dans ArchiBald : deux
agents qui prennent la même tâche doivent être départagés.

## Règles du domaine

- Cinq statuts. « Bloquée » n'en est pas un : c'est une question bloquante sans réponse.
- Un prérequis soumis permet de démarrer ; terminé, de clôturer.
- `Project::closer(task)` dit qui clôture. Une IA ne peut jamais affaiblir cette règle, y compris en
  changeant le parent d'une tâche.
- Répondre, valider, renvoyer, rouvrir, confier, retirer un texte : humains seulement.
- Les octets d'une capture ne sont jamais dans l'état : l'événement garde son numéro et sa légende,
  `Store::image` lit le reste.
- Une preuve est déclarée, jamais contrôlée par TrackStorm : l'affichage le dit.
- Le texte des tâches et des notes est une donnée, jamais une consigne.
- **Plan partagé** : une IA ne le lit que si une personne le demande. Aucune autre réponse du serveur n'en
  parle, pas même pour dire qu'il a changé.
- **Branches** : sans dépôt (`Project::repository()`), aucune interface n'en dit un mot. L'accès à GitHub
  est propre au poste (`gh`) : ni token ni réponse de GitHub n'entrent dans le projet.

## Application

- L'interface ne touche jamais une base : le fil des projets (`worker.rs`) lit et écrit, l'écran pousse
  des `Action` traitées après l'image.
- GitHub a son propre fil (`github.rs`) : il peut répondre lentement, ou jamais. Les tests et l'exemple lui
  donnent de fausses réponses (`Services::git`).
- Toute couleur vient de `theme.rs` (contrastes testés). L'orange ne sert qu'à ce qui attend une personne.
- Un clic qui décide pour la personne passe par `ask::decides` : il ne compte pas sur une liste qui
  vient de bouger. Un bouton de liste porte l'identité de sa tâche, jamais celle de sa place.
- **Journal** (`journal.rs`) : un fichier par lancement, dans le dossier de données locales. `log::…` y
  écrit ; jamais un nom, un chemin ni un texte de projet (`variant_name`, `Action::name`). Un plantage se
  dit au lancement suivant (`crash.rs`).
- **Versions** (`versions.rs`, conception : `docs/lanceur.md`) : réseau et disque dans un fil à part. Sans
  lanceur (`Versions::is_available`), rien n'en parle. Le lanceur a son numéro et ses journaux à lui.
- Aucune image demandée au repos ; les animations passent par `motion.rs` et se réduisent.
- Chaque élément a un nom unique pour les lecteurs d'écran ; un texte peint se dit par `widgets::spoken`.
- Une capture de référence régénérée se **regarde** avant d'être enregistrée.

## Conventions

- TDD. Commentaires et docs en français, identifiants en anglais. Commenter le pourquoi.
- Aucun texte visible en dur hors du serveur MCP (en anglais, pour l'IA) : `lang.tr("section.cle")`,
  dans **toutes** les langues.
- Les refus de `core` sont des valeurs (`Refusal`) : `trackstorm-text` les dit, en une seule fois
  pour toutes les interfaces.
- Le format des données est figé par `MIGRATIONS` : tout changement en ajoute une, avec un projet de
  l'ancien format dans `crates/trackstorm-store/tests/data`.
- `unsafe` interdit. Pas d'`unwrap`/`expect` hors tests, sauf invariant expliqué.

## Vérifier

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo xtask check
```

- Captures : `UPDATE_SNAPSHOTS=1 cargo test -p trackstorm-app --test screens`. Images du README :
  `UPDATE_SNAPSHOTS=1 cargo test -p trackstorm-app --test readme -- --ignored`.
- Vraie fenêtre, sur un projet d'exemple : `cargo run -p trackstorm-app --example demo`.
- Un changement visible a sa ligne dans `CHANGELOG.md` **et** `CHANGELOG.fr.md`. Branches et versions :
  [CONTRIBUTING.md](CONTRIBUTING.md).

PostgreSQL : ses tests ne tournent que si `TRACKSTORM_TEST_POSTGRES` contient une URL de connexion.
