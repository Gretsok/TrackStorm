# Journal des modifications

Tout ce qui change pour les utilisateurs de TrackStorm, du plus récent au plus ancien. Le format
suit [Keep a Changelog](https://keepachangelog.com/fr/1.1.0/) et les numéros de version suivent le
[versionnage sémantique](https://semver.org/lang/fr/). Version anglaise :
[CHANGELOG.md](CHANGELOG.md).

## [Non publié]

## [0.2.0] - 2026-12-30

### Ajouts

- **Un projet peut avoir un plan partagé.** Un nouvel onglet « Plan » garde un seul texte pour tout le
  monde : où va le projet, les choix faits, ce qui reste à décider. Une IA reste sur sa tâche : elle ne lit
  le plan, ou ne l'écrit, que si vous le lui demandez. Les versions précédentes sont gardées, et vous pouvez
  en reprendre une. En ligne de commande : `plan`.
- **Chaque tâche a sa branche Git.** Si le projet a un dépôt, le tableau, le Kanban et la fiche montrent la
  branche, et l'IA est priée d'y travailler. Un clic l'ouvre sur GitHub, copie son nom ou le change. Sans
  dépôt, rien ne parle de branches. TrackStorm trouve le dépôt tout seul quand une IA y travaille ; vous
  pouvez aussi le donner, « Dépôt Git » dans le menu du projet.
- **Voyez où en est chaque branche sur GitHub** : envoyée ou non, et sa demande de fusion (en brouillon,
  ouverte, fusionnée ou fermée). Si cet ordinateur n'a pas accès à GitHub, une petite icône à côté de la
  branche explique comment se connecter avec GitHub CLI, par le navigateur ou avec un token. La connexion
  reste sur votre ordinateur : TrackStorm ne voit jamais le token.
- **TrackStorm se met à jour depuis sa fenêtre.** Quand une nouvelle version paraît, il la propose en bas du
  menu ; vous l'installez d'un clic et elle sert à la prochaine ouverture. « Versions de TrackStorm », dans
  les réglages, montre celles qui sont installées, permet de revenir à une ancienne et de couper la
  recherche quotidienne. Il faut pour cela télécharger une fois le nouveau lanceur, puis reconnecter votre
  IA : l'adresse de `trackstorm-mcp` change une dernière fois.
- **Si TrackStorm plante, il le dit au lancement suivant.** Il montre le journal de ce qui s'est passé et
  peut ouvrir une page GitHub déjà remplie pour le signaler. Rien ne part tout seul : le journal reste sur
  votre ordinateur, sans nom ni emplacement de projet, mais le message d'un plantage peut en citer. Les
  derniers journaux s'ouvrent depuis les réglages, « Journaux de l'application ».

### Changements

- Les projets changent de format. TrackStorm propose de mettre à jour les vôtres quand vous les ouvrez, et
  en garde une copie ; les versions plus anciennes ne peuvent ensuite plus les ouvrir.

### Corrections

- Si TrackStorm ne peut pas ouvrir sa fenêtre, il dit pourquoi. Il se fermait sans un mot.
- Si TrackStorm ne peut plus rien enregistrer, il le dit aussitôt. Vos gestes se perdaient sans que rien ne
  le montre.

### Sécurité

- Sous Linux, deux composants qui servent aux lecteurs d'écran sont mis à jour : un autre programme de
  l'ordinateur pouvait épuiser la mémoire de TrackStorm.

## [0.1.1] - 2026-12-29

### Corrections

- **Les IA racontent leur travail pendant qu'elles le font.** Elles attendaient souvent la fin pour tout
  dire d'un coup. TrackStorm leur demande maintenant, au moment où elles prennent une tâche, des
  nouvelles à la fin de chaque étape, et chaque point vérifié dès qu'il l'est.
- **Un clic ne valide plus la mauvaise tâche.** Dans « Ce qui t'attend », quand la réponse de quelqu'un
  d'autre arrivait au moment du clic, la liste remontait et le clic pouvait tomber sur « Valider » d'une
  autre tâche. Juste après un tel changement, un clic ne décide plus rien. Même chose au clavier : la
  touche Entrée ne passe plus d'elle-même à la tâche suivante.
- Un agent qui ajoute une précision après avoir soumis son travail reste affiché comme son responsable,
  et non comme simple contributeur.
- Un agent peut ajouter un point à vérifier sans devoir se justifier. Sa demande était refusée la première
  fois.
- Un agent qui aide sur la tâche d'un autre n'est plus affiché « Sans tâche ».
- Une tâche soumise ou terminée n'indique plus par où continuer.
- Créer ou ouvrir un projet neuf pendant qu'un autre programme s'en sert n'échoue plus : TrackStorm attend
  son tour.

## [0.1.0] - 2026-12-29

### Ajouts

- **Un projet que vos agents IA tiennent à jour.** Par le serveur MCP fourni, ils créent les tâches, les
  prennent, racontent ce qu'ils font à chaque étape avec des captures d'écran, posent leurs questions et
  soumettent leur travail avec ce qu'ils ont observé. « Connecter une IA » donne la ligne à copier pour
  Claude Code ou Codex.
- **Le tableau**, qui s'utilise comme un tableur : on modifie une cellule sur place, on groupe, on trie, on
  filtre, on cherche, on choisit et on élargit ses colonnes, on déplie les sous-tâches, on sélectionne
  plusieurs tâches, on se déplace au clavier.
- **Le Kanban** : les mêmes tâches en colonnes. Glissez une carte pour la valider, la prendre ou la rendre ;
  seules les colonnes où elle peut aller s'éclairent.
- **L'activité** du projet, jour par jour, avec un repère à votre dernière visite.
- **Une timeline par tâche**, avec l'heure et l'auteur de chaque chose, et des captures qui s'ouvrent en
  grand. Écrivez-y un message : l'agent le lit.
- **Ce qui t'attend** : les questions, le travail à valider et les agents arrêtés, pour tous vos projets.
- **Vous avez le dernier mot.** Vous validez les tâches principales, ou vous les renvoyez en disant ce qui
  manque. La règle se change pour tout le projet. Deux agents ne prennent jamais la même tâche.
- **Des sons discrets et des animations courtes**, qui se réduisent ou se coupent. Thèmes clair et sombre.
- **Cinq langues** : français, anglais, italien, allemand et espagnol.
- **Le travail en équipe**, en mettant le projet dans une base PostgreSQL : dès le début, ou plus tard avec
  tout son historique.
- **Une ligne de commande** pour les mêmes gestes, et pour copier ou restaurer un projet.

[Non publié]: https://github.com/Gretsok/TrackStorm/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/Gretsok/TrackStorm/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/Gretsok/TrackStorm/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/Gretsok/TrackStorm/releases/tag/v0.1.0
