# Connecter une IA

*[English](connect-an-ai.md)*

Une IA suit un projet TrackStorm par le serveur MCP `trackstorm-mcp`. Trois réglages, du plus important
au plus facultatif.

## 1. Le serveur

Créez d'abord le projet, dans l'application ou par cette commande, hors d'un dossier synchronisé
(OneDrive, Dropbox) :

```
trackstorm-cli --project C:\Projets\relais.trackstorm new "Relais SMTP" --prefix SMTP
```

Puis, dans la configuration MCP de votre client (`.mcp.json` à la racine du dépôt pour Claude Code) :

```json
{
  "mcpServers": {
    "trackstorm": {
      "command": "C:\\Outils\\trackstorm-mcp.exe",
      "args": ["C:\\Projets\\relais.trackstorm"]
    }
  }
}
```

Dans l'application, **Connecter une IA** donne à la place une ligne toute prête.

- Prenez le `trackstorm-mcp` du **lanceur**, celui du dossier que vous avez téléchargé : il démarre toujours
  la bonne version, et son adresse ne change pas quand TrackStorm se met à jour. Une IA déjà connectée
  passe à la nouvelle version à sa prochaine session.
- Plusieurs projets : ajoutez leurs fichiers dans `args`. L'IA ne voit que ceux-là.
- Base d'équipe : `postgres://utilisateur@serveur/base`. Mettez le mot de passe dans la variable
  `TRACKSTORM_PGPASSWORD`, jamais dans un fichier versionné.
- `--user Léa` : votre nom, s'il diffère de celui de votre compte.

## 2. Le paragraphe pour `CLAUDE.md` ou `AGENTS.md`

Le serveur donne déjà ses consignes à l'IA. Ce rappel sert quand elle les oublie, ou quand le client ne
les transmet pas :

```markdown
## Suivi

Ce projet est suivi dans TrackStorm (serveur MCP `trackstorm`). Avant de travailler : enregistre ta
session, prends la tâche. Pendant : à chaque étape, raconte où tu en es en une ou deux phrases que
n'importe qui comprend, avec une capture d'écran dès qu'il y a quelque chose à voir, et la prochaine
étape. À la fin : soumets avec ce que tu as observé, ou rends la tâche en disant par où reprendre. Une
question que seule une personne peut trancher se pose dans TrackStorm **et** dans la conversation.
```

## 3. Les *hooks* de Claude Code

Une consigne s'oublie, un *hook* non. Dans `.claude/settings.json` :

```json
{
  "hooks": {
    "SessionStart": [{ "hooks": [{
      "type": "command",
      "command": "C:\\Outils\\trackstorm-mcp.exe",
      "args": ["--hook", "session-start", "C:\\Projets\\relais.trackstorm"]
    }]}],
    "PostToolUse": [{ "hooks": [{
      "type": "command",
      "command": "C:\\Outils\\trackstorm-mcp.exe",
      "args": ["--hook", "post-tool-use", "C:\\Projets\\relais.trackstorm"]
    }]}],
    "Stop": [{ "hooks": [{
      "type": "command",
      "command": "C:\\Outils\\trackstorm-mcp.exe",
      "args": ["--hook", "stop", "C:\\Projets\\relais.trackstorm"]
    }]}]
  }
}
```

- Au démarrage, et après un résumé de la conversation, l'IA apprend quelle session et quelles tâches
  sont les siennes, et lesquelles n'ont plus personne.
- Pendant le travail, si l'IA n'a rien raconté depuis 15 minutes, elle est priée de le faire, après chaque
  outil, jusqu'à son compte rendu. Ce *hook* se lance souvent : retirez-le s'il vous ralentit.
- À la fin d'un tour, si une tâche en cours ne dit pas par où reprendre, l'IA est rappelée **une** fois.
- En cas d'erreur, le *hook* laisse toujours Claude continuer ou s'arrêter.

## Le plan partagé

Une IA reste sur sa tâche : elle ne lit pas le plan du projet toute seule. Demandez-le-lui, avec vos mots
(« lis d'abord le plan du projet dans TrackStorm ») ou avec le bouton **Copier pour une IA** de l'onglet
**Plan**. Elle peut aussi l'écrire, si vous le demandez.

## Les branches et GitHub

Si l'IA travaille dans un dépôt Git, TrackStorm le trouve et donne à chaque tâche sa branche, nommée
d'après elle : `smtp-42-lire-les-reponses`. L'IA la crée et y travaille ; TrackStorm, lui, ne touche jamais
au dépôt. Pour indiquer un autre dépôt, ou n'en suivre aucun : **Dépôt Git**, dans le menu du projet.

Pour voir où en est chaque branche, l'application passe par [GitHub CLI](https://cli.github.com), sur votre
ordinateur. Installez-le, puis lancez une fois :

```
gh auth login
```

Il propose de passer par le navigateur ou de coller un token. Chaque personne le fait chez elle : rien de
cette connexion n'entre dans le projet. Les branches d'un dépôt qui n'est pas sur `github.com` ont leur nom,
mais pas leur état.

## Ce qu'une IA ne peut pas faire

Répondre à une question, valider, renvoyer, rouvrir, confier une tâche, retirer un texte ou une capture,
changer qui valide ou le dépôt du projet : ces gestes n'existent que dans l'application et dans `trackstorm-cli`. Une IA qui a un terminal
peut techniquement lancer `trackstorm-cli` : ses consignes le lui interdisent, et le journal garde le nom
donné. Pour un vrai verrou, refusez cette commande dans les permissions du client.
