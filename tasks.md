# Suivi de TrackStorm

Légende : `[ ]` à faire · `[~]` en cours · `[x]` fait et vérifié

Specs : [docs/specs.md](docs/specs.md). Méthode reprise d'ArchiBald : le test d'abord, un jalon n'est
fini que vérifié en vrai, et ce qui n'a pas pu être vérifié est écrit ici.

| Jalon | Ce qu'on peut faire à la fin | Dépend de |
|---|---|---|
| 0 · Socle | Compiler et tester un projet vide, propre | — |
| 1 · Règles | Dérouler SMTP-42 en mémoire, dans un test | 0 |
| 2 · Base et ligne de commande | Suivre un projet au terminal, le sauvegarder | 1 |
| 3 · Serveur MCP | **Deux sessions IA se relaient** ; TrackStorm suit son propre développement | 2 |
| 3 bis · Timeline et captures | **Un agent raconte son travail, images comprises** | 3 |
| 4 · Maquettes | Choisir l'apparence avant de la coder | — |
| 5 · Application | **Première version utilisable au quotidien (0.1)** : tableau, Kanban, activité, timeline | 3 bis, 4 |
| 6 · Confort | Filtres, sons, langues, fluidité | 5 |
| 7 · Équipe | Partager un projet par PostgreSQL | 5 |
| 8 · Publication | Télécharger une version | 6, 7 |
| 9 · Plan et branches | Partager un plan, suivre la branche de chaque tâche | 5 |

Le jalon 3 est le vrai test de l'idée : si les agents ne notent pas d'eux-mêmes, on corrige avant de
dessiner quoi que ce soit.

## 0 · Socle
- [x] Workspace, profils, lints (`unsafe` interdit), `rustfmt`, `.gitattributes`
- [x] Dépôt Git local, `CLAUDE.md`
- [x] `trackstorm-i18n` repris d'ArchiBald, avec le test de parité des langues
- [x] CI prête (format, clippy, tests sous Windows, Linux et macOS), active à la publication

**Fini quand** `fmt`, `clippy -D warnings` et `test` passent.

## 1 · Règles (`trackstorm-core`)
- [x] Modèle : projet, tâches, critères, liens, sessions, participations, questions, événements
- [x] Commandes et refus expliqués ; qui a le droit de quoi (humain, IA)
- [x] Statuts, blocage déduit, prérequis, parenté, cycles
- [x] Soumission critère par critère ; trois règles de validation
- [x] Présence, silence, reprise, avec une heure fournie de l'extérieur
- [x] Vue de reprise ; ressemblance entre tâches
- [x] Tests aléatoires : aucune suite de commandes ne casse une règle, tout changement a son événement

**Fini quand** SMTP-42 se déroule en entier dans un test, refus compris.

## 2 · Base et ligne de commande (`trackstorm-store`, `trackstorm-cli`)
- [x] Couche SQL, format et migrations repris d'ArchiBald, fichiers piégés compris
- [x] Décision sous le verrou ; clé de requête rejouable
- [x] Concurrence essayée avec de vrais processus : prise simultanée, notes simultanées, processus tué
- [x] Retrait d'un texte : introuvable aussi dans les octets du fichier
- [x] Sauvegarde et restauration ; même UUID à deux endroits
- [x] CLI : créer, lister, montrer, répondre, valider, renvoyer, rouvrir, retirer, sauvegarder

**Pas vérifié** : PostgreSQL. Le code compile et ses tests sont écrits, mais aucun serveur n'était
joignable (Docker arrêté). Voir le jalon 7.

**Fini quand** SMTP-42 se joue au terminal et que la restauration rend la même vue de reprise.

## 3 · Serveur MCP (`trackstorm-mcp`)
- [x] Les 12 outils, leurs schémas, leurs erreurs
- [x] Présence tenue par le processus ; départ noté à la fermeture
- [x] « Ce qui a changé depuis votre dernier appel »
- [x] Plusieurs projets, plusieurs agents dans un même processus
- [x] Paragraphe pour `CLAUDE.md` / `AGENTS.md` ; commandes pour les *hooks* de Claude Code
- [x] Réponses bornées : 50 000 caractères au plus sur une fiche remplie aux limites
- [ ] Essai avec un **vrai** client : une session s'arrête, une autre reprend sans qu'on lui explique
- [ ] Mesure : sur cinq tâches réelles, combien ont une prochaine étape et des preuves lisibles
- [~] Ce fichier migre dans TrackStorm ; il ne garde que les décisions

**Où on en est** : une IA (celle qui écrit TrackStorm) suit déjà son travail dans un projet TrackStorm,
par le protocole. Les tests lancent le vrai serveur avec un client écrit
pour eux. Il manque le relais
entre deux sessions d'un client du commerce.

**Fini quand** la reprise entre deux sessions marche avec un vrai client, après redémarrage.

## 3 bis · Timeline et captures (core, store, mcp, cli)
Demandé le 28 décembre 2026 : voir ce qui se passe sur une tâche, avec l'heure et des images.

- [x] Groupe d'une tâche ; avancement compté sur les critères vérifiés ; format 2, avec sa migration
- [x] Message d'une personne à l'agent, distinct d'une décision ; tâche confiée à un agent présent
- [x] Captures jointes à un compte rendu : vérifiées, réduites, enregistrées dans le projet
- [x] Retrait d'une capture : introuvable dans les octets du fichier
- [x] Sauvegarde, restauration et copie d'un projet, images comprises
- [x] Rappel quand un agent n'a pas rendu compte depuis 15 minutes ; *hook* pour celui qui n'appelle plus
      TrackStorm
- [x] Consignes aux IA : un retour par étape, une capture dès qu'il y a à voir, des phrases, des titres et
      des questions compréhensibles sans avoir suivi

**Où on en est** : le projet qui suit TrackStorm contient deux vraies captures, retrouvées à l'identique
dans une sauvegarde. L'une d'elles, retirée d'une copie, n'y était plus.

**Pas vérifié** : le *hook* du rappel avec un vrai client Claude Code.

**Fini quand** TrackStorm montre son propre développement dans sa timeline, captures comprises.

## 4 · Maquettes
- [x] Trois premières pistes, puis une version plus simple : écartées, il fallait un vrai outil de gestion
      de projet
- [x] Tableau, Kanban, activité, fiche avec timeline et captures, en clair et en sombre
- [x] La liste devient une feuille, comme dans un tableur
- [x] Apparence épurée, en clair et en sombre : une seule couleur vive, un seul en-tête
- [x] Vision reportée dans les specs

## 5 · Application (`trackstorm-app`, `trackstorm-sound`)
- [x] Thème et composants ; contrastes testés
- [x] Fil des projets ; plusieurs projets ouverts ; projet injoignable
- [x] Menu : ce qui t'attend, projets, agents
- [x] Projet : feuille (cellules modifiables, groupes, tri, colonnes, clavier), Kanban, activité ; recherche
- [x] Fiche : ce qu'on attend de moi, critères, timeline, captures agrandies, message à l'agent
- [x] Gestes humains, dont le texte à copier pour qu'une IA reprenne une tâche
- [x] « Connecter une IA » ; réglages ; alerte pour un dossier synchronisé
- [x] Clavier, noms accessibles, captures de référence regardées
- [x] Glisser une carte du Kanban : seules les colonnes où un geste mène s'éclairent
- [x] « Ta dernière visite », dans l'activité
- [x] Animations, avec un réglage pour les réduire ; sons, avec un réglage pour les couper
- [x] Journal de l'application ; un plantage se dit au lancement suivant et se signale ; un fil des projets
      arrêté se voit aussitôt
- [x] Vraie fenêtre, sur un projet d'exemple
- [x] Vraie fenêtre, avec une IA qui écrit en même temps

**Pas vérifié** : les sons n'ont pas été écoutés par une personne ; l'arbre lu par un vrai lecteur d'écran
non plus.

**Fini quand** SMTP-42 se joue avec une vraie IA et la vraie fenêtre, et que les quatre questions de la
finalité ont leur réponse à l'écran.

## 6 · Confort
- [x] Filtres par état, agent, priorité, échéance et étiquette
- [x] Un son quand une question ou une validation arrive
- [x] Fluidité mesurée avec 10 000 tâches : 0,8 ms par image en défilant, 240 images par seconde tenues dans
      la vraie fenêtre
- [x] Français, anglais, italien, allemand, espagnol
- [ ] Italien, allemand et espagnol relus par quelqu'un dont c'est la langue
- [x] Fluidité avec un long journal : 5 000 tâches et 100 000 événements, chiffres dans `docs/mesures.md`

## 7 · Équipe
- [x] PostgreSQL : même suite de tests que SQLite, sur le vrai serveur de la CI
- [x] Droits d'un membre donnés par `trackstorm-cli grants`
- [ ] Lecture seule réelle ; mot de passe dans le coffre du système (il n'est écrit nulle part : on le
      redonne à chaque ouverture)
- [x] Coupure et reconnexion : rien de perdu, rien en double
- [x] Passage d'un projet de SQLite à PostgreSQL, identifiants et journal gardés

## 8 · Publication
- [x] README en français et en anglais, images produites par l'application
- [x] Notes de version dans les deux langues, `cargo xtask` pour les contrôler
- [x] Dépôt GitHub, branches protégées
- [x] Version 0.1.0 téléchargée et lancée depuis GitHub (Windows ; macOS et Linux jamais essayés à la main)
- [x] Lanceur et mises à jour proposées dans la fenêtre (`docs/lanceur.md`)
- [x] Mise à jour jouée en vrai sous Windows, contre un serveur local qui imite GitHub : application, puis lanceur
- [ ] Clé de signature des versions, avant de publier le premier lanceur (CONTRIBUTING, « Signature des versions »)
- [ ] Une mise à jour téléchargée depuis GitHub, sur chaque système : possible une fois le lanceur publié
- [ ] Versions signées (Windows, macOS)

## 9 · Plan et branches
Demande du mainteneur, 29 décembre 2026.
- [x] Plan partagé : écran, terminal, `plan_read` et `plan_write` ; versions précédentes gardées
- [x] Une IA reste sur sa tâche : elle n'ouvre le plan que si on le lui demande
- [x] Dépôt trouvé par le serveur MCP, ou donné par une personne ; rien ne s'affiche sans dépôt
- [x] Branche nommée quand la tâche démarre ; colonne, Kanban, fiche, menu
- [x] État sur GitHub lu par GitHub CLI, essayé avec le vrai dépôt de TrackStorm
- [x] Icône et marche à suivre quand le poste n'a pas accès à GitHub
- [x] Essayé avec deux vraies IA : la première a travaillé sur la branche donnée sans ouvrir le plan ;
      la seconde, priée de le mettre à jour, l'a lu puis réécrit en disant pourquoi

**Pas vérifié** : `gh auth login` avec un token sur un poste neuf ; GitHub Enterprise et GitLab (le nom de
la branche s'affiche, pas son état).

## Risques
| Risque | Ce qu'on fait |
|---|---|
| Les agents oublient de noter | Mesuré au jalon 3, avant l'interface ; rappel après 15 minutes ; *hooks* en renfort |
| Les captures gonflent le fichier du projet | Réduites à 1 Mo au plus, quatre par compte rendu ; taille affichée |
| Une capture montre un secret | Consigne aux IA ; retrait par une personne |
| Trop de questions ou de validations | Sous-tâches closes par l'agent ; questions non bloquantes |
| La vue de reprise coûte trop cher à lire pour l'IA | Limites de taille ; longueur mesurée dans un test |
| Fichier abîmé par un dossier synchronisé | Alerte à l'ouverture ; sauvegarde simple |

## Décisions
| Sujet | Choix | Raison | État |
|---|---|---|---|
| Essence du produit | Gestion de projet tenue par les IA, droit de regard des personnes, timeline avec captures | Demande du mainteneur, 28 décembre 2026 | Décidé |
| Place des captures | Dans le fichier du projet | Elles suivent la sauvegarde et le partage | Décidé |
| Groupe | Simple rubrique, pas une tâche | Une rubrique n'a ni état ni responsable | Décidé |
| Liste des tâches | Une feuille, comme un tableur | Demande du mainteneur, 28 décembre 2026 | Décidé |
| Couleurs | L'orange seulement pour ce qui attend une personne | L'écran se lit sans chercher | Décidé |
| Animations et sons | Après l'apparence, sur la maquette | Demande du mainteneur, 28 décembre 2026 | Décidé |
| Colonnes personnalisées | Non | Une IA ne saurait pas quoi y écrire ; le modèle reste simple | À confirmer |
| Interface et langage | Rust, egui, comme ArchiBald | Demande du mainteneur | Décidé |
| Partage | PostgreSQL direct, sans serveur | Même code que SQLite, rien à héberger | Décidé |
| Validation par défaut | L'humain sur les tâches principales, l'agent sur les sous-tâches | Sinon les agents attendent sans cesse | Décidé |
| Blocage | Déduit des questions ouvertes | Un statut perdait d'où l'on venait | Décidé |
| Présence | Tenue par le processus MCP | Une IA n'a pas d'horloge | Décidé |
| Code d'ArchiBald | Copié, pas partagé | Ne pas toucher à un dépôt publié | Décidé |
| Décisions données à l'IA | Les cinq dernières | Une seule ne suffisait pas : la précédente était perdue | Décidé |
| Phrases communes | `trackstorm-text` | Une même chose se dit pareil au terminal, à l'IA et dans l'application | Décidé |
| Plan partagé | Un seul texte par projet, lu sur demande | Demande du mainteneur, 29 décembre 2026 | Décidé |
| Connexion à GitHub | GitHub CLI, sur chaque poste | TrackStorm n'a aucun token à garder | Décidé |
| Lanceur de versions | Repris, sans figer un projet sur une version | Les mises à jour se proposent dans la fenêtre ; TrackStorm ouvre plusieurs projets à la fois | Décidé |
