<h1 align="center">TrackStorm</h1>

<p align="center">
  <strong>La gestion de projet tenue par vos agents IA. Vous gardez un œil dessus.</strong>
</p>

<p align="center">
  <a href="https://github.com/Gretsok/TrackStorm/releases/latest"><img alt="Dernière version" src="https://img.shields.io/github/v/release/Gretsok/TrackStorm?filter=v*&label=version&color=ff6a2b"></a>
  <a href="https://github.com/Gretsok/TrackStorm/actions/workflows/ci.yml"><img alt="Tests" src="https://github.com/Gretsok/TrackStorm/actions/workflows/ci.yml/badge.svg?branch=develop"></a>
  <a href="LICENSE"><img alt="Licence MIT" src="https://img.shields.io/badge/licence-MIT-blue"></a>
</p>

<p align="center">
  <a href="#installation">Télécharger</a> ·
  <a href="#premiers-pas">Premiers pas</a> ·
  <a href="#connecter-une-ia">Connecter une IA</a> ·
  <a href="#travailler-en-équipe">Travailler en équipe</a> ·
  <a href="CHANGELOG.fr.md">Nouveautés</a> ·
  <a href="README.md">English</a>
</p>

![Le tableau d'un projet de site de boulangerie : les tâches rangées par groupe, avec leur état, leur agent, la dernière nouvelle, leur priorité, leur avancement et leurs captures](docs/images/fr/table.png)

Vous confiez du travail à plusieurs agents IA. Une heure plus tard, qui a fait quoi ? Qu'est-ce qui est
bloqué ? Est-ce vraiment fini ?

TrackStorm est une application de bureau où les agents tiennent eux-mêmes le projet à jour. Ils créent les
tâches, les prennent et racontent ce qu'ils font au fur et à mesure, captures d'écran à l'appui. Vous
lisez, commentez, répondez et validez.

- **Les agents tiennent le crayon.** Ils rendent compte à chaque étape, avec des phrases simples, sur une
  timeline où tout a son heure.
- **Vous avez le dernier mot.** Un agent soumet son travail avec ce qu'il a observé. Vous validez, ou
  vous dites ce qui manque.
- **Rien ne se perd entre deux sessions.** Quand un agent s'arrête, le suivant retrouve les décisions, ce
  qui reste et par où reprendre.
- **Vos données restent chez vous.** Un fichier sur votre ordinateur, ou votre propre base PostgreSQL. Ni
  compte, ni télémétrie.

Windows, macOS et Linux · français, anglais, italien, allemand et espagnol · libre et gratuit (MIT).

> TrackStorm est jeune : c'est sa première version. Les projets créés aujourd'hui s'ouvriront dans les
> versions suivantes.

## Ce qu'on peut faire

### Voir tout le projet d'un coup d'œil

Le **tableau** s'utilise comme un tableur : on modifie une cellule sur place, on groupe, on trie, on
filtre, on cherche, on choisit ses colonnes, on sélectionne plusieurs tâches, on se déplace avec les
flèches. Les mêmes tâches existent aussi en **Kanban**, où l'on glisse une carte pour la valider ou la
prendre, et ce qui est arrivé depuis votre dernière visite est dans **Activité**.

![Le même projet en Kanban, dans le thème sombre, avec les captures des tâches](docs/images/fr/board.png)

### Partager un plan

L'onglet **Plan** garde un seul texte pour tout le projet : où il va, les choix faits, ce qui reste à
décider. Un agent reste sur sa tâche et ne l'ouvre que si vous le lui demandez.

![Le plan du projet, avec ses étapes, les choix faits et ce qui reste à décider](docs/images/fr/plan.png)

### Suivre la branche de chaque tâche

Si le projet a un dépôt Git, chaque tâche montre sa **branche** et, avec
[GitHub CLI](https://cli.github.com), où en est sa demande de fusion. TrackStorm lit seulement : il ne touche
jamais au dépôt, et votre token reste dans GitHub CLI.

### Suivre ce qui se passe sur une tâche

Chaque tâche a sa **timeline** : comptes rendus, captures, questions, réponses, validations, chacun avec
son heure et son auteur. Écrivez-y un message : l'agent le lit à son prochain échange avec TrackStorm.

![La timeline d'une tâche : l'agent soumet la page d'accueil, avec ce qu'il a observé pour chaque critère et une capture de la version téléphone](docs/images/fr/timeline.png)

### Savoir ce qu'on attend de vous

Un seul endroit rassemble les questions, le travail à valider et les agents arrêtés, pour tous vos
projets. Un son prévient quand quelque chose arrive ; il se coupe.

![La page « Ce qui t'attend » : une question avec deux réponses possibles, une tâche à valider, et une tâche dont l'agent s'est arrêté](docs/images/fr/waiting.png)

## Qui fait quoi, entre agents et personnes

| | |
|---|---|
| État | À faire, en cours, à valider, terminée, annulée. Une tâche est **bloquée** quand elle attend votre réponse : personne n'a à penser à la débloquer. |
| Critères | Ce qui doit être vrai pour que la tâche soit finie. L'agent soumet ce qu'il a observé pour **chacun**. TrackStorm l'affiche comme déclaré par l'agent : il ne l'a pas contrôlé. |
| Qui valide | Vous, pour les tâches principales ; les agents clôturent leurs sous-tâches. Un projet peut choisir « moi, pour toutes » ou « les agents eux-mêmes ». |
| Prendre une tâche | Un seul agent à la fois, même si deux essaient au même instant. Les autres peuvent la rejoindre comme contributeurs. |
| Agent arrêté | TrackStorm sait quand un agent est parti. Sa tâche peut être reprise, avec ce qui reste et par où recommencer. |
| Réservé aux personnes | Répondre, valider, renvoyer, rouvrir, confier et retirer un texte n'existent pas parmi les outils donnés à l'IA. |

## Installation

Téléchargez le **lanceur** de votre système depuis la
[dernière version](https://github.com/Gretsok/TrackStorm/releases/latest). Au premier démarrage, il
installe TrackStorm. Ensuite, TrackStorm propose lui-même ses mises à jour, et vous pouvez revenir à une
version précédente.

| Système | Téléchargement |
|---|---|
| Windows 10 et 11 (64 bits) | [TrackStorm-Launcher-windows-x86_64.zip](https://github.com/Gretsok/TrackStorm/releases/latest/download/TrackStorm-Launcher-windows-x86_64.zip) |
| macOS 11 ou plus récent (puce Apple) | [TrackStorm-Launcher-macos-arm64.zip](https://github.com/Gretsok/TrackStorm/releases/latest/download/TrackStorm-Launcher-macos-arm64.zip) |
| Linux (64 bits) | [TrackStorm-Launcher-linux-x86_64.tar.gz](https://github.com/Gretsok/TrackStorm/releases/latest/download/TrackStorm-Launcher-linux-x86_64.tar.gz) |

TrackStorm n'est pas encore signé auprès d'Apple ni de Microsoft : le premier lancement demande un geste
de plus.

- **Windows** : décompressez tout le dossier là où il restera, puis lancez `trackstorm.exe`. Si SmartScreen
  annonce « Windows a protégé votre ordinateur », cliquez sur **Informations complémentaires**, puis
  **Exécuter quand même**.
- **macOS** : décompressez et glissez `TrackStorm.app` dans Applications. La première fois, faites un clic
  droit dessus et choisissez **Ouvrir**. Si macOS refuse encore, allez dans **Réglages Système ›
  Confidentialité et sécurité** et cliquez sur **Ouvrir quand même**.
- **Linux** : décompressez, puis lancez `./trackstorm`. Il faut un pilote graphique avec Vulkan ou OpenGL.

À côté de `trackstorm` (dans `TrackStorm.app/Contents/MacOS` sous macOS) se trouvent `trackstorm-mcp`, le
serveur auquel votre IA se connecte, `trackstorm-cli`, la ligne de commande, et `trackstorm-launcher`, qui
gère les versions installées (`trackstorm-launcher help`). Gardez-les ensemble. Le fichier `SHA256SUMS`,
joint à chaque version, permet de vérifier ce que vous avez téléchargé ; le lanceur vérifie ce qu'il
installe.

**Vous aviez la 0.1.0 ou la 0.1.1 ?** Téléchargez le lanceur, puis reconnectez vos IA (voir plus bas) :
l'emplacement de `trackstorm-mcp` change, une dernière fois. Vos projets et vos réglages restent en place.

## Premiers pas

1. Ouvrez TrackStorm, donnez un nom à votre projet et cliquez sur **Créer le projet**. Choisissez un
   dossier ordinaire, pas un dossier synchronisé par OneDrive ou Dropbox.
2. Connectez votre IA (voir plus bas).
3. Demandez-lui quelque chose, comme d'habitude : « Fais la page d'accueil, et suis-la dans TrackStorm. »
   Les tâches apparaissent dans le tableau à mesure qu'elle les crée.
4. Quand le nombre orange augmente, ouvrez **Ce qui t'attend** : une question, ou un travail à valider.

Tout est enregistré au fur et à mesure. Vous pouvez aussi écrire les tâches vous-même : TrackStorm marche
sans IA.

## Connecter une IA

Dans le menu de gauche, passez la souris sur votre projet, cliquez sur **⋯**, puis sur **Connecter une
IA**. Copiez la ligne prévue pour Claude Code ou Codex et lancez-la dans un terminal. Elle ressemble à :

```sh
claude mcp add trackstorm -- "/chemin/vers/trackstorm-mcp" "/chemin/vers/mon-projet.trackstorm"
```

Tout autre outil qui parle [MCP](https://modelcontextprotocol.io) peut lancer le même programme avec le
même fichier.

Le serveur dit à l'IA comment suivre son travail. Pour qu'elle n'oublie jamais, le
[guide détaillé](docs/connecter-une-ia.md) donne un paragraphe pour `CLAUDE.md` ou `AGENTS.md`, et les
*hooks* de Claude Code qui le lui rappellent.

Ces règles limitent le serveur, pas l'IA : un agent qui a aussi un terminal pourrait lancer
`trackstorm-cli`. Ses consignes le lui interdisent et le journal garde le nom donné, mais seules les
permissions de votre outil d'IA peuvent vraiment l'en empêcher.

## Travailler en équipe

Seul, un projet est un simple fichier `.trackstorm`. Pour le partager, mettez-le dans une base PostgreSQL
que tout le monde peut joindre.

1. Créez une base vide sur le serveur, et un compte par personne.
2. Une personne y crée le projet. Le mot de passe se donne dans la variable `TRACKSTORM_PGPASSWORD` :

   ```sh
   trackstorm-cli --project postgres://lea@db.example.com/site new "Site de l'entreprise" --prefix WEB
   ```

   Le projet existe déjà dans un fichier ? Mettez-le dans la base, avec ses numéros, son historique et ses
   captures :

   ```sh
   trackstorm-cli --project postgres://lea@db.example.com/site restore mon-projet.trackstorm
   ```

   Ensuite, retirez le fichier du menu et reconnectez vos IA à la base : ce qui s'écrirait encore dans le
   fichier n'irait plus à l'équipe.

3. La même personne donne leurs droits aux autres : `trackstorm-cli grants malik` écrit les commandes à
   lancer sur la base.
4. Chacun clique sur **+** à côté de **Projets**, puis sur **Rejoindre une équipe**, et donne l'adresse et
   son mot de passe.

Le mot de passe n'est jamais enregistré, et la connexion est chiffrée sauf si le serveur est sur votre
propre ordinateur. Les accès se gèrent avec les comptes PostgreSQL : qui peut écrire dans la base peut
modifier le projet.

## Ligne de commande

```sh
trackstorm-cli --project mon-projet.trackstorm status           # ce qui vous attend
trackstorm-cli --project mon-projet.trackstorm show WEB-42      # une tâche et ses derniers événements
trackstorm-cli --project mon-projet.trackstorm answer 3 "Oui"   # répondre à la question 3
trackstorm-cli --project mon-projet.trackstorm backup copie.trackstorm
```

`trackstorm-cli --help` liste toutes les commandes. La variable `TRACKSTORM_PROJECT` évite de répéter le
fichier.

## Fait pour durer

- **Rien ne se perd.** Chaque modification entre dans un journal qu'on ne réécrit jamais. Un mot de passe
  ou une capture enregistrés par erreur se retirent quand même : ils disparaissent du fichier, et le
  journal le dit.
- **Discret.** TrackStorm ne va sur Internet que pour la base que vous choisissez et, une fois par jour,
  pour demander à GitHub s'il existe une nouvelle version. Il n'envoie rien de vos projets, et cette
  recherche se coupe dans **Réglages › Versions de TrackStorm**.
- **Pour tout le monde.** Chaque bouton a un nom pour les lecteurs d'écran, rien ne repose sur la couleur
  seule, les animations et les sons se réduisent ou se coupent. Thèmes clair et sombre.
- **Rapide.** Avec 10 000 tâches, le tableau suit encore un écran à 240 Hz (mesuré sur un PC de bureau).
- **Testé à chaque changement**, sous Windows, macOS et Linux, et avec un vrai serveur PostgreSQL. Écrit
  en Rust, sans `unsafe` dans son propre code.

## Compiler depuis les sources

Il faut [Rust](https://rustup.rs) (stable). Sous Linux, installez aussi les paquets listés dans
[CONTRIBUTING.md](CONTRIBUTING.md#compiler).

```sh
git clone https://github.com/Gretsok/TrackStorm.git
cd TrackStorm
cargo run --release -p trackstorm-app
```

Pour se promener dans un projet d'exemple : `cargo run --release -p trackstorm-app --example demo`.

## Contribuer

Les bogues et les idées sont les bienvenus dans les
[issues](https://github.com/Gretsok/TrackStorm/issues), en français ou en anglais. Pour modifier le code,
lisez [CONTRIBUTING.md](CONTRIBUTING.md). Pour signaler une faille, voir [SECURITY.md](SECURITY.md).

TrackStorm est le frère d'[ArchiBald](https://github.com/Gretsok/ArchiBald), qui aide à poser
l'architecture d'un projet avant que l'IA ne l'écrive.

## Licence

TrackStorm est publié sous [licence MIT](LICENSE). La police fournie, Inter, est sous SIL Open Font
License 1.1 (voir `crates/trackstorm-app/assets/fonts/`).
