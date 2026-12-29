# Connect an AI

*[Français](connecter-une-ia.md)*

An AI follows a TrackStorm project through the MCP server `trackstorm-mcp`. Three settings, from the most
important to the optional one.

## 1. The server

Create the project first, in the app or with this command, outside any synced folder (OneDrive,
Dropbox):

```
trackstorm-cli --project C:\Projects\relay.trackstorm new "SMTP relay" --prefix SMTP
```

Then, in the MCP configuration of your client (`.mcp.json` at the root of the repository for Claude Code):

```json
{
  "mcpServers": {
    "trackstorm": {
      "command": "C:\\Tools\\trackstorm-mcp.exe",
      "args": ["C:\\Projects\\relay.trackstorm"]
    }
  }
}
```

In the app, **Connect an AI** gives you a ready-made line instead.

- Use the **launcher's** `trackstorm-mcp`, the one in the folder you downloaded: it always starts the right
  version, and its address doesn't change when TrackStorm updates. An AI that is already connected moves to
  the new version in its next session.
- Several projects: add their files to `args`. The AI only sees those.
- Team database: `postgres://user@server/database`. Put the password in the `TRACKSTORM_PGPASSWORD`
  variable, never in a versioned file.
- `--user Lea`: your name, if it differs from your account's.

## 2. The paragraph for `CLAUDE.md` or `AGENTS.md`

The server already gives the AI its instructions. This reminder helps when it forgets them, or when the
client doesn't pass them on:

```markdown
## Tracking

This project is tracked in TrackStorm (MCP server `trackstorm`). Before working: register your session and
claim the task. While working: at each step, tell where you are in one or two sentences that anyone can
understand, with a screenshot as soon as there is something to see, and the next step. At the end: submit
with what you observed, or release the task and say where to pick up. A question that only a person can
settle goes into TrackStorm **and** into the conversation.
```

## 3. Claude Code hooks

An instruction can be forgotten, a hook can't. In `.claude/settings.json`:

```json
{
  "hooks": {
    "SessionStart": [{ "hooks": [{
      "type": "command",
      "command": "C:\\Tools\\trackstorm-mcp.exe",
      "args": ["--hook", "session-start", "C:\\Projects\\relay.trackstorm"]
    }]}],
    "PostToolUse": [{ "hooks": [{
      "type": "command",
      "command": "C:\\Tools\\trackstorm-mcp.exe",
      "args": ["--hook", "post-tool-use", "C:\\Projects\\relay.trackstorm"]
    }]}],
    "Stop": [{ "hooks": [{
      "type": "command",
      "command": "C:\\Tools\\trackstorm-mcp.exe",
      "args": ["--hook", "stop", "C:\\Projects\\relay.trackstorm"]
    }]}]
  }
}
```

- At the start, and after the conversation is summarized, the AI learns which session and which tasks are
  its own, and which ones nobody is on any more.
- While it works, if the AI has told nothing for 15 minutes, it is asked to, after each tool, until it
  reports. This hook runs often: remove it if it slows you down.
- At the end of a turn, if a task in progress doesn't say where to pick up, the AI is reminded **once**.
- If something goes wrong, the hook always lets Claude continue or stop.

## What an AI can't do

Answering a question, approving, sending back, reopening, assigning a task, removing a text or a
screenshot, or changing who approves: these only exist in the app and in `trackstorm-cli`. An AI with a
terminal can technically run `trackstorm-cli`: its instructions forbid it, and the journal keeps the name
given. For a real lock, deny that command in your client's permissions.
