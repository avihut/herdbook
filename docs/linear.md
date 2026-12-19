# Linear, as a provider and as a backend

A follow-up phase. Nothing here is built or tried. The facts are from [Linear's developer documentation](https://linear.app/developers) and its public API schema, read in December 2026.

## Two ways to use it

| | Provider | Backend |
| --- | --- | --- |
| Where the list lives | here, with some tasks linked to issues | in Linear, with a copy here |
| A task you add | stays here until you send it | becomes an issue |
| An agent's small steps | stay here | become sub-issues |
| When both sides changed a field | Linear wins for linked tasks, yours stays in the history | the same |
| Without a network | everything works | everything works, and is sent later |
| Other people and other machines | see the linked issues | see all of it |
| Good for | your own work around a team's issues | a list that is the team's |

**They are the same machinery.** In both, the panel and the command talk to the local database, and a sync moves changes to and from Linear. Waiting for the network on every key is out of the question, so even a backend needs the local copy, a queue of changes to send, and a record of what was last synced. The only real difference is whether a task may exist here without an issue there.

So it is one setting per space, not a second storage engine: **off**, **linked** or **whole**.

## What fits

| Herdbook | Linear | |
| --- | --- | --- |
| title, text | `title`, `description`, both Markdown | fits |
| nesting | `parent` | fits |
| order | `sortOrder`, `subIssueSortOrder` | fits, as numbers between neighbors |
| to do, in progress, done | workflow states, by `type` | every team names its own; Herdbook has no "canceled" |
| high, normal, low | urgent, high, medium, low, none | Herdbook has no "urgent" |
| you | `assignee` | fits |
| an agent in a space | `delegate` | only for agents an admin installed as apps |
| a decision with options | an issue with a comment | loses the number keys and the picture cards there |
| a space | a project, or a label | to be decided |
| history, undo | Linear keeps its own history | undo sends the opposite change; both stay visible there |
| what is new to you, folds | nothing | stay here |

Adding "urgent" and "canceled" to Herdbook would remove the two awkward rows. That is worth deciding before the first sync.

## What a whole space in Linear changes

- **Noise.** Agents create many small steps, and as sub-issues each can notify people. A backend needs a rule such as "steps below the second level stay here", which makes it a provider again at that depth.
- **Mistakes travel.** A slip of the keyboard reaches the team. Changes should wait until Undo disappears from the panel, as messages to agents do.
- **Deleting.** Undoing "add" there means moving an issue to the trash.
- **Agents elsewhere.** This is the best reason to do it. An agent on another machine can't reach the local file, but it can reach Linear.

## The practical parts

- **Getting changes.** Linear's webhooks need a public HTTPS address, which a desktop app doesn't have. The alternative is asking, which Linear discourages but describes: one request for everything that changed since the last one, never one per issue. Once a minute is 60 of the 2,500 requests an hour that a personal key allows. A small relay that receives webhooks would only be worth it if a minute is too slow.
- **Signing in.** A personal API key, kept in the macOS Keychain. OAuth, which Linear supports without a secret in the app (PKCE), if other people are to use it comfortably.
- **Conflicts.** Compare each field with what was last synced. Only a field that changed on both sides is a conflict.
- **The history.** The sync makes its changes as "linear", so it can never be undone by your `undo`.

## To find out first

1. Make, nest, reorder and finish 50 issues through the API in a throwaway team. Does the order come back as sent?
2. What does a polling request cost, with 500 issues in the project?
3. Which changes notify people, and can that be avoided?
4. Does undoing a whole run of changes stay within the limits?

Other task managers could use the same machinery. It will be made general when there is a second one, not before.
