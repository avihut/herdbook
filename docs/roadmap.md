# Roadmap

## First version: the side panel

1. **The command.** Tasks, nesting, history, undo and redo, several programs at once. *Done.* Still missing: bodies' images, the Markdown copy, editing the list as text, a daily backup.
2. **A test mod.** Keys, dragging and the time per action inside Herdr, before building on them. *Written, in [`spike/`](../spike), not run in the app yet.*
3. **The panel.** The outline, dragging, the keyboard, spaces and projects, closed spaces.
4. **The pane beside it.** Bodies and their editor, decisions and answers, the history.
5. **What is new**, and agents that listen for their tasks.

## Follow-up: Linear

Both ways of using it, described in [Linear](linear.md):

6. **As a provider.** Link a space to a Linear project. Its issues sync both ways, and your own subtasks stay local.
7. **As a backend, optional.** A space can live in Linear completely, so everyone and every machine sees the same list.

The first is a step towards the second. Nothing for it is in the database yet: adding it later is a small migration.

## Later

- The overlay, with a project's spaces side by side, for planning.
- Agents on other machines, if Linear turns out not to be the answer to that.
