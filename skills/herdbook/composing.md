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

## If it is about how something moves, let it move

```sh
herdbook ask "How does the panel come in?" -o "Slide" -o "Fade" --picture 1=slide.mp4 --picture 2=fade.mp4 --file notes.md
```

- The panel shows the last picture of each movie. A click opens a page in the browser that plays all options together, once, and can repeat, slow down and go picture by picture.
- MP4, the same size and length for all options. A second of stillness before and after makes it easier to follow.
- The last picture is taken with ffmpeg. If it isn't installed, or another moment says more, give the picture yourself: `--still 1=slide.png`.
- Say in words what differs too. Not everybody opens the movie before answering.

If it has to be tried, such as a menu or a drag, give a page instead of a movie:

```sh
herdbook ask "Which menu?" -o "Beside the button" -o "Below it" --picture 1=beside.html --still 1=beside.png --picture 2=below.html --still 2=below.png
```

- A page needs a picture of itself. Take it in the state that says most.
- Everything has to be in the one file: styles and scripts in it, pictures and fonts as `data:`. It runs in a box that loads and sends nothing, so no CDN, no `fetch`, no `localStorage`, no links to elsewhere.
- All options open side by side, each about 340 to 700 pixels wide. Make it work at any width, in light and dark.

## Things to go through by hand

For what the person should try or check, write lines that they can tick:

```
The test version is on your phone.

## Signing in

- [ ] Signing in takes you to the last page
  Sign out first, then open any link from a mail.
- [ ] The app asks for your face only once
```

- Each says what should happen, so that a tick means "it does". What to do for it goes below, indented by two spaces.
- In the order they are done in, and under headings once there are more than about seven.
- `herdbook show k3f` has what is ticked, as `- [x]`. Don't tick anything for the person.
- Where something went differently, the person writes a note at the check. It is a quote below it: `> **You:** It asked me twice`. Read those before you say that all went well, also at checks that are ticked.
- Answer there: `herdbook note k3f 3 'Fixed, please try it again'` writes yours below the third check. Leave the person's, which goes when they remove it. Don't start any other quote below a check with a bold name and a colon, or it is taken for a note.
- When you correct the text, leave the checks that stay as they are, word for word: their ticks and the person's notes stay then, yours don't. If all of it has to be tried again, add `--untick` to `herdbook body`: that takes the ticks and the notes away.

## Markdown

Texts, what an option says after its colon, and notes can have links, lists, `code` and **bold**. The app's font hardly shows bold, so don't rely on it. Titles are plain: there the marks show as they are.

## Pictures, movies, pages, files and links in a text

- `![What to look at](shot.png)`, on a line of its own. The picture is copied, so the file can go afterwards.
- `![What to look at](steps.mp4)` for a movie, with `{still=steps.png}` right after it if it should be shown by a picture of your own.
- `![What to try](page.html){still=page.png}` for a page. The picture is needed.
- `herdbook attach report.pdf` for any other file. It copies the file and prints the link to put in the text, such as `[report.pdf](…)`. A click shows the copy in its folder. A link to a path that you write yourself does nothing.
- `[the issue](https://…)`, with words that say what is behind it. Its title and picture show when the pointer rests on it.
- Say so if only the person can open a page.

## Never in it

Passwords and tokens, also inside a link. Logs of more than a few lines: say what they show.
