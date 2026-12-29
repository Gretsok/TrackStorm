<h1 align="center">TrackStorm</h1>

<p align="center">
  <strong>Project management run by your AI agents. You keep an eye on it.</strong>
</p>

<p align="center">
  <a href="https://github.com/Gretsok/TrackStorm/releases/latest"><img alt="Latest version" src="https://img.shields.io/github/v/release/Gretsok/TrackStorm?filter=v*&label=version&color=ff6a2b"></a>
  <a href="https://github.com/Gretsok/TrackStorm/actions/workflows/ci.yml"><img alt="Tests" src="https://github.com/Gretsok/TrackStorm/actions/workflows/ci.yml/badge.svg?branch=develop"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-blue"></a>
</p>

<p align="center">
  <a href="#installation">Download</a> ·
  <a href="#getting-started">Getting started</a> ·
  <a href="#connect-an-ai">Connect an AI</a> ·
  <a href="#work-as-a-team">Work as a team</a> ·
  <a href="CHANGELOG.md">What's new</a> ·
  <a href="README.fr.md">Français</a>
</p>

![The table of a bakery website project: tasks sorted by group, with their status, their agent, the latest news, their priority, their progress and their screenshots](docs/images/en/table.png)

You ask several AI agents to work for you. An hour later, who did what? What is stuck? Is it really
done?

TrackStorm is a desktop app where the agents keep the project up to date themselves. They create the
tasks, take them, and tell what they do as they go, with screenshots. You read, comment, answer and
approve.

- **The agents hold the pen.** They report at each step, in plain sentences, on a timeline with the
  time of everything.
- **You have the last word.** An agent submits its work with what it observed. You approve it, or say
  what is missing.
- **Nothing gets lost between two sessions.** When an agent stops, the next one finds the decisions,
  what is left and where to pick up.
- **Your data stays with you.** A file on your computer, or your own PostgreSQL database. No account,
  no telemetry.

Windows, macOS and Linux · English, French, Italian, German and Spanish · free and open source (MIT).

> TrackStorm is young: this is its first version. Projects you create now will open in later versions.

## What you can do

### See the whole project at a glance

The **table** works like a spreadsheet: change a cell where it is, group, sort, filter, search, choose
your columns, select several tasks at once, move around with the arrow keys. The same tasks are also on
a **board**, where you drag a card to approve it or take it, and everything that happened since your last
visit is in the **activity** view.

![The same project on a board, in dark mode, with the screenshots of the tasks](docs/images/en/board.png)

### Share a plan

The **plan** tab holds one text for the whole project: where it goes, the choices made, what is left to
decide. An agent stays on its task and opens the plan only when you ask it to.

![The plan of the project, with its steps, the choices made and what is left to decide](docs/images/en/plan.png)

### Follow the branch of each task

If the project has a Git repository, each task shows its **branch** and, with
[GitHub CLI](https://cli.github.com), where its pull request is. TrackStorm only reads: it never touches the
repository, and your token stays in GitHub CLI.

### Follow what happens on a task

Each task has its **timeline**: progress reports, screenshots, questions, answers, approvals, each with
its time and its author. Write a message there: the agent reads it the next time it talks to
TrackStorm.

![The timeline of a task: the agent submits the home page, with what it observed for each criterion and a screenshot of the phone version](docs/images/en/timeline.png)

### Know what is waiting for you

One place gathers the questions, the work to approve and the agents that stopped, for all your
projects. A sound tells you when something arrives; you can turn it off.

![The "Waiting for you" page: a question with two possible answers, a task to approve, and a task whose agent stopped](docs/images/en/waiting.png)

## How agents and people share the work

| | |
|---|---|
| Status | To do, in progress, to review, done, cancelled. A task is **blocked** when it waits for your answer: nobody has to remember to unblock it. |
| Criteria | What must be true for the task to be done. The agent submits what it observed for **each** of them. TrackStorm shows it as declared by the agent: it has not checked it. |
| Who approves | You, for main tasks; the agents close their own subtasks. A project can choose "me, for all of them" or "the agents themselves". |
| Taking a task | One agent at a time, even if two of them try at the same instant. The others can join as contributors. |
| Stopped agent | TrackStorm knows when an agent has left. Its task can be taken over, with what is left and where to pick up. |
| Only for people | Answering, approving, sending back, reopening, assigning and removing a text do not exist among the tools given to the AI. |

## Installation

Download the **launcher** for your system from the
[latest release](https://github.com/Gretsok/TrackStorm/releases/latest). On first start, it installs
TrackStorm. After that, TrackStorm offers its own updates, and you can go back to an earlier version.

| System | Download |
|---|---|
| Windows 10 and 11 (64-bit) | [TrackStorm-Launcher-windows-x86_64.zip](https://github.com/Gretsok/TrackStorm/releases/latest/download/TrackStorm-Launcher-windows-x86_64.zip) |
| macOS 11 or later (Apple silicon) | [TrackStorm-Launcher-macos-arm64.zip](https://github.com/Gretsok/TrackStorm/releases/latest/download/TrackStorm-Launcher-macos-arm64.zip) |
| Linux (64-bit) | [TrackStorm-Launcher-linux-x86_64.tar.gz](https://github.com/Gretsok/TrackStorm/releases/latest/download/TrackStorm-Launcher-linux-x86_64.tar.gz) |

TrackStorm isn't signed by Apple or Microsoft yet, so the first launch needs one extra step.

- **Windows**: unzip the whole folder where it will stay, then run `trackstorm.exe`. If SmartScreen says
  "Windows protected your PC", click **More info**, then **Run anyway**.
- **macOS**: unzip and move `TrackStorm.app` to Applications. The first time, right-click it and
  choose **Open**. If macOS still refuses, go to **System Settings › Privacy & Security** and click
  **Open Anyway**.
- **Linux**: extract, then run `./trackstorm`. Needs a graphics driver with Vulkan or OpenGL.

Next to `trackstorm` (in `TrackStorm.app/Contents/MacOS` on macOS) are `trackstorm-mcp`, the server your AI
connects to, `trackstorm-cli`, the command line, and `trackstorm-launcher`, which manages the installed
versions (`trackstorm-launcher help`). Keep them together. `SHA256SUMS`, attached to each release, lets you
check what you downloaded; the launcher checks what it installs.

**Did you have 0.1.0 or 0.1.1?** Download the launcher, then connect your AIs again (see below): the
location of `trackstorm-mcp` changes, one last time. Your projects and settings stay where they are.

## Getting started

1. Open TrackStorm, give your project a name and click **Create the project**. Choose an ordinary
   folder, not one synced by OneDrive or Dropbox.
2. Connect your AI (see below).
3. Ask it for something, as usual: "Build the home page, and follow it in TrackStorm." The tasks appear
   in the table as it creates them.
4. When the orange number goes up, open **Waiting for you**: a question, or some work to approve.

Everything is saved as you go. You can also write the tasks yourself: TrackStorm works without AI.

## Connect an AI

In the sidebar, point at your project, click **⋯**, then **Connect an AI**. Copy the line for Claude Code
or Codex and run it in a terminal. It looks like this:

```sh
claude mcp add trackstorm -- "/path/to/trackstorm-mcp" "/path/to/my-project.trackstorm"
```

Any other tool that speaks [MCP](https://modelcontextprotocol.io) can start the same program with the same
file.

The server tells the AI how to follow its work. To make sure it never forgets, the
[detailed guide](docs/connect-an-ai.md) gives a paragraph for `CLAUDE.md` or `AGENTS.md`, and the
Claude Code *hooks* that remind it.

These rules limit the server, not the AI: an agent that also has a terminal could run `trackstorm-cli`. Its
instructions forbid it and the journal keeps the name given, but only the permissions of your AI tool
can really prevent it.

## Work as a team

On your own, a project is a single `.trackstorm` file. To share it, put it in a PostgreSQL database that
everyone can reach.

1. Create an empty database on the server, and an account for each person.
2. One person creates the project in it. The password goes in the `TRACKSTORM_PGPASSWORD` variable:

   ```sh
   trackstorm-cli --project postgres://lea@db.example.com/website new "Company website" --prefix WEB
   ```

   Is the project already in a file? Put it in the database, with its numbers, its history and its
   screenshots:

   ```sh
   trackstorm-cli --project postgres://lea@db.example.com/website restore my-project.trackstorm
   ```

   Then remove the file from the menu and connect your AIs to the database: anything still written to the
   file would no longer reach the team.

3. The same person gives the others their rights: `trackstorm-cli grants malik` prints the statements to
   run on the database.
4. Everyone clicks **+** next to **Projects**, then **Join a team**, and enters the address and their
   password.

The password is never saved, and the connection is encrypted unless the server is on your own computer.
Access is managed with PostgreSQL accounts: anyone who can write in the database can change the project.

## Command line

```sh
trackstorm-cli --project my-project.trackstorm status           # what is waiting for you
trackstorm-cli --project my-project.trackstorm show WEB-42      # a task and its latest events
trackstorm-cli --project my-project.trackstorm answer 3 "Yes"   # answer question 3
trackstorm-cli --project my-project.trackstorm backup copy.trackstorm
```

`trackstorm-cli --help` lists all the commands. Set `TRACKSTORM_PROJECT` to avoid repeating the file.

## Built to be relied on

- **Nothing gets lost.** Each change enters a journal that is never rewritten. You can still remove a
  password or a screenshot written by mistake: it disappears from the file, and the journal says so.
- **Private by design.** TrackStorm only goes online for the database you choose and, once a day, to ask
  GitHub whether there is a new version. It sends nothing about your projects, and you can turn this off in
  **Settings › TrackStorm versions**.
- **Usable by everyone.** Every control has a name for screen readers, nothing relies on color alone, and
  the animations and sounds can be turned down or off. Light and dark themes.
- **Fast.** With 10,000 tasks, the table still keeps up with a 240 Hz screen (measured on a desktop PC).
- **Tested on every change**, on Windows, macOS and Linux, and against a real PostgreSQL server. Written
  in Rust, with no `unsafe` code of its own.

## Build from source

You need [Rust](https://rustup.rs) (stable). On Linux, also install the packages listed in
[CONTRIBUTING.md](CONTRIBUTING.md#compiler).

```sh
git clone https://github.com/Gretsok/TrackStorm.git
cd TrackStorm
cargo run --release -p trackstorm-app
```

To look around with a sample project: `cargo run --release -p trackstorm-app --example demo -- --lang en`.

## Contributing

Bug reports and ideas are welcome in [issues](https://github.com/Gretsok/TrackStorm/issues), in English or
French. To change the code, read [CONTRIBUTING.md](CONTRIBUTING.md) (in French). To report a security
issue, see [SECURITY.md](SECURITY.md).

TrackStorm is a sibling of [ArchiBald](https://github.com/Gretsok/ArchiBald), which helps you settle the
architecture of a project before your AI writes it.

## License

TrackStorm is released under the [MIT license](LICENSE). The bundled font, Inter, is under the SIL Open
Font License 1.1 (see `crates/trackstorm-app/assets/fonts/`).
