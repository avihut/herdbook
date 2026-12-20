# Herdbook

A nested task list for the [Herdr](https://herdr.dev) desktop app, shared by you and your agents.

> **Early days.** The `herdbook` command works and is tested. A first version of the panel runs in Herdr. Decisions, the history and what is new are still to come. See the [roadmap](docs/roadmap.md).

A herd book is the register of a breed: every animal, and who it descends from. This one keeps tasks and what they descend from, one book for all your projects.

## What it will be

- **A panel beside your agents.** Nest, drag, and do everything from the keyboard.
- **One list per space, one project around them.** It follows the space you are in, and zooms out to the whole project.
- **Your plan beside it.** If the repository has a checklist in `docs/plan.md`, it is a tab of its own. It stays in git, and a key makes a task of a row.
- **Agents use the same list.** They add, finish and ask through a small command. Assigning a task never starts an agent unless it asked for that.
- **Decisions with their evidence.** An agent can ask you something with text, options and screenshots, and gets your answer back.
- **Undo that holds up.** Every change can be taken back by itself, in any order, also after a restart. Undoing yours never removes an agent's.
- **You see what is new.** What agents added stays marked until you have looked at it.

[`docs/mock/index.html`](docs/mock/index.html) is a clickable mock of all of it, with invented data. Download it and open it in a browser. The [design](docs/design.md) explains the choices.

## The panel

It needs the Herdr desktop app and [mise](https://mise.jdx.dev). In a clone of this repo:

```sh
mise run panel:install   # builds the command, and puts the panel in the app
```

Then run "Show or hide tasks" from Herdr's command palette. For a key, bind it to `mod.open:herdbook-toggle` in `~/.config/herdr-app/keys.json`. A button in a mod of your own can run the same command, and `herdbook.hide` closes the panel once what is being typed is saved. In the panel, `?` lists every key. `mise run panel:remove` takes it out again, and your tasks stay.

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
| `list`, `show ID`, `history` | look |
| `add TITLE [--under ID]`, `edit ID TITLE`, `body ID < notes.md` | write |
| `start`, `done`, `reopen` | status |
| `assign ID [NAME]`, `importance ID low\|normal\|high` | who, and how urgent |
| `move ID --under\|--before\|--after ID`, `remove ID` | arrange |
| `plan [ROW]`, `add --plan ROW` | the [plan](docs/design.md#the-plan) in git, and tasks made from it |
| `undo`, `redo`, each with `--run` or `--only N` | take back, bring back |
| `spaces [--add NAME [--under SPACE]]` | spaces and projects |

Everything takes `--json`. The list is an SQLite file, `~/.config/herdr-app/memory/herdbook.db`. Set `HERDBOOK_DIR` to keep it somewhere else.

## Working on it

The repo uses [mise](https://mise.jdx.dev) and [daft](https://github.com/avihut/daft).

```sh
mise run setup      # tools, crates, git hooks
mise run check-all  # everything the hooks and CI check
mise run dev -- list --all   # a development build, on a list of its own
mise run panel:dev           # the same for the panel, in a window of its own
mise run panel:check         # draws every state of the panel in Herdr's checker
```

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), whichever you prefer.
