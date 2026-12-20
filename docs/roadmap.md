# Roadmap

## First version: the side panel

1. **The command.** Tasks, nesting, history, undo and redo, several programs at once. *Done.* Still missing: bodies' images, the Markdown copy, editing the list as text, a daily backup.
2. **The time per action inside Herdr**, before building on it. *Done, see [Storage](design.md#storage).*
3. **The panel.** The outline, dragging, the keyboard, spaces and projects, closed spaces. *Built, and it runs in the app as a pane. Keys and dragging are tested against a stand-in for Herdr and still have to prove themselves by hand. Next: a place in the side panel beside Files and Changes, with a button and a key.* Until step 5, a task's text opens in the panel itself, to read.
4. **The plan tab.** A project's checklist from git beside its tasks, read-only, and rows that become tasks. *Built, see [The plan](design.md#the-plan).*
5. **The pane beside it.** Bodies and their editor, decisions and answers, the history.
6. **What is new**, and agents that listen for their tasks.

## Follow-up: Linear

Both ways of using it, described in [Linear](linear.md):

7. **As a provider.** Link a space to a Linear project. Its issues sync both ways, and your own subtasks stay local.
8. **As a backend, optional.** A space can live in Linear completely, so everyone and every machine sees the same list.

The first is a step towards the second. Nothing for it is in the database yet: adding it later is a small migration.

## Later

- The overlay, with a project's spaces side by side, for planning.
- Agents on other machines, if Linear turns out not to be the answer to that.
