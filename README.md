# Herdbook

A nested task list for the [Herdr](https://herdr.dev) desktop app, shared by you and your agents.

> **Early days.** The `herdbook` command works and is tested. The panel for Herdr isn't built yet, so there is nothing to install in the app today. See the [roadmap](docs/roadmap.md).

A herd book is the register of a breed: every animal, and who it descends from. This one keeps tasks and what they descend from, one book for all your projects.

## What it will be

- **A panel beside your agents.** Nest, drag, and do everything from the keyboard.
- **One list per space, one project around them.** It follows the space you are in, and zooms out to the whole project.
- **Agents use the same list.** They add, finish and ask through a small command. Assigning a task never starts an agent unless it asked for that.
- **Decisions with their evidence.** An agent can ask you something with text, options and screenshots, and gets your answer back.
- **Undo that holds up.** Every change can be taken back by itself, in any order, also after a restart. Undoing yours never removes an agent's.
- **You see what is new.** What agents added stays marked until you have looked at it.

[`docs/mock/index.html`](docs/mock/index.html) is a clickable mock of all of it, with invented data. Download it and open it in a browser. The [design](docs/design.md) explains the choices.

## The command

It needs [Rust](https://rustup.rs) 1.95 or newer for now:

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
| `undo`, `redo`, each with `--run` or `--only N` | take back, bring back |
| `spaces [--add NAME [--under SPACE]]` | spaces and projects |

Everything takes `--json`. The list is an SQLite file, `~/.config/herdr-app/memory/herdbook.db`. Set `HERDBOOK_DIR` to keep it somewhere else.

## Working on it

The repo uses [mise](https://mise.jdx.dev) and [daft](https://github.com/avihut/daft).

```sh
mise run setup      # tools, crates, git hooks
mise run check-all  # everything the hooks and CI check
mise run dev -- list --all   # a development build, on a list of its own
```

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), whichever you prefer.
