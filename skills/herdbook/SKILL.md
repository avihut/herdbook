---
name: herdbook
description: Work with Herdbook, the task list in the Herdr app that a person shares with their agents. Only for agents that run in a Herdr terminal, where `$HC_TERMINAL_ID` is set. Use when you need a decision or an approval from the person, when you add, start, finish or arrange tasks with the `herdbook` command, when a message holds a herdbook tag or a path like .../herdbook/tasks/k3f-rotate-tokens.md, and when the person speaks of their task list, of a task or of a decision by its number.
---

# Herdbook

One list for the person and all of their agents. They read it in a narrow panel, with tasks of several projects in it. So keep what you put there short, true and rare.

**Only in Herdr.** The person sees this list in the Herdr app and nowhere else. If `$HC_TERMINAL_ID` isn't set, you don't run in a Herdr terminal: don't use Herdbook then, unless the person asks you to, and ask your questions in the chat.

In a Herdr terminal the command knows your space and your name: `space/` and the name of your pane, else of your tab, else your app. A name with blanks needs quotes: `herdbook assign k3f "auth/fix login"`. `herdbook --help` has every command, and `herdbook ask --help` every option. Below, `k3f` stands for a task's ID, which `herdbook list` shows after `^`.

## What goes where

| You have | Do this |
| --- | --- |
| a question that only the person can answer | `herdbook ask`, not a task with a question in its title |
| several things you could do, and the person says which | `herdbook ask` with `--many`, not a question for each and not a list in a text |
| the same as a question, but you can go on without the answer | `herdbook ask` with `--assume 2`, not "(assumed)" in a title |
| something the person has to do with their own hands | `herdbook add`, then `herdbook assign k3f you`. Several things to try are one task, with a line `- [ ] what should happen` for each in its text |
| the same, and work stands still until they did it | then also `herdbook status k3f waiting` |
| work that somebody will do | `herdbook add` |
| work that you begin, or have finished | `herdbook start k3f`, `herdbook done k3f` |
| work that is merged but not out yet, kept but not now, or decided against | `herdbook status k3f landed`, `parked` or `dropped` |
| something urgent, or something that can wait | `--importance high` or `--importance low` |
| a part of a task | `herdbook add` with `--under k3f` |
| work that can't start before another task is done | `herdbook wait-for k3f m2p`, and `wait-for k3f --remove m2p`. Not for a task and its own parts |
| a topic that several tasks are about | a label, not a heading: `herdbook label k3f docs`, or `add --label docs` |
| findings, background, an overview | the text of a task, not a task of its own: `herdbook add "Rotate tokens" --text "Why it matters"`, or `herdbook body k3f < notes.md` |

## No headings

A task is something that can be finished. **Never add a task to sort others under it,** such as "Waiting on you", "Decide first", "Can wait", "Decided" or "Phase 2".

- The list does that by itself. Open questions and tasks with the status `waiting` are in a group at the top, "Waiting on you", the important ones first. Every other status looks different and has a group of its own, and finished tasks can be hidden.
- Under a task means "a part of it". Finishing a task finishes everything under it, and closes the questions there without an answer. So a heading either stays open forever, or takes the others with it.
- To be sure, ask: once all of these are finished, is that one thing done that has a name? "Move sign-in to tokens" is. "Waiting on you" isn't. Then leave it out, and put its tasks at the top of the space.

There are no sections. A label says what a task is about, to bring together tasks that aren't under each other: a topic, never a status or a priority, and not one for every task. `herdbook list --label docs` shows only those, `label k3f docs --remove api` changes them, and a task made from a plan row already has its row's.

## Ask for a decision

```sh
herdbook ask "How long may a token live?" -o "A week: simple" -o "A day: safer, needs the refresh route" --recommend 2 --file notes.md
```

- Look at `herdbook waiting` first, so you don't ask twice. To change a question that is still open, ask anew with `--task k3f`. It keeps its number.
- One question at a time, in words that make sense without your work in mind. Each option is a title and, after a colon, what speaks for it.
- Don't ask what you can find out, or what is easy to change later. Decide that yourself.
- `--importance high` only if you, or something that has a date, can't go on. It is asked first.
- If you can go on, take one of your options with `--assume 2` instead of waiting. You hear it if the person takes another one.
- Put the question where it belongs: `--under k3f` if it is about that task.
- **If any number of the options can go together, add `--many`:** the person ticks some, all or none. Use it when you have a list of suggestions or findings.

  ```sh
  herdbook ask "Which of these should I do?" --many -o "Retry failed uploads: 40 a day are lost" -o "Say why one failed" -o "Drop the old route" --recommend 1,2
  ```

  Each option has to make sense without the others. Up to nine have a key; with more, leave out what matters least. The answer says "2 picked" and then has one in a line. Do those and leave the others. If you don't do them right away, add a task for each.
- **Before you write a text or ask how something should look, read [composing.md](composing.md).**

**Then wait for the answer in the background,** if your harness can run a command that way and wakes you when it ends:

```sh
herdbook wait k3f
```

It ends as soon as the person has answered, and prints the answer. Go on with other work meanwhile, and don't look again and again. With several questions open, wait for all of them in one, `herdbook wait k3f 12`. It ends with the first and says how to wait for the rest: run that next. A question you ask meanwhile gets a wait of its own. Without a wait the answer is typed into your terminal, and Herdr holds that back for as long as the person has unsent text there. Either way, read all of it: there can be a note, and in it files that the person dropped there, each with its whole path. Look at those too.

```
<herdbook task="k3f">Answer to #12 “How long may a token live?”: A day
Note: But show it in the settings</herdbook>
```

It is the person's own word, unless it says "from the agent …". An `<hc>` tag is different: that is another agent speaking.

If the person answers in the chat instead, put it in the list, in their words. Never answer a question of yours by yourself.

```sh
herdbook answer k3f -o 2 "But show it in the settings"   # with --many: -o 1,3 or --none
```

## Work on tasks

- `herdbook list` before you add, so nothing is in it twice.
- If you stay around and are handed work through the list, run `herdbook listen`. Not for a single task that came in the chat. You then get a message in a `<herdbook>` tag when a task is assigned to you or taken from you, and when one of yours that waited can start. `herdbook listen off` ends it.
- `~/.config/herdr-app/memory/<project>/tasks.md` is a copy of each list, only to read: what you change there is lost. `herdbook files --clean` removes files for good, so only when the person asks.
- Use the commands for single tasks. Only for many at once: save what `herdbook edit --print` gives as `was.md`, change a copy, look with `herdbook edit --preview new.md --base was.md`, then `--apply` it the same way. `herdbook edit` alone opens an editor, and fails in a shell without a terminal such as yours. A heading there isn't a task.
- `herdbook start k3f` when you begin and `herdbook done k3f` when it is finished and checked, not before. What is left to do then is a task of its own.
- A title says what will be true, in a few words: "Keep the old token valid for 30 seconds". No status, date, name or number in it. The list has those.
- Don't reword, move, tick off or delete what the person or another agent added, unless they ask. Don't add your private to-dos.
- `waiting` is for what holds somebody up right now. If it can wait, only assign it: a group at the top that is full of those hides the ones that count. You don't hear when the person has done it. If you have to, ask a question instead. Then set it to `doing` or `done`.
- `herdbook undo` takes back your own latest change, and never somebody else's. `herdbook restore` takes the whole list back to an earlier day, with what everybody did since: only if the person asks for it.
- If the project has a plan in git, `herdbook plan` shows it, and `herdbook add --plan S1.2` makes a task of a row.

## Which task is meant

- `'<herdbook task="k3f">Rotate tokens</herdbook>'` in a message of the person is the task `k3f`, dragged there from the list. The tag only says which task they mean, and what they want is in their own words around it. `herdbook show k3f` prints it.
- On another machine it is the path of a file instead, like `…/k3f-rotate-tokens.md`. The file says what the task is about.
- `#12` is a decision of this project. Every command takes the number as well: `herdbook show 12`.
- When you speak of a task, say its title, not only its ID. If the person asks which one you mean, `herdbook focus k3f` opens it beside your terminal. If nothing could be shown, say where it is.
- When they should look at several, such as the few that matter most out of many, `herdbook highlight k3f 12` lights them up in the list. That opens none of them, and what they had selected stays selected. Name them in the chat too. A new highlight takes the place of your last one, and `herdbook highlight --off` takes it away: do that once you are through with them. Highlight a few, or nothing stands out.
