# Changelog

Every change that matters to TrackStorm users, newest first. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and version numbers follow
[Semantic Versioning](https://semver.org/). French version: [CHANGELOG.fr.md](CHANGELOG.fr.md).

## [Unreleased]

## [0.2.0] - 2026-12-30

### Added

- **A project can have a shared plan.** A new "Plan" tab holds one text for everyone: where the project
  goes, the choices made, what is left to decide. An AI stays on its task: it reads the plan, or writes it,
  only when you ask it to. Earlier versions are kept, and you can bring one back. On the command line:
  `plan`.
- **Each task has its Git branch.** If the project has a repository, the table, the board and the task show
  the branch, and the AI is told to work on it. Click it to open it on GitHub, copy its name or change it.
  Without a repository, nothing mentions branches. TrackStorm finds the repository by itself when an AI
  works in it; you can also give it, "Git repository" in the project menu.
- **See where each branch is on GitHub**: pushed or not, and its pull request (draft, open, merged or
  closed). If this computer has no access to GitHub, a small icon next to the branch explains how to connect
  with GitHub CLI, in your browser or with a token. The connection stays on your computer: TrackStorm never
  sees the token.
- **TrackStorm updates from its own window.** When a new version comes out, it offers it at the bottom of the
  menu; you install it in one click and it is used the next time you open TrackStorm. “TrackStorm versions”,
  in the settings, shows the installed ones, lets you go back to an older one and turn off the daily search.
  For this, download the new launcher once, then connect your AI again: the address of `trackstorm-mcp`
  changes one last time.
- **If TrackStorm crashes, it says so the next time it starts.** It shows the log of what happened and can
  open a GitHub page, already filled in, to report it. Nothing is sent on its own: the log stays on your
  computer, without project names or locations, but the message of a crash may quote some. The latest logs
  open from the settings, "Application logs".

### Changed

- Projects get a new format. TrackStorm offers to update yours when you open them, and keeps a copy; older
  versions can then no longer open them.

### Fixed

- If TrackStorm cannot open its window, it says why. It used to close without a word.
- If TrackStorm can no longer save anything, it says so at once. Your actions were lost with nothing to show
  it.

### Security

- On Linux, two components used for screen readers are updated: another program on the computer could make
  TrackStorm use up its memory.

## [0.1.1] - 2026-12-29

### Fixed

- **AIs tell their work while they do it.** They often waited until the end to say everything at once.
  TrackStorm now asks them, when they take a task, for news at the end of each step, and for each
  criterion as soon as it is verified.
- **A click no longer approves the wrong task.** In "Waiting for you", when someone else's answer arrived
  at the moment of the click, the list moved up and the click could land on "Approve" for another task.
  Right after such a change, a click no longer decides anything. With the keyboard, Enter no longer moves
  on to the next task either.
- An agent that adds a detail after submitting its work is still shown as its owner, not as a mere
  contributor.
- An agent can add a criterion without having to justify itself. Its request used to be refused the first
  time.
- An agent that helps on someone else's task is no longer shown as having no task.
- A submitted or finished task no longer says where to resume.
- Creating or opening a new project while another program is using it no longer fails: TrackStorm waits its
  turn.

## [0.1.0] - 2026-12-29

### Added

- **A project that your AI agents keep up to date.** Through the included MCP server, they create the
  tasks, take them, tell what they do at each step with screenshots, ask their questions and submit
  their work with what they observed. "Connect an AI" gives the line to copy for Claude Code or Codex.
- **The table**, used like a spreadsheet: change a cell where it is, group, sort, filter, search, choose
  and resize the columns, unfold the subtasks, select several tasks, move around with the keyboard.
- **The board**: the same tasks in columns. Drag a card to approve it, take it or give it back; only the
  columns where it can go light up.
- **The activity** of the project, day by day, with a mark at your last visit.
- **A timeline for each task**, with the time and the author of everything, and screenshots that open
  full size. Write a message there and the agent reads it.
- **Waiting for you**: the questions, the work to approve and the agents that stopped, for all your
  projects.
- **You have the last word.** You approve main tasks, or send them back and say what is missing. The rule
  can be changed for the whole project. Two agents never take the same task.
- **Quiet sounds and short animations**, which can be reduced or turned off. Light and dark themes.
- **Five languages**: English, French, Italian, German and Spanish.
- **Work as a team** by putting the project in a PostgreSQL database, from the start or later with its whole
  history.
- **A command line** for the same gestures, and for copies and restores of a project.

[Unreleased]: https://github.com/Gretsok/TrackStorm/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/Gretsok/TrackStorm/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/Gretsok/TrackStorm/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/Gretsok/TrackStorm/releases/tag/v0.1.0
