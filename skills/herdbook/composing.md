# Writing what the person reads

For the text of a question or a task: `herdbook ask … --file notes.md`, or `herdbook body k3f < notes.md`. It is Markdown, and it opens in a pane about 60 letters wide.

## The text of a question

1. What has to be decided, and what happens with each answer. The title and the options aren't repeated.
2. What you found out, with where it is from. Say what you don't know.
3. Why you recommend what you recommend, or that you don't.

One screen at most. Write for somebody who comes from other work and hasn't seen yours: no names you made up on the way, no steps you took. Short sentences, and lists only for things that are alike. Tables with more than three columns don't fit.

## If it is about how something looks, show it

Words can't settle that. Give every option a picture:

```sh
herdbook ask "Where does the warning go?" -o "A line under the title" -o "A button in the row" --picture 1=line.png --picture 2=button.png --file notes.md
```

- Draw all options with the same example, so only the difference shows. Use invented names and numbers.
- At the size it will have, and with enough around it to see where it is.
- Make them from the real thing if it runs, and otherwise from a small HTML page and a screenshot of it.
- PNG or JPEG, twice the size it is shown at, so it stays sharp.

The person sees them large and side by side with `c`.

## Markdown

Texts, what an option says after its colon, and notes can have links, lists, `code` and **bold**. The app's font hardly shows bold, so don't rely on it. Titles are plain: there the marks show as they are.

## Pictures and links in a text

- `![What to look at](shot.png)`, on a line of its own. The picture is copied, so the file can go afterwards.
- `[the issue](https://…)`, with words that say what is behind it. Its title and picture show when the pointer rests on it.
- Say so if only the person can open a page.

## Never in it

Passwords and tokens, also inside a link. Logs of more than a few lines: say what they show.
