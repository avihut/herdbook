# Design

How Herdbook should look and behave, and why. The [mock](mock/index.html) shows all of it. What is built so far is in the [roadmap](roadmap.md).

## The parts

- **`herdbook`**, a command in Rust with SQLite built in. It holds every rule: what finishing means, the history, undo, what agents are told.
- **A mod for Herdr**, in plain JavaScript as Herdr runs it. It draws, handles keys and dragging, and calls the command. The one rule it keeps for itself is where a dragged task lands, because dragging can't wait for a program to start.
- **A second mod for the pane** that shows one task. It is the first one with another view on top, so reading, undo and errors work the same in both.
- **A third one** that shows pictures large.
- **[A skill](../skills/herdbook/SKILL.md)** that teaches agents to use the command. See [Agents](#agents).

A mod can't open a database, and its file functions can't append, lock or rename. So everything goes through the command, which agents use as well.

## Storage

One SQLite file for all projects, `~/.config/herdr-app/memory/herdbook.db`.

**Why not a Markdown file?** It would work for the list alone. With a lock, nothing is lost when several agents write at once, and a list of thousands of tasks is fast enough. What doesn't fit is everything around the list: times, history, what is new, bodies. One change would touch three or four files, and a crash in between would leave them disagreeing. The history alone would pass the 1 MiB a mod can read after some 2,800 changes.

**Why not both?** Two stores mean every feature twice, and a sync between them that can go wrong.

The list can still be edited as text, see [Editing as text](#editing-as-text), and read as text, see [As Markdown](#as-markdown).

The database must not sit in a synced folder such as iCloud.

### As Markdown

So that agents and people can read a list without the command, each project has a copy of it: `memory/<project>/tasks.md`, with what a task says in `memory/<project>/notes/`. It is written after every change. **Edits to it are not picked up,** and its first line says so: the next change writes over them.

- **One format.** `tasks.md` has what `herdbook list` prints, each space under its name. A task with a text or a question has a note, named after its ID, with what `herdbook show` prints.
- **Only what a change touched is written,** and only a file that would read otherwise. So a long list costs little more than a short one.
- **Never an old copy over a newer one.** One command at a time writes, and it reads the list when it is its turn. Each file is written aside and then renamed, so a reader finds all of it.
- **Nobody waits long for a turn.** If another command still has it after a second, say one that was stopped with `ctrl-z`, the change goes through without the copy, says so, and the next one that has its turn writes all of it.
- **A copy that can't be written never fails the change.** The command and the panel say why, as with backups, and the next change writes all of it again.
- **The folder is shared** with Herdr and other tools. Only a file whose first line says it is Herdbook's is ever replaced or removed, and no link is followed. Somebody else's `tasks.md` stays, and the copy goes to `<project>-<id>` instead, which is said once.
- **The folder is named after the project,** with `-` for slashes and colons, and no dot at the start. Where two projects have the same name, or one would be `herdbook`, the later one has its ID after it. A project with another name takes its copy along, and one without tasks has none.
- **Only you can read it,** like the backups.
- `herdbook markdown` writes all of it anew, to repair it, and removes copies of ours that no project has.

### Backups

The first change of a day, whoever makes it, first copies the whole database to `memory/herdbook/backups`, one file per day. The last 14 are kept, in a folder that only you can read. A new version of Herdbook that keeps the list in another way also makes one first, if the day has none. Nothing has to run by itself for it. The copy is made with `VACUUM INTO`, so it is whole while others write, and of two commands at once one makes it while the other waits, a second at most: one that was stopped mustn't hold up the rest. If it can't be made, say on a full disk, or is still being made after that second, the change still goes through, and the command and the panel say why. Once a day it makes one change slower: by 30 ms with 5,000 tasks and 20,000 changes in the history, and by 70 ms with four times that, measured on a busy computer.

`herdbook backups` lists them with how many tasks each has. `herdbook restore 2026-12-29` says what going back would change, and with `--yes` does it, as one change that undo takes back.

- **What goes back:** the tasks, with their titles, texts, statuses, places, plan rows, questions and answers.
- **What stays:** the history, the spaces, the IDs and question numbers already given out, what agents were told, and who [listens](#listening). So no agent hears an old answer again. One whose answer is taken back hears that, as after an undo.
- **Not in them:** the copies of pictures and files that texts name. Those are beside the list, and none is removed while a backup names it, see [Unused files](#unused-files).

**How far it goes.** One action, from starting the program to its answer, on an M-series Mac with every task in one space:

| Tasks | Changes in the history | Add | Finish | Undo | Read the list |
| --- | --- | --- | --- | --- | --- |
| 1,000 | 5,000 | 16 ms | 14 ms | 10 ms | 15 ms |
| 5,000 | 20,000 | 53 ms | 49 ms | 27 ms | 58 ms |
| 20,000 | 80,000 | 263 ms | 205 ms | 103 ms | 257 ms |

These are the middle of 25 runs, measured while the machine was busy with other builds. They are on the high side and due to be repeated. The command loads every task for each action, which is simple and fast enough up to some 5,000. Beyond that, it should load only the project in use.

Called by a mod inside Herdr, an action on a short list takes 20 ms, and the panel shows another program's change after 0.1 to 0.2 seconds. It listens to the list's folder and reads the list again whenever it could have missed something: when it starts to listen, and when Herdr ends or refuses the watch (it allows 64 folders at once). While there is no room it reads every three seconds. Once a minute it reads the list anyway.

On a very busy computer, Herdr can start a command and never say what became of it. After 40 seconds the panel stops waiting for that one, says so, and reads the list, as it may have been done. Without this, everything after it would wait forever.

Herdr also stops a mod that keeps it busy for about a second, which a busy computer makes more likely. Then nothing after that runs, no `catch` and no `finally`, and what waited for it waits forever. So work that waits for no command and no file has 10 seconds. After that the panel goes on with what comes next, and reads the list again. What only reads, such as the plan, the history and the preview of a text, is asked for again after 50 seconds.

## Tasks

| Field | Values | In the list |
| --- | --- | --- |
| Status | to do, in progress, waiting on you, landed, parked, done, dropped | the checkbox: empty, half filled, a dot, a green tick, a pause sign, a tick, a cross |
| Question | options, a recommendation, what its asker went on with, the answer | `?` or a dashed tick in the checkbox |
| Assignee | you, or an agent: a role in a space | a round initial in the space's color |
| Importance | high, normal, low | an arrow, nothing for normal |
| Labels | any words: what it is about | small pills below the title, see [Labels](#labels) |
| Waits for | other tasks that are to be done first | muted, with a sign, see [Waiting for another task](#waiting-for-another-task) |
| Text | Markdown | a page icon and its first line |
| Row of the plan | a link to it, if the task was made from one | the row's ID and first line |
| Created, changed, finished, and by whom | set by Herdbook | in the pane |

- A title is all a task needs.
- **Waiting on you** is a task that can't go on until you say or do something, such as plugging in a phone. Whoever is held up sets it. That a task is assigned to you doesn't mean that somebody waits. A question that nobody has answered counts as waiting by itself.
- **Landed** is merged and not out yet, **parked** is kept but not now, and **dropped** is decided against. Only done and dropped are finished.
- Finishing a task finishes everything under it. Dropping it drops what is still open there. Reopening one reopens its parents. Finishing the last subtask does not finish the parent.
- A question gets no status by hand, because its answer decides that. It can be dropped, and whoever asked hears that it was closed without an answer.
- "Changed" means the title, text, status, assignee, importance, labels, what it waits for, or parent. Reordering doesn't count.
- A task has a short id without digits or vowels. It is never used twice.

## Labels

A label says what a task is about, in any words, such as "docs" or "security". `t` opens a menu at the row with what the project has, ticked where the task has it. It narrows as you type, Enter ticks, and what you typed can be made a new one.

- **Upper and lower case make no second label,** nor do spaces at the ends. A new one is written as the project has it already.
- **One change for undo,** however many were ticked: they are saved when the menu closes. Only what you ticked or unticked is changed, so what an agent added meanwhile stays.
- In the list they are pills on the line below the title, before what else it says. It never wraps: where the room runs out there are as many as fit and a count. A task's page has all of them.
- **A press on one shows only what has it.** The filter bar then says `#docs`, and `Esc`, its cross or the same pill again shows all. Typed words find labels too.
- A task made from a row of the plan has the row's labels, as the file has them at the time. They aren't kept with the task, so they are changed in the plan. `herdbook plan` has them; `herdbook list` and `show` only what was put on the task.
- Labels are for topics. How far a task is and how urgent it is are its status and importance.

## Waiting for another task

A task can't start before another is done. `w` picks the other one, in a menu at the row with a field that finds open tasks by title, number or ID, those nearby first. Several can be picked, and they are saved as one change when the menu closes. `herdbook wait-for` does the same.

- **What holds it up by now is worked out,** from how the others stand. Done, dropped and removed let go. Reopening one, and undo, make it wait again.
- **No circles,** also not through others, and no waiting between a task and its own parts, which it needs already. The command refuses with a reason, and the menu doesn't offer them.
- A move isn't refused for this. A task moved under the one it waits for doesn't wait while it is there, and a longer circle that a move closes stays until one of its waits is taken off.
- **Only the task itself waits,** not what is under it.
- In the list it is muted, with a sign and "waits for …", as a row of the plan is. Its page says what it waits for and what it holds up, each a way there.
- By status it is under "Waiting on another task", unless somebody has given it a status: what is in progress stays there. It isn't "waiting on you", which is a status somebody sets.
- When the last one it waited for is over, the message at the foot says that it can start. The agent that has the task hears it too, if it [listens](#listening).

## Spaces and projects

Herdr has spaces, and no projects. A top-level space and its child spaces are a project here.

- Every space has its own list. The panel opens on the space you are in and follows you to the next one. `.` zooms out to the project, then to everything, and then to the [plan](#the-plan).
- A space's name is what opens it, in the list and at the top. There is no extra icon for that.
- `[` and `]`, or the mouse's side buttons, go back and forward between the spaces, scopes and texts you were at.
- Work that belongs to the whole project lives on the parent space.
- When a space closes, its tasks stay and are dimmed. They can be finished, edited, moved out or deleted, but nothing can be added.

## Other computers

There is one list, on one computer. A window on another one uses it from there: every command runs where the list is, through Herdr. There are no copies to bring together, so two computers never disagree, and undo and the history are the same everywhere. The price is that the list can't be used while its computer is off.

`config.js` in the panel's folder says where that is. `mise run panel:far` writes it from these variables:

| Variable | What it says |
| --- | --- |
| `HERDBOOK_ON` | the computer with the list, as this computer's Herdr calls it |
| `HERDBOOK_BIN` | where the command is on that computer |
| `HERDBOOK_NAMES` | computers that the two call differently, as JSON: `{"linux": "box"}` is called `linux` here and `box` there. `""` is this computer: `{"": "attic"}` if the other one is connected to it as `attic` |

Windows has no shell for this. Run it on another computer with `HERDR_APP_HOME` set to a folder that has an empty `mods` in it, and copy what is in there to `mods` in the app's folder on Windows.

- **A window elsewhere never says which spaces there are.** Each Herdr has its own names for the others, and a space's ID begins with such a name. Told of the same spaces under other names, the list would get them a second time, and close or move those it has. So the panel translates the IDs and only asks. It doesn't send its spaces, and the command refuses them from there.
- A space that only this window has isn't in the list. The panel says so, and the other tabs still work.
- **Another program's change shows after about half a second.** The list's folder can't be watched from elsewhere, so a command waits there for up to 20 seconds and ends with the next change. A panel that is out of sight doesn't ask.
- **Pictures, movies and pages are copied** into this app's folder the first time they are shown, since the app draws nothing from elsewhere. A large one takes a few seconds. They are named after what is in them, so a copy is never out of date.
- **Files go the other way in parts,** when they are dropped or pasted here. Windows starts nothing with more than 32,767 characters, so a long text is sent ahead in the same way.
- **When the other computer can't be reached, the panel says so** and keeps showing what it read last, with the time. What you write meanwhile is kept in this window, marked as not saved yet, and sent when it is back. A title or a text that somebody else has changed by then isn't replaced: yours waits until you decide.
  - What was sent just before the connection was lost may have arrived. The panel looks before it sends it again.
  - It stays kept until the list has it, also when Herdr is closed in between. Every tab has a panel, and only one of them saves at a time, or a task could arrive before the one it belongs below.
  - Other changes, such as moving or finishing a task, need the list. They say that it can't be reached, and change nothing.
- **What an agent points at** shows in this window too, if its terminal is in the tab and the list is open there. It opens by itself only on the computer with the list.

Agents on another computer have no way to the list yet. The command works only where the list is.

## The plan

Many projects keep their plan as a Markdown checklist in git, and tick a row in the commit that does the work. A list outside git can't do that, so the plan stays where it is. Herdbook shows it beside the tasks, in a tab that only projects with a plan have.

- **It is read, never changed or copied.** Every key that would edit a task says so instead.
- **It is the one on the main branch,** read through git, so it doesn't matter which branch a folder is on or whether it has any files checked out. The main branch is the one `origin` names, or else `main` or `master`. What was fetched counts before it is pulled.
- Open rows are listed under their headings. `d` shows the finished ones too, and `o` opens everything a row says.
- **`m` makes a task of a row,** in a space you pick. The task holds a link, and shows the row's text as it is now. The row shows the letter of that space, and `m` again goes to the task. Two agents can't take the same row.
- When a row is finished in the plan it leaves the list, and the strip says what can start because of it. Your own task stays open: closing it is up to you.
- While the tab is open the plan is checked every ten seconds. Watching the repository would be quicker, but Herdr allows only 64 watched folders.

**The format** is what most checklists look like already. Only the checkboxes are needed:

```md
## Sign-in

- [x] S1.1 (P1) **Issue tokens on sign-in.** They last an hour.
- [ ] S1.2 (P1, server) **Rotate tokens on refresh.** Needs S1.1. Keep the old one valid for a moment.
  - [ ] Log the refused ones
```

| In the file | In the tab |
| --- | --- |
| a heading | a group |
| `- [ ]`, `- [x]`, also with `*`, `+` or `1.` | a row, open or finished |
| an indented checkbox | a step under its row |
| the bold text at the start, or else the first sentence | the title. A sentence that is too long ends at its colon, or at a word |
| an ID at the start: capitals, a number and one more part, such as `S1.2` or `AB12-4a` | the row's name in links. Without one, its title is |
| brackets at the start, such as `(P2, docs)` | short words are [labels](#labels), and a longer remark stays in the text |
| `Needs S1.2 and S1.4.` | what the row waits for, as long as that is open |

A row without an ID is found by its title. If that is reworded, a task made from it says that its row isn't in the plan any more.

Not there yet: plans of a project that is on another computer than the list, files in other places than `docs/plan.md`, and other formats. A command that prints such a checklist would cover the last two.

## Agents

- `herdbook plan` prints the open rows, `herdbook plan S1.2` one of them in full, and `herdbook add --plan S1.2` makes it a task.
- An agent changes the list with the same command. Herdr says which agent is in which terminal, so its changes carry its name.
- **An agent's name** is its space, `/`, and the first of these that there is: its pane's name, its tab's name, its app. A tab that nobody named is called by its place, so a name that is only a number doesn't count.
  - Several unnamed panes in one tab share the name of the tab.
  - The name is what a task is assigned to, and who added, asked or changed something. What was written before a rename keeps the old name: give the task to the new one if it is still that agent's. Its `undo` doesn't reach what it did under the old name, and an agent that gets that name later is taken for it. Answers go to the terminal that asked, so a rename doesn't lose them.
- Its changes appear at once and are named, with their own Undo. They never move your selection, and wait while you type or drag.
- **An agent can point at a task.** When you ask which one it means, it runs `herdbook focus ID`, and the task opens beside its terminal: in the list and the pane if they are there, otherwise in a list that opens for it. This is the one time an agent moves your selection. `[` goes back to where you were.
  - Your keyboard stays where it is. While you type or drag in the list, it waits.
  - Your tab never changes. If you are in another one, the task is there when you come back within the hour.
  - The agent hears what became of it, so it can name the task in words if nothing could be shown. Nothing in the list changes, and there is nothing to undo.
- **You find what an agent speaks of.** A decision has its number in the list, in front of its title and as agents say it: "#12". The filter finds a decision by its number and any task by its ID, next to words of the title, its labels and who has it.
- **An agent can highlight tasks**, such as the four it wants you to go over: `herdbook highlight ID...`. A bluish tint fades in behind their rows, without a frame: a frame is what the selected task has. None of them opens, and your selection and your keyboard stay where they are.
  - What hides one of them is opened first: a folded parent, a filter, another tab of the panel. So you see all of them, or as many as fit, and they fade in where you can see it. It waits while you type or drag.
  - They stay until somebody takes them away. The foot of the list says how many there are and who highlighted them, and brings them into view when you click it. "Clear" or `x` ends it, and so does the agent with `herdbook highlight --off`. Then they fade out. One that still waits for you, because you type or look at another tab, is taken back too.
  - Each agent has one highlight. A new one takes its place, and leaves those of others alone.
- **Assigning is a label.** Nothing is sent. An agent that wants to hear about its tasks [listens](#listening).
- `herdbook ask` puts a decision in the list. Asking is opting in to its [answer](#decisions-and-bodies).
- **A skill tells them how.** It is part of the command, so it always fits the version that is installed, and a test reads every example in it as a command. `herdbook skill install` puts it where most agents look, and links it for those with a folder of their own.

### Listening

An agent that is handed work through the list runs `herdbook listen`. `herdbook listen off` ends it, and so does the end of the agent.

- **It hears three things:** a task is assigned to it, a task is taken from it, and one of its own that waited for others can start. When the last is turned back, so that the task waits again, it hears that too. Nothing else is sent, not even when a task of its is finished, dropped or reworded.
- **It is typed as an answer is,** in a tag with the task's ID. What comes within a second of the first change is one message, with a tag for each task, and so is all that one command changes. It says when another agent did it.
- **Nobody hears of what they did themselves.**
- **It stays when its tab or pane is renamed.** Often a tab is named only once its agent is at work. From then on it hears what is assigned to its new name, and also to the old one until another agent has that. The tasks themselves keep the name they were given to.
- What each was last told is kept beside the list, not in it, as for answers. So undo and [backups](#backups) can't make the two disagree: what is taken back is said, and what is taken back within the second never is.
- **Nothing goes to another program.** A message is typed only while the one that asked is in front in its terminal, known by its process and by when that started, and no other agent goes by its name. So nothing is sent once the agent has ended, when another one has started in its terminal, or when two agents are called alike, such as unnamed panes in one tab: a name for the pane helps. While it has something else in front, such as an editor, the message waits.
- **The assign menu has "listening"** beside the names that would get one. It asks as it opens, so the word can come a moment later. `herdbook listen who` lists them, and says why one can't be reached.

### No headings

Agents tend to add tasks as headings, such as "Waiting on you" or "Can wait", and to put the real ones under them. That breaks what nesting means: finishing a task finishes everything under it. What they are after is there already, as a status, an importance or a decision, and the list groups by it. So there are no sections, and the skill says what to use instead. What is left are topics, and those are for [labels](#labels).

## Decisions and bodies

A task's text opens in a pane beside the agent, not in a dialog. The list stays in reach, and the pane follows the selection.

- The open task has a blue bar as its left edge, and the pane has the same bar. The row has no rounded corners there, so bar and row are one shape.
- The pane is split off the terminal, to its right. If that has fewer than 145 columns, or there is none, the text takes the place of the list instead.
- `o` opens and closes it. So does `esc`, in either of the two. The keyboard stays in the list, and keys that are about the list work in the pane as well.
- At the top is where the task is: `■ project / space / task above it`. Below that is its title, in full however long it is, and nowhere else. Both stay while the text scrolls.
  - The project always comes first, in bold and with its color from Herdr's sidebar, no matter which list the task was opened from. A project that is a single space is named once.
  - Project and space open their list with the task selected, and a task above it opens itself. If there are several, or no room, `…` stands for the ones left out.
  - Agents of the same space go by their own name there, since the space has been named: "Asked by builder", not "Asked by auth/builder".
- The pane is called "Task", "Plan" or "Decision #12", after what is in it. A name you give it stays.
- What can be done with it is at the bottom: its status, with a menu of all of them, and "Mark as done" for a task, "Send answer" for a question.

A question is a task, so it can be moved, nested and assigned like any other.

- It has a number, counted per project and never given out twice. `#12` is how you and the agents speak of it.
- Its checkbox shows `?` until it is answered. It can't be ticked off: `space` opens it. Finishing the task above closes it without an answer.
- `1` `2` `3` choose, `⌘↩` sends, `n` goes to the next one. Choosing does nothing until it is sent, one option can be recommended, and none is preselected. There is always a field for a note, or for an answer that isn't on the list. What isn't sent yet is kept when you look at something else.
- **Pick any:** some questions come with a list, such as what to do next, and any part of it can be the answer (`herdbook ask --many`). Then each option has a checkbox, and its number still ticks it. Several can be recommended. "All", "Recommended" and "None" are above them, and `0` is none.
  - Nothing is ticked at first, and what is recommended isn't either: sending it unread would be the agent's answer and not yours. Taking the last tick away is no answer. "None" is one, since you said so.
  - The agent hears how many you picked and then one in a line, with the number of each. No task is made from them by itself.
  - It doesn't go with `--assume`: nobody can go on with a list that hasn't been picked from.
- **Assumed:** an agent that can't wait goes on with one of its options and says which (`herdbook ask --assume 1`). Its checkbox has a dashed tick, and it doesn't count as waiting. You keep the choice or change it, and the agent hears either.
- `herdbook waiting` lists what waits in the project. A button that opens the list can show how many there are.

### Waiting on you

Questions without an answer, and tasks with that status, are in a group at the top of each tab and not where they are kept: an agent is standing still because of them.

- The important ones come first, questions before tasks, and then those that have waited longest. An agent says how important it is when it asks (`--importance high`), and `p` changes it. `n` and `herdbook waiting` have the same order.
- The line under a title says which space and task it belongs to. What is under it comes along. Once it is answered, or has another status, it is back in its place.
- What was assumed stays in its place, since nobody waits for it. So does all that is in a closed space.
- The group sorts itself, so nothing can be moved into it or within it. A row can still be dragged [into a chat](#into-a-chat).
- It folds like a space. In a tab with a single space, the other tasks get a heading, "Tasks". When nothing waits, there is neither.
- The View menu can switch the group off. Then everything stays where it is kept and can be moved, and `n` still goes through what waits.
- An option can have a [picture](#pictures), a [movie](#movies) or a [page](#pages). `c` shows them large, side by side or one at a time. `p` plays the movies or opens the pages, and `1` `2` `3` choose there too.

### How an agent hears of it

- **The answer is typed into the terminal that asked,** as `<herdbook task="k3f">Answer to #12 …</herdbook>`, at once. Herdr itself holds it for three seconds after the last key or click in that terminal, and longer while you have something unsent there. Then the pane says after five seconds what may hold it up.
- The tag is there because the text arrives as if a person had typed it. Herdr marks what one agent tells another with `<hc from="t7">…</hc>` in the same way. A title or a note can't end the tag, so nobody can add a message to it in another's name.
- Undoing it reopens the question and tells the agent. It may have acted on the answer by then: undo can't help that.
- An agent that runs `herdbook wait 12` gets the answer there, and nothing is typed. So nothing can hold it up. The skill tells agents to do this in the background as soon as they have asked.
- **Several at once:** an agent with many open questions needs one program, not one for each: `herdbook wait 12 14 15` ends with the first that is answered or closed.
  - It prints every one that has ended by then. With only the first, a second answer at the same moment would be typed, and then given again by the next wait.
  - It names the rest, with the command that waits for them. One that its asker has been told of before says so, and ends it at once.
  - While it runs, none of them is typed. When it ends, the others can be typed again, unless another wait still has them.
  - One that doesn't exist ends it at once, with nothing taken.
- It is typed only while an agent of that name, or in that space, still runs in the terminal. In a shell, the text would be a command. If nobody is there, the pane says so.
- An agent that is busy with a question of its own hears it as soon as it can. Until then the pane says that it waits.
- What each asker was last told is kept beside the list, not in it. So an undo can't make the list and the agent disagree: the two are compared after every change, and the difference is sent.
- The message says when another agent answered, and not you.

A text may come from an agent that read something it shouldn't trust. So reading it never loads anything: HTML is shown as text, the only images drawn are the copies described below, and only web links open, when clicked.

What an option says and what a note says is Markdown too. A new line in a note stays one. Titles are plain text everywhere.

### Pictures

- A text names a file, as in `![The new page](shot.png)`, and an option gets one with `--picture 2=shot.png`. The command copies it into a folder beside the list, so it is still there when the agent's own file is gone. The app couldn't draw it from anywhere else either.
- PNG and JPEG, up to 10 MB. A file that is missing or is something else is an error, and the agent hears of it at once. What you drop yourself is converted if need be, see [Files](#files).
- A copy is named after what is in it and its size. So the same picture is there only once, and its place is kept while it is read. The panel draws nothing that has another name, and shows any other image as a link.
- A picture is never drawn larger than it is. A click shows it large.

### Movies

- Herdr's mods can't play any. So a task shows a still of the movie, with a button on it that opens a page in the browser. Movies come into a task as pictures do: `![The new page](steps.mp4)`, or `--picture 2=steps.mp4` for an option. MP4 only, since every browser plays it, and up to 100 MB.
- The still is the movie's last picture, which is how a movie leaves off. `ffmpeg` takes it when the movie is copied. Without it, or for another moment, the agent gives one: `{still=last.png}` after it, or `--still 2=last.png`. An agent that gives none hears at once that it has to.
- The page plays the movies of all options side by side, since they are there to be compared. They start together, play once at their real speed, and stop on their last picture. `space` stops and goes on, `R` starts again, `S` plays at a quarter of the speed, and `←` `→` go picture by picture. All of them follow one clock. Nothing plays by itself if the system asks for less motion.
- The page is a file beside the list and loads nothing but the movies and stills there. What an agent wrote is only ever text in it. `herdbook play` plays no movie that the task doesn't name.
- Nobody tells the agent whether you watched it.

### Pages

- For what a movie can't say, such as how a menu feels, an agent can make an HTML page. It comes into a task as a movie does, `![The menu](menu.html)` or `--picture 2=menu.html`, and is shown by a picture that the agent has to give: `{still=menu.png}` or `--still 2=menu.png`. Taking one would mean to run the page before anybody asked for it.
- A click opens a page of ours in the browser, with those of all options side by side, each in a box. "Start again" loads them anew.
- **Why a box:** a page is a program, and an agent that has read something bad may have written it for somebody else. Opened as a file it could send what it finds to anyone.
  - In its box ([sandbox](https://developer.mozilla.org/en-US/docs/Web/HTML/Element/iframe#sandbox)) it runs its scripts but has no address, no storage and no way to the page around it. It can't open windows or files, submit forms or go somewhere else.
  - A [rule](https://developer.mozilla.org/en-US/docs/Web/HTTP/Guides/CSP) keeps it from loading or sending anything. All it needs has to be in the file. Saving a page that asks for more is an error, so that the agent hears it and not you.
  - The page around it has no script at all, and what an agent wrote is only ever text in it.
  - **What is left:** Chrome lets a page make calls (WebRTC) and open connections ahead of time (`preconnect`) in spite of the rule. The calls are taken away before the page starts, but a page made for it can get them back. With either it can tell somebody that it was opened, and what it has in it. It knows nothing else: not your files, not other sites, not the list.
  - This was tried in Chrome, with 17 pages that each look for another way out. Other browsers know the same rules, but nobody has tried them yet.
  - Its copy beside the list is called `….page`. Agents and terminals show where it is, and a click there shouldn't open it outside its box.
- Movies and pages of the same question open separately.

### Files

- **Drop any file** on a task, on a text you are writing, or on the note of an answer. The paperclip beside a field asks for one instead, and `⌘V` takes a picture or files that were copied. An agent that gets the answer gets the whole path of each copy, so it can read them.
- **What can be shown is shown.** Pictures, movies and pages come into the text as above, without the limits that agents have to know about: macOS turns HEIC, WebP, TIFF and the like into something that can be drawn, makes very large pictures smaller, and sets photos upright that were taken with the camera on its side. If a picture isn't all there is, as with a GIF that moves or a drawing, a link to the file itself follows.
- A page needs a picture, and nobody made one. Quick Look takes it, which runs none of the page's scripts. A page that asks for something from outside its file isn't given to it.
- **Everything else is a link** to a copy: `[notes.pdf](….pdf)`. So is a picture that turns out to be none, or a movie nobody can take a still of. 100 MB at most, and no folders.
- **A click shows the copy in its folder** and never opens it. A link can come from an agent as well, and opening a file can mean to run it.
- Only what was dropped is copied, or given to `herdbook attach`. A text that links to some other file on this computer is left as it is.
- **It lands where the cursor is.** Going to get a file from another app takes the keyboard away, and that saves the text. So the place is remembered for ten minutes. If somebody has changed the text since, the file goes to its end.
- **While you write, a copy is one small piece** with its caption, and one press of `⌫` takes it away. The text itself keeps the Markdown, so agents and the command read what they always did. In the editor for [all of a text](#writing-them), a copy is its line of Markdown.
- A copy stays when the text no longer names it, or undo would bring back a link to nothing.

### Unused files

Nothing removes a copy by itself. What no text uses is mostly what was dropped into a text that was then not saved. `herdbook files` says how much is beside the list and what could go, and `herdbook files --clean` removes that.

- **A copy can go only if nothing names it:** not the list or its history, no backup, no unsaved text, no link preview, and no other file in the list's folder. The command looks in all of them for the 16 digits that each copy's name starts with. A database is read by its rows, since a long text is split up in the file.
- **Nor what the panel has kept unsaved.** Texts and answers that were left without saving stay in the app's `shared.json` for as long as you like. It is read too, beside the list's folder and, for a list that is elsewhere, in `~/.config/herdr-app`.
- **What a window on [another computer](#other-computers) has kept can't be seen from here.** A file that was dropped there into a text that stayed unsaved for over a week can go. The text is still there then, with a link to nothing.
- **And only a week after it came.** A text that is being written right now may not be kept anywhere yet. Dropping a file again makes it new again.
- **When in doubt, nothing goes.** If something can't be read, such as a broken backup or a half written `shared.json`, or the folder of the copies is a link, it says so and removes none.
- **Links are not followed** out of the list's folder, but for those that Herdbook reads through itself, such as backups kept on another disk.
- **Nothing else counts.** A file that is named only somewhere else on the computer can go.
- Pictures of link previews stay, as the previews name them.

### Links

- Resting the pointer on a link shows a card: the title, the description and the picture that the page gives for this ([Open Graph](https://ogp.me)), and always the address it really leads to.
- The pages are asked when a text is saved, by the command. Reading a text asks nobody, so a page can't learn that you did. The answer is kept beside the list. A page that said nothing is asked again at the earliest a day later, when a text with its link is saved.
- Only public addresses are asked, at each step of a redirect: a text must not make this computer ask its own network. No cookies or passwords are sent, and a link that has a password in it is left out. Still, the site sees that somebody asked. `HERDBOOK_PREVIEWS=off` ends all of it.
- Herdr doesn't tell a mod that the pointer is on a link inside a text. So paragraphs and lists with links are drawn word by word, and can't be selected with the mouse. Links in tables, quotes, headings and rows of the plan open as well, but have no card.

### Checks

A text can have a list to go through, such as what to try by hand: lines that start with `- [ ]`, also with `*`, `+` or `1.`.

- **The text is the only place they are kept in.** A tick turns `[ ]` into `[x]` there and changes nothing else. So whoever reads the text sees what is ticked, also in the copies as Markdown, and a tick is in the history and can be undone like any change.
- **The command decides what is a check,** and tells the panel on which lines they are. In code, in a quote or without words it isn't one.
- **A tick goes to the check that somebody saw.** The panel sends what it says along with its place. If the text has changed since, that one is ticked wherever it is now. If it is gone, or can't be told from another, none is.
- **Ticks outlive a new text.** When an agent replaces a text, they stay at every check that says the same as before, under the same heading if there are several. That only ever adds ticks, and the agent is told how many. In doubt a check stays open: one too few is noticed, one too many isn't. `--untick` starts them anew. What you write yourself stays as you wrote it.
- **A click ticks it,** on the box or on anything it says. So what it says can't be selected, as with options. The box changes at once, before the command has run.
- **With the keyboard,** `→` on the task's page goes to the first check that is open, `↑` and `↓` move, `space` ticks and `←` leaves. Until then `space` finishes the whole task, as the button at the foot says, and while you are at a check it doesn't say so.
- **How many are ticked,** such as 2/5, is at the task's row, at each heading that has some, and at the foot of the page if there is room. A task with subtasks has the count of those at its row. All ticked doesn't finish the task.
- `herdbook tick k3f 2` ticks the second one, and `--off` opens it again.

What went differently belongs to the check where it did, so each can have a note:

- **"Add a note"** is at the right of a check while the mouse is on it or the keys are at it, and there `↩` does the same. Its room is always kept, or the words would break in another place when it shows. In a narrow panel it is a small pen.
- **A note is in the text,** as a quote below its check that starts with who says it: `> **You:** It asked me twice`. So an agent reads it right where it belongs, and so does everybody else who reads the text. A quote that starts any other way is only a quote.
- **Everybody has one at a check,** you and each agent. Yours has your amber at its left, and a click opens it again. What an agent noted only it can change here. With nothing left in it, a note goes away.
- **Leaving the field saves it,** with a click elsewhere, `⌘↩` or `esc`. That is one change, which undo takes back. Files can be dropped on a check, or attached, and go into its note.
- **Yours outlives a new text,** just as ticks do and at the same checks. An agent's doesn't: it writes the text, and knows.
- **What you wrote isn't lost.** If the panel closes, the note is still there as "Not saved", and a click goes on with it. If the check is gone by then, it is at the end of the text until you throw it away.
- `herdbook note k3f 2 It asked me twice` writes one, and without words removes it.

### Writing them

- **Below the title.** While you type a title there is a line under it, "Add a description". `⇧↩` or a click goes there, `↩` starts a new line, and `⌘↩` saves both, as one change. Left empty, it goes away. A title is quick to type and most tasks need no more, so the text never stands in the way.
- **In the pane.** A text that is long or has pictures would push the list apart. Below its title there is only its first line, and `e` in the pane edits all of it. So does the button there. All of a text is written in Herdr's Markdown editor, which colors what you type and keeps the marks in sight. It is as high as its text, and no higher than the page.
- **A question's text is the asker's.** Its title can be edited, and there is a field for the answer.
- **Files can be dropped** on either, and on the note of an answer. Titles take none.
- **The cursor stays in view.** A field grows with what is in it, and the page or the list scrolls along. The editor can't grow by itself, so its height is worked out from the text. A field never gets higher than the page: from there on it scrolls by itself. Each task still opens at its top.
- **Nothing that was written is lost by accident.** Clicking elsewhere saves it. `esc` goes back to the title, and in the pane it saves. A text without a title gets its first line as one. A long text that couldn't be saved stays in its field.
- Only what you changed is saved, so an agent's newer text isn't replaced when you correct a title. A text that you open and leave isn't written at all, not a byte of it.
- **A newer text isn't written over.** If somebody changed it while you wrote, saving is refused and yours stays in the field. Save again to put yours in its place: one change, which undo takes back. Left any other way, it is kept as a draft, and the task's page offers to go on with it or to throw it away. A field you haven't typed in takes the newer text.

The line under a title, notes and answers keep a plain field, where a copy is one small piece. The editor can't draw one. Editors that hide the marks, as Linear's does, are made for the web, and mods can't show web pages.

## Editing as text

`⇧E`, or the View menu, shows a space's list as a plain checklist, in place of the list. It is also how to paste one in. Where several spaces are listed, it is the space of the selected task.

```md
- [ ] Rotate tokens  ^k3f
  - [x] Find who uses them  ^p2a
- [ ] A line without an ID is a new task
```

- **What can be changed there:** title, status, order and nesting. Descriptions, questions and answers, who, labels and what a task waits for aren't in the text, and stay as they are.
- **What is saved is what you changed,** compared with the text you were given and not with the list as it is when you save. So what an agent added or changed meanwhile isn't removed or turned back. Where both changed the same task, the preview says what happens:
  - a title or a status that was changed meanwhile stays;
  - a task that was moved meanwhile stays where it is. If the task you put one under is gone or moved, it goes to the end of the list;
  - a task you removed stays if it was changed meanwhile. What was added or changed under it moves up;
  - your change to a task that is gone meanwhile is left out.
- **A removed task takes what is under it,** also finished tasks that are hidden and so not in the text. Other hidden ones aren't touched.
- **A tick finishes what is under it,** as everywhere, except what was added or changed there since. Then the task stays open.
- **A question can be dropped, not ticked:** it is answered.
- **Every change is shown at the foot while you type,** and every task that would go is named. Nothing is saved that wasn't shown: if the list has changed since, it is refused and shown anew.
- **One save is one change,** and `⌘Z` takes back all of it.
- **What can't be read** is named by its line, and nothing is saved until it is right.
- **Pasted lists come in many shapes.** A task starts with `-`, `*`, `+`, `•`, `1.` or `1)`, with a box or without one. A line two columns further in is under the one above, and tabs stop every four columns. A heading isn't a task: it is left out, and the preview says so. An ID at the end of a line says which task it is; one that is there twice, or isn't in the text that was given, is an error.
- **Typing isn't lost.** What you type is in a draft beside the list within a second. It stays through `esc`, another space and a restart of the app, until it is saved or thrown away. The drafts are in `herdbook/drafts/` in the list's folder. They aren't Markdown by their names, so nothing takes them for tasks.

The boxes are those of `herdbook list`: `[ ]` to do, `[/]` in progress, `[!]` waiting on you, `[>]` landed, `[|]` parked, `[x]` done, `[-]` dropped, and `[?]` for an open question.

**The command** does the same. `herdbook edit` without an ID opens the list in `$VISUAL` or `$EDITOR` and saves what you changed. It does so only in a terminal: elsewhere it fails at once, so no agent's shell is left in an editor. Without an editor, `--print` gives the text, `--preview FILE --base BASE` says what saving a changed one would do, and `--apply FILE --base BASE` does it. Each takes `--json`.

## History and undo

Made for one case above all: typing into the list by mistake, and noticing only after many changes.

- **A change is stored as what it did,** per task and field, never as a copy of the list. Undoing takes back only that. If somebody changed the same thing since, theirs stays, and the message says so.
- `⌘Z` and `⇧⌘Z` step through your own changes only.
- **A run** is every change with less than 10 seconds between them. From four on, the panel offers "Undo all", and `⌥⌘Z` does the same.
- **The history** (`z`, or the clock) lists every change, also what agents did: who, when and what, newest first, under the days. It is shown as a task's text is, in the pane, or in place of the list where no pane fits. The list beside it is the list as it is now, so it goes back and forth with what you do there.
  - A run of four or more by the same one is one block, which opens, with one button for all of it.
  - A click on a change offers what can be done: undo only that one, or, for yours, everything from there on, which is `⌘Z` that many times. An agent's changes are never part of that. Where nothing is left to take back, it says why.
  - Each day ends with its [backup](#backups), which says what going back would change before it does.
- A new change after an undo ends redo, as everywhere, but what was undone stays in the history and can be brought back.
- A task an agent put under yours moves up when you undo yours. It is never deleted with it.
- `⌘Z` in a terminal belongs to the terminal. The selected task is only blue while the list has the keyboard.

## What is new

- **What an agent adds is new until you have looked at it,** a question too, also one on a task that was there. What you add never is, and nothing that was there when this came: nobody wants 300 dots. Nothing has to guess when you are away.
- A new task has a blue dot. If it isn't listed, because it is folded away, filtered out or in a folded space, the nearest row above it has a ring. By status that is the heading of its group. The dot has a place of its own between a row's arrow and its checkbox, on every level, so nothing moves when it comes or goes, and it fades out.
- "3 new" at the head of the list counts them, in every project. A click says which, who added each, where and when. `u` goes to the next one, across folds, spaces and tabs.
- **Looked at** means clicked, opened, changed, or rested on for about a second with the keyboard in the list. Passing by with an arrow key doesn't count, and neither does being on screen. The dot goes when you move on. A question an agent shows you with `herdbook focus` counts too.
- **It is yours, not history.** `⌘Z` doesn't step through it. `⇧U` marks all as seen, and its message has an Undo of its own.
- **Undoing a run brings back the dots that went out during it,** and within 10 seconds before and after: the keys that made the run may have put them out by accident. The command does this, so it holds however a run is undone.
- The command keeps it beside the list, so it is there after a restart and the same in every tab. Only you can say what you have seen. `herdbook list --json` shows it as `new`, with who and when.

## Dragging

- The whole row is the handle. A press becomes a drag after 5 px.
- A line between rows shows where the task lands, and moving sideways picks its depth. A highlighted row means it will nest inside.
- The label hangs below the pointer, so it never covers the line.
- Resting on something folded opens it, and the edges scroll. Escape cancels.

### Into a chat

- Dropped on a terminal instead, the task is mentioned there: `'<herdbook task="k3f">Rotate tokens</herdbook>'` is typed into the chat, and you go on writing. Nothing is sent, and nothing in the list moves. The title of an open task can be dragged in the same way.
- An agent looks the task up with `herdbook show k3f`, so it gets it as it is by then.
- The quotes are Herdr's. Paths are all it lets a mod drop on a terminal, and only Herdr knows which one the pointer is on. It types a path without asking whether it exists, and quotes what isn't plain. So an apostrophe in the title becomes `’`, or it would arrive as `'\''`. The label at the pointer is Herdr's too, and shows only the end of the tag.
- A terminal on another computer can't get text in this way, because Herdr copies the file there. So while one is in the tab, a file is dragged and its path is typed.
- The file is in `herdbook/tasks/` beside the list. Its name starts with the task's ID and then says which one it is, as in `k3f-rotate-tokens.md`. It holds what `herdbook show` prints, where the task is, and what is under it, as of the moment it was dragged. It says how to get the current state.
- Afterwards the keyboard is in the terminal. What you type next is for the chat, and in the list it would change your tasks.
- A filtered list can't be rearranged, but its tasks can still be dropped on a chat.

## Keyboard

Arrows follow the [W3C tree pattern](https://www.w3.org/WAI/ARIA/apg/patterns/treeview/). `{` and `}` go to the previous and next group: a space, what waits on you, a status in the list by status, a heading of the plan. They land on its first task, or on its heading when it is folded or empty. From inside a group, `{` goes to the top of that one first, and at either end of the list they stay. Everything the mouse can do has a key: `⇥` `⇧⇥` nest, `⌥↑` `⌥↓` move, `m` sends a task to any space, `↩` starts the next one, `e` edits, `⇧E` edits the list as text, `t` labels, `w` waits for another, `s` says that it is in progress, `⇧S` has every status. `?` lists them all. What the keyboard does takes effect at once, without animation.

## The outline, or by status

Two views of the same list. The View menu, which opens below its button in the header (`⇧V`), switches between them, and so does `v`. The panel remembers which one it was, how it was sorted, and the other settings in that menu. The menu shows all of them in either view, and choosing how to sort goes to the list by status.

- **The outline** is arranged by hand, and what a panel starts with.
- **By status** is one flat list in groups: waiting on you, assumed, in progress, to do, waiting on another task, landed, parked, done. What was dropped is with what is done. Only those in use are there, and "To do" always is in a tab with a space of its own, since new tasks go there.
- It lists what can be acted on. A task with others under it comes when those are finished, and of nested tasks in progress only the deepest is there. What was finished along with its parent isn't listed either, nor is what is to do under something parked. What waits on you always is, that of a closed space last. A filter looks at everything.
- The line under a title says where the task belongs, and the time at its end when it was last changed, created or finished. In a narrow panel the time is there only if it is what the list is sorted by.
- **Sorted by importance,** then by what changed last; or by last changed, or by created. Importance carries down: what is under something important comes right after what is important itself, with a paler arrow.
- What is done is sorted by when it was finished, the latest five first, and more when asked. Finishing a task selects the next one, so a list can be gone through with `space`. Parking or dropping one does the same.
- A list that sorts itself can't be arranged by hand, so moving and nesting are off there, and it says so. Dragging a task to another group changes its status. A question leaves its group when it is answered.
- What an agent points at, and a row of the plan that became a task, have to be shown. If such a task isn't listed by status, the panel goes to the outline for it.

## Look

- **All rows are built alike,** in the outline, by status and in the plan: arrow, mark, checkbox, title, buttons, facts. A selected or highlighted row reaches from edge to edge on every level, so its arrow is in it. An arrow is below the checkbox of the task it belongs to, on the line that comes from there.
- **Titles start at the same place,** and so do the names of headings, with or without a mark in front of them (a space's letter, the "?" of "Waiting on you"). What isn't as wide in every row is behind the title or below it.
- **A decision's number is in the title's own line,** as its first word: a small gray tag in the letters of code, so it isn't read as a part of the title, nor as a count. The title's other lines start below it, and a task without a number keeps no place free. Only while such a title is written do its other lines start behind the number, because a field can't flow around it: there, and nowhere else, editing can wrap a title anew. The number of a finished decision isn't struck through, so it can still be read.
- **Facts are at the right edge:** importance, who has it, how much of it is done, and the time last, so that all times are in one column. In a narrow panel they go to the end of the line below, where the row gets shorter by it.
- Nothing that appears on hover may make a line wrap differently, and neither may editing a title. The buttons of a row (edit it, new subtask) fade in where the pointer is, in a place that is always kept for them.
- **Whatever waits, shows it.** Before the first list there are placeholder rows and counts. A change that takes longer than 200 ms turns its checkbox into a spinner. A new task is in the list at once and is saved behind it, so the next one can be typed right away.
- Counts sit on a small surface of their own, so they don't read as part of the name.
- Only the rows in view are drawn. A mod gets little time per frame, and a row costs up to a millisecond on a busy machine.
- Colors, tree lines and the focus border are Herdr's own. Checkboxes are square, because round marks already mean agent status there.

## References

Patterns studied while designing: [Todoist](https://mobbin.com/flows/15afbcfb-de29-43d0-b495-ef9cd216e881) and [Superlist](https://mobbin.com/flows/ac320a7d-6e78-4da2-bba6-685ac9bdbd90) for dragging, [Linear](https://mobbin.com/screens/c61980d9-a5a7-4ccf-aac8-b3ba125e299a) for progress counts, [Asana](https://mobbin.com/screens/bfe4aa10-a69d-4bb4-976a-ca14365c9c59) for the open task beside its pane, [ClickUp](https://mobbin.com/screens/f0c07b50-c41f-4ec1-a545-1a23f9550654) and [Plane](https://mobbin.com/screens/fd01cad3-0ed3-4c0e-9ec7-882a1d3a5c71) for a path that starts at the project, [Productboard](https://mobbin.com/screens/a4aa36d8-9151-4cc1-bec6-704a1bb846ce) for decisions, [Notion](https://mobbin.com/screens/780626a3-20f5-4795-ac3b-bdbaef325210) for the history, and Apple's guidelines for [drag and drop](https://developer.apple.com/design/human-interface-guidelines/drag-and-drop), [outlines](https://developer.apple.com/design/human-interface-guidelines/outline-views) and [undo](https://developer.apple.com/design/human-interface-guidelines/undo-and-redo).
