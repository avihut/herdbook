# Roadmap

## First version: the side panel

1. **The command.** Tasks, nesting, history, undo and redo, several programs at once. *Done.* Daily backups too, see [Backups](design.md#backups), editing the list as text, see [Editing as text](design.md#editing-as-text), a copy of each list to read, see [As Markdown](design.md#as-markdown), and clearing out files that no text uses, see [Unused files](design.md#unused-files).
2. **The time per action inside Herdr**, before building on it. *Done, see [Storage](design.md#storage).*
3. **The panel.** The outline, dragging, the keyboard, spaces and projects, closed spaces. *Built, and it runs in the app as a pane. Keys and dragging are tested against a stand-in for Herdr and still have to prove themselves by hand. Next: a place in the side panel beside Files and Changes, with a key.*
4. **The plan tab.** A project's checklist from git beside its tasks, read-only, and rows that become tasks. *Built, see [The plan](design.md#the-plan).*
5. **The pane beside it.** Texts with pictures and link previews, decisions and their answers. *Built, see [Decisions and bodies](design.md#decisions-and-bodies).* What waits on you is at the top of the list, and a [skill](../skills/herdbook/SKILL.md) tells agents how to ask. Texts can be written below a title and in the pane, and files can be dropped into them. The history of every change is there too, see [History and undo](design.md#history-and-undo). All of a text is written in Herdr's Markdown editor, with colors.
6. **More to group by.** The list by status, sorted by importance or time, and the statuses waiting on you, landed, parked and dropped. *Built, see [The outline, or by status](design.md#the-outline-or-by-status).* Labels for topics and waiting for another task are built too, see [Labels](design.md#labels) and [Waiting for another task](design.md#waiting-for-another-task).
7. **What is new**, and agents that listen for their tasks. *Both are built, see [What is new](design.md#what-is-new) and [Listening](design.md#listening).*

## Follow-up: Linear

Both ways of using it, described in [Linear](linear.md):

8. **As a provider.** Link a space to a Linear project. Its issues sync both ways, and your own subtasks stay local.
9. **As a backend, optional.** A space can live in Linear completely, so everyone and every machine sees the same list.

The first is a step towards the second. Nothing for it is in the database yet: adding it later is a small migration.

## Later

- The overlay, with a project's spaces side by side, for planning.
- Agents on other computers. Windows there can use the list already, see [Other computers](design.md#other-computers).
