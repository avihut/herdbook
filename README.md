# Herdbook

A nested task list for the [Herdr](https://herdr.dev) desktop app, shared by you and your agents.

> **Early days.** The `herdbook` command works and is tested. A first version of the panel runs in Herdr, with the plan and decisions. See the [roadmap](docs/roadmap.md).

A herd book is the register of a breed: every animal, and who it descends from. This one keeps tasks and what they descend from, one book for all your projects.

## What it will be

- **A panel beside your agents.** Nest, drag, and do everything from the keyboard. Drag a task onto a chat to mention it there.
- **One list per space, one project around them.** It follows the space you are in, and zooms out to the whole project.
- **By hand or by status.** Arrange the outline yourself, or press `v` for a list in groups, sorted by importance or time.
- **Text when that is quicker.** `⇧E` shows a space's list as a plain checklist, to change or to paste one into. What saving does is shown before you save. A task's description is Markdown, written with colors.
- **Your plan beside it.** If the repository has a checklist in `docs/plan.md`, it is a tab of its own. It stays in git, and a key makes a task of a row.
- **Agents use the same list.** They add, finish and ask through a small command. Assigning a task sends nothing, unless the agent asked to hear about its tasks.
- **Decisions with their evidence.** An agent can ask you something with text, options and screenshots, and gets your answer back. Or it goes on with one of them, and you keep or change that later. What waits for you is at the top of the list.
- **Undo that holds up.** Every change can be taken back by itself, in any order, also after a restart. Undoing yours never removes an agent's.
- **You see what is new.** What agents added stays marked until you have looked at it.

[`docs/mock/index.html`](docs/mock/index.html) is a clickable mock of all of it, with invented data. Download it and open it in a browser. The [design](docs/design.md) explains the choices.

## The panel

It needs the Herdr desktop app and [mise](https://mise.jdx.dev). In a clone of this repo:

```sh
mise run panel:install   # builds the command, and puts the panel in the app
```

Then run "Show or hide tasks" from Herdr's command palette. For a key, bind it to `mod.open:herdbook-toggle` in `~/.config/herdr-app/keys.json`. A button in a mod of your own can run the same command, and `herdbook.hide` closes the panel once what is being typed is saved. In the panel, `?` lists every key. `mise run panel:remove` takes it out again, and your tasks stay.

### On more than one computer

The list stays on one computer, and the windows of others can use it. Install Herdbook there and connect the computers in Herdr. Then put the panel on each of the others, and say what Herdr calls the first one and where the command is on it:

```sh
HERDBOOK_ON=den HERDBOOK_BIN=/Users/you/.cargo/bin/herdbook mise run panel:far
```

The list can be used while that computer is on. What else this means, how to install it on Windows, and what to do if two computers call a third one by different names, is in [Other computers](docs/design.md#other-computers).

### Telling your agents

Agents don't know about Herdbook by themselves. A [skill](skills/herdbook/SKILL.md) tells them how to ask you, how to work on tasks, and what doesn't belong in the list:

```sh
herdbook skill install
```

It goes to `~/.agents/skills`, where most agents look, with links for Claude and Antigravity. For an agent with a folder of its own, or for one project, say where: `--in .claude/skills`. After an update of the command, run it again.

An agent opens a skill when it thinks of it. So that it does, add a line to the file it always reads, `AGENTS.md` or `CLAUDE.md`:

```md
When you need a decision from me, ask with `herdbook ask`, not only in the chat.
```

## The command

To install only the command, you need [Rust](https://rustup.rs) 1.95 or newer:

```sh
cargo install --git https://github.com/avihut/herdbook
```

In a Herdr terminal it knows which space it is in, and which agent is asking. Anywhere else, say so with `--space` and `--as`.

```console
$ herdbook spaces --add auth
fcs  auth
$ export HERDBOOK_SPACE=auth
$ herdbook add Rotate tokens on refresh
- [ ] Rotate tokens on refresh  ^nqh
$ herdbook add --under nqh Keep the old one valid for 30 seconds
- [ ] Keep the old one valid for 30 seconds  ^xdv
$ herdbook start xdv
Start “Keep the old one valid for 30 se…”
$ herdbook list
# auth
- [ ] Rotate tokens on refresh  ^nqh
  - [/] Keep the old one valid for 30 seconds  ^xdv
$ herdbook undo --run
Undid 3 changes
```

| | |
| --- | --- |
| `list`, `show ID`, `history [-n N] [--before N]` | look |
| `focus ID` | open a task beside the agent that runs it, when you ask which one it means |
| `highlight ID...`, `highlight --off` | light up some tasks in the list, such as the four that matter most, or take that away |
| `add TITLE [--text TEXT] [--under ID] [--importance high]`, `edit ID TITLE [--text TEXT]`, `body ID < notes.md` | write |
| `attach FILE...` | copy files and print what to write in a text to show them or link to them. [Dropping them](docs/design.md#files) on a task does the same |
| `start`, `done`, `reopen`, `status ID waiting\|landed\|parked\|dropped` | status |
| `ask TITLE -o "OPTION: why" [--many] [--recommend N] [--assume N] [--importance high] [--picture N=FILE] [--still N=FILE]` | put a [decision](docs/design.md#decisions-and-bodies) in the list |
| `waiting`, `answer ID [-o N\|--none] [TEXT]`, `wait ID...` | what waits for an answer, answer it, wait for the first of the answers |
| `assign ID [NAME]`, `importance ID low\|normal\|high` | who, and how urgent |
| `listen`, `listen off`, `listen who` | an agent [hears](docs/design.md#listening) what is assigned to it |
| `label ID NAME... [--remove NAME...]`, `add --label NAME`, `list --label NAME` | [topics](docs/design.md#labels): put them on, take them off, show only one |
| `wait-for ID OTHER... [--remove OTHER...]` | it [can't start](docs/design.md#waiting-for-another-task) before they are done |
| `move ID --under\|--before\|--after ID`, `remove ID` | arrange |
| `edit`, `edit --print`, `edit --preview FILE --base BASE`, `edit --apply FILE --base BASE` | the list of a space [as a checklist](docs/design.md#editing-as-text): in your editor, or from a file |
| `plan [ROW]`, `add --plan ROW` | the [plan](docs/design.md#the-plan) in git, and tasks made from it |
| `undo`, `redo`, each with `--run` or `--only N,...`; `undo --from N`, `redo --to N` | take back, bring back |
| `backups`, `restore DAY [--yes]` | the [daily backups](docs/design.md#backups), and going back to one |
| `markdown` | write the [copy of the lists as Markdown](docs/design.md#as-markdown) anew |
| `files [--clean]` | how much was copied beside the list, and removing what [no text uses](docs/design.md#unused-files) |
| `spaces [--add NAME [--under SPACE]]` | spaces and projects |
| `skill install`, `skill show`, `skill uninstall` | teach your agents |

A question can be named by its number as well, as in `herdbook answer 12 -o 2`. Everything takes `--json`. The list is an SQLite file, `~/.config/herdr-app/memory/herdbook.db`. Set `HERDBOOK_DIR` to keep it somewhere else. Beside it, each project's list is kept [as Markdown](docs/design.md#as-markdown) to read, in `memory/<project>/tasks.md`.

A text can show [pictures](docs/design.md#pictures): `![What it shows](shot.png)`, PNG or JPEG, is copied beside the list. So is a [movie](docs/design.md#movies), `![What it shows](steps.mp4)`, which plays in the browser. Its last picture stands for it in the list, and taking that needs [ffmpeg](https://ffmpeg.org), or `{still=last.png}` after it. An [HTML page](docs/design.md#pages), `![What it shows](page.html){still=page.png}`, opens in a box there that can load nothing. When a text is saved, the pages it [links to](docs/design.md#links) are asked for their title and picture. Set `HERDBOOK_PREVIEWS=off` if nothing should be asked.

## Working on it

The repo uses [mise](https://mise.jdx.dev) and [daft](https://github.com/avihut/daft).

```sh
mise run setup      # tools, crates, git hooks
mise run check-all  # everything the hooks and CI check
mise run dev -- list --all   # a development build, on a list of its own
mise run panel:dev           # the same for the panel, in a pane of its own
mise run panel:check         # draws every state of the panel in Herdr's checker
```

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), whichever you prefer.
