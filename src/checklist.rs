//! A space's list as a plain checklist, to change it or to paste one into.
//!
//! What gets saved is the difference between the text that was given and the
//! text that came back, done to the list as it is by then. So what somebody
//! else added or changed meanwhile isn't removed or turned back.

use crate::book::{Book, Id, Slot, Status, Task};
use crate::diff::Diff;
use crate::ops;
use crate::store::{Result, Space};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fmt::{self, Write as _};
use std::hash::{DefaultHasher, Hash, Hasher};

/// How a task is marked, here and in `list`.
pub fn mark(task: &Task) -> char {
    match task.status {
        _ if task.open_question() && task.assumed.is_some() => '~',
        _ if task.open_question() => '?',
        Status::Todo => ' ',
        Status::Doing => '/',
        Status::Waiting => '!',
        Status::Landed => '>',
        Status::Parked => '|',
        Status::Done => 'x',
        Status::Dropped => '-',
    }
}

/// As `mark`, with both marks of an open question as one.
fn plain(mark: char) -> char {
    if mark == '~' { '?' } else { mark }
}

fn status(mark: char) -> Status {
    match mark {
        '/' => Status::Doing,
        '!' => Status::Waiting,
        '>' => Status::Landed,
        '|' => Status::Parked,
        'x' => Status::Done,
        '-' => Status::Dropped,
        _ => Status::Todo,
    }
}

// ---- the text that is given

/// The list of a space as it is given to be changed. The first line says what
/// it is a text of and when it was given, and is to be kept for saving.
pub fn given(book: &Book, space: &str, hide_done: bool, now: i64) -> String {
    let mut out = format!("<!-- herdbook: space={space} as-of={now} -->\n");
    write_list(
        &mut out,
        book,
        &Slot::Space(space.to_string()),
        0,
        hide_done,
    );
    out
}

/// A given text without that first line.
pub fn body(given: &str) -> &str {
    given.split_once('\n').map_or("", |(_, rest)| rest)
}

fn write_list(out: &mut String, book: &Book, slot: &Slot, depth: usize, hide_done: bool) {
    for id in book.children(slot) {
        let Some(task) = book.get(id) else { continue };
        // What is under a finished task is finished too.
        if hide_done && task.status.finished() {
            continue;
        }
        let (indent, mark) = ("  ".repeat(depth), mark(task));
        let _ = writeln!(
            out,
            "{indent}- [{mark}] {}  ^{id}",
            ops::one_line(&task.title)
        );
        write_list(out, book, &Slot::Task(id.clone()), depth + 1, hide_done);
    }
}

/// The space and the moment in the first line of a text that was given.
pub fn given_for(base: &str) -> Result<(Id, i64)> {
    let first = base.trim_start_matches('\u{feff}').lines().next();
    let found = first.and_then(|line| {
        let line = line.trim().strip_prefix("<!-- herdbook: space=")?;
        let (space, at) = line.strip_suffix("-->")?.trim().split_once(" as-of=")?;
        Some((space.to_string(), at.parse().ok()?))
    });
    found.ok_or_else(|| NOT_GIVEN.into())
}

const NOT_GIVEN: &str = "the base isn't a text Herdbook gave. `herdbook edit --print` gives one";

// ---- reading a text

#[derive(Debug, PartialEq)]
struct Line {
    /// Counted from 1.
    n: usize,
    /// The one it is under, by its place among the lines.
    parent: Option<usize>,
    /// What its box holds, if it has one.
    mark: Option<char>,
    title: String,
    id: Option<Id>,
}

/// Something in a text that can't be read, or can't be done.
#[derive(Debug, Serialize)]
pub struct Bad {
    /// 0 for the text as a whole.
    pub line: usize,
    pub why: String,
}

impl fmt::Display for Bad {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.line {
            0 => write!(f, "{}", self.why),
            n => write!(f, "line {n}: {}", self.why),
        }
    }
}

#[derive(Debug, Default)]
struct Read {
    lines: Vec<Line>,
    bad: Vec<Bad>,
    headings: usize,
}

/// Reads a checklist, in the shapes that pasted ones come in.
fn read(text: &str) -> Read {
    let mut out = Read::default();
    // The lines that the next one can be under, with how far in they are.
    let mut above: Vec<(usize, usize)> = Vec::new();
    for (n, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let n = n + 1;
        let (indent, rest) = indented(line);
        let rest = rest.trim_end();
        if rest.is_empty() || (rest.starts_with("<!--") && rest.ends_with("-->")) {
            continue;
        }
        if heading(rest) {
            out.headings += 1;
            continue;
        }
        let mut bad = |why: String| out.bad.push(Bad { line: n, why });
        let Some(rest) = bullet(rest) else {
            bad("it isn't a task. Start it with “- ”, or take it out".into());
            continue;
        };
        let (mark, rest) = boxed(rest);
        let mark = mark.map(|m| if m == 'X' { 'x' } else { plain(m) });
        if let Some(m) = mark.filter(|&m| !" /!>|x-?".contains(m)) {
            bad(format!(
                "[{m}] is no mark. There are [ ], [/], [!], [>], [|], [x] and [-]"
            ));
        }
        let (title, id) = split_id(rest);
        let title = ops::one_line(title);
        if title.is_empty() {
            bad("a task needs a title".into());
        }
        // A part of a task is set in by two columns or more.
        while above.last().is_some_and(|&(at, _)| indent < at + 2) {
            above.pop();
        }
        let parent = above.last().map(|&(_, i)| i);
        above.push((indent, out.lines.len()));
        out.lines.push(Line {
            n,
            parent,
            mark,
            title,
            id: id.map(str::to_string),
        });
    }
    out
}

/// How far in a line starts, with tabs to the next 4th column.
fn indented(line: &str) -> (usize, &str) {
    let mut at = 0;
    for (i, c) in line.char_indices() {
        match c {
            '\t' => at = at / 4 * 4 + 4,
            c if c.is_whitespace() => at += 1,
            _ => return (at, &line[i..]),
        }
    }
    (at, "")
}

fn heading(text: &str) -> bool {
    let rest = text.trim_start_matches('#');
    (1..=6).contains(&(text.len() - rest.len()))
        && (rest.is_empty() || rest.starts_with(char::is_whitespace))
}

/// What follows `-`, `*`, `+`, `•`, `1.` or `1)`.
fn bullet(text: &str) -> Option<&str> {
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = match digits {
        0 => text.strip_prefix(['-', '*', '+', '•'])?,
        1..=9 => text[digits..].strip_prefix(['.', ')'])?,
        _ => return None,
    };
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim_start())
}

/// The box at the start, if there is one: what it holds, and what follows.
fn boxed(text: &str) -> (Option<char>, &str) {
    let found = text.strip_prefix('[').and_then(|inside| {
        let (held, rest) = inside.split_once(']')?;
        let held = match held.trim() {
            "" => ' ',
            one if one.chars().count() == 1 && one == held => one.chars().next()?,
            _ => return None,
        };
        // `[a](url)` is a link and no box.
        (rest.is_empty() || rest.starts_with(char::is_whitespace)).then_some((held, rest))
    });
    match found {
        Some((held, rest)) => (Some(held), rest.trim_start()),
        None => (None, text),
    }
}

/// Takes the `^id` off the end. Anything there that looks like one counts, so
/// that a mistyped ID is told and doesn't make a new task of the old one.
fn split_id(text: &str) -> (&str, Option<&str>) {
    let last = text.split_whitespace().next_back().unwrap_or_default();
    let id = last.strip_prefix('^').filter(|id| {
        id.len() >= 3
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    });
    match id {
        Some(id) => (text.trim_end().trim_end_matches(last).trim_end(), Some(id)),
        None => (text, None),
    }
}

// ---- saving a text

/// A text that came back, and the one that was given.
pub struct Saved<'a> {
    pub base: &'a str,
    pub text: &'a str,
    pub by: &'a str,
    pub now: i64,
}

/// One thing that saving does.
#[derive(Debug, Serialize)]
pub struct Change {
    pub kind: &'static str,
    /// None for a task that is new.
    pub id: Option<Id>,
    pub what: String,
}

/// What saving a text does, or why it can't be saved.
#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub summary: String,
    /// Every one, what is removed first.
    pub changes: Vec<Change>,
    /// What was left as it is, and why.
    pub notes: Vec<String>,
    pub errors: Vec<Bad>,
    /// Finished tasks that aren't in the text.
    pub hidden: usize,
    /// Different whenever any of the above is.
    pub stamp: String,
}

impl Report {
    pub fn words(&self) -> String {
        let mut out = String::new();
        for bad in &self.errors {
            let _ = writeln!(out, "{bad}");
        }
        if self.errors.is_empty() {
            let _ = writeln!(out, "{}", self.summary);
            for change in &self.changes {
                let _ = writeln!(out, "  {}: {}", change.kind, change.what);
            }
        }
        for note in &self.notes {
            let _ = writeln!(out, "{note}");
        }
        if self.hidden > 0 && self.errors.is_empty() {
            let _ = writeln!(
                out,
                "Finished tasks that aren't in the text stay as they are: {}",
                self.hidden
            );
        }
        out
    }

    fn stamped(mut self) -> Self {
        let mut hasher = DefaultHasher::new();
        for change in &self.changes {
            (change.kind, &change.id, &change.what).hash(&mut hasher);
        }
        for bad in &self.errors {
            (bad.line, &bad.why).hash(&mut hasher);
        }
        self.notes.hash(&mut hasher);
        self.stamp = format!("{:016x}", hasher.finish());
        self
    }
}

/// Does to `book` what was changed between the two texts, and says what that
/// came to. With errors, `book` is left as it was. `fresh` gives the IDs of new
/// tasks.
pub fn apply(
    book: &mut Book,
    spaces: &[Space],
    saved: &Saved,
    mut fresh: impl FnMut() -> Result<Id>,
) -> Result<Report> {
    let (space, as_of) = given_for(saved.base)?;
    if !spaces.iter().any(|s| s.id == space) {
        return Err("the space this text was of is gone".into());
    }
    let base = read(saved.base);
    let text = read(saved.text);
    let mut was: HashMap<&str, &Line> = HashMap::new();
    for line in &base.lines {
        let (Some(id), Some(_)) = (&line.id, line.mark) else {
            return Err(NOT_GIVEN.into());
        };
        was.insert(id, line);
    }
    if !base.bad.is_empty() {
        return Err(NOT_GIVEN.into());
    }
    let had = |line: &Line| line.id.as_deref().and_then(|id| was.get(id).copied());
    // The mark of each line, where it says something new.
    let news: Vec<Option<char>> = (text.lines.iter())
        .map(|line| {
            let before = had(line).and_then(|l| l.mark).unwrap_or(' ');
            line.mark.filter(|&m| m != before)
        })
        .collect();

    let mut bad = text.bad;
    let mut first: HashMap<&str, usize> = HashMap::new();
    // The line that ticks off what each line is part of.
    let mut ticked: Vec<Option<usize>> = Vec::with_capacity(text.lines.len());
    for (i, line) in text.lines.iter().enumerate() {
        let above = line.parent.and_then(|p| match news[p] {
            Some(m) if status(m).finished() => Some(text.lines[p].n),
            _ => ticked[p],
        });
        ticked.push(above);
        let (mut no, before) = (Vec::new(), had(line));
        if let Some(id) = line.id.as_deref() {
            match first.get(id) {
                Some(other) => no.push(format!(
                    "^{id} is on line {other} too. Take it off one of them to make a new task"
                )),
                None => {
                    first.insert(id, line.n);
                    if before.is_none() {
                        no.push(unknown(book, spaces, &space, id));
                    }
                }
            }
        }
        if news[i] == Some('?') {
            no.push("only a question shows as [?]. `herdbook ask` asks one".into());
        }
        let open = match news[i] {
            Some(m) => !status(m).finished(),
            None => line.id.is_none(),
        };
        if let (true, Some(n)) = (open, above) {
            no.push(format!(
                "it is open, under what line {n} ticks off. Tick it too, or leave that one as it was"
            ));
        }
        if let (Some(id), Some(before), Some('x' | '/' | '!' | '>' | '|')) =
            (&line.id, before, news[i])
            && before.mark == Some('?')
            && book.get(id).is_some_and(Task::open_question)
        {
            no.push(format!(
                "{} is a question: [-] drops it, and only an answer finishes it",
                ops::quoted(&before.title)
            ));
        }
        bad.extend(no.into_iter().map(|why| Bad { line: line.n, why }));
    }
    if bad.is_empty() && text.lines.is_empty() && !base.lines.is_empty() {
        let why = "there is no task in it. To remove them all, remove them in the list";
        bad.push(Bad {
            line: 0,
            why: why.into(),
        });
    }
    if !bad.is_empty() {
        bad.sort_by_key(|b| b.line);
        let report = Report {
            errors: bad,
            ..Report::default()
        };
        return Ok(report.stamped());
    }

    let ids = (text.lines.iter())
        .map(|line| line.id.clone().map_or_else(&mut fresh, Ok))
        .collect::<Result<Vec<_>>>()?;
    let base_ids: Vec<Id> = base.lines.iter().filter_map(|l| l.id.clone()).collect();
    let before = tree(&space, &base.lines, &base_ids, saved)?;
    let after = tree(&space, &text.lines, &ids, saved)?;

    let theirs = book.clone();
    let mut work = book.clone();
    let mut notes = Vec::new();
    // Whether a task of the text is still where it can be changed.
    let here = |id: &str| theirs.space(id) == Some(&space);
    let line_of: HashMap<&str, usize> = ids.iter().map(String::as_str).zip(0..).collect();

    // ---- what is new, and what was moved
    let diff = Diff::between(&before, &after);
    let [added, _, moved, _] = diff.parts();
    let moved: HashSet<Id> = moved.into_iter().cloned().collect();
    let mut placed: Vec<Id> = added.into_iter().cloned().collect();
    for id in ids.iter().filter(|id| moved.contains(*id) && here(id)) {
        if theirs.slot(id) == before.slot(id) {
            placed.push(id.clone());
        } else if theirs.slot(id) != after.slot(id) {
            let name = ops::name(&theirs, id);
            notes.push(format!("{name} was moved meanwhile, and stays there"));
        }
    }
    let wanted: HashSet<&str> = placed.iter().map(String::as_str).collect();
    diff.only_places(|id| wanted.contains(id))
        .apply(&mut work, false);
    for id in &placed {
        let Some(Slot::Task(parent)) = after.slot(id) else {
            continue;
        };
        if work.slot(id) == after.slot(id) && work.space(id) == Some(&space) {
            continue;
        }
        let how = match work.get(parent) {
            Some(_) => "moved",
            None => "removed",
        };
        work.detach(id);
        work.attach(id, Slot::Space(space.clone()), usize::MAX);
        notes.push(format!(
            "{} is at the end of the list, as {} was {how} meanwhile",
            ops::name(&after, id),
            ops::name(&after, parent)
        ));
    }
    // Something still to do under a finished task means it isn't finished.
    for id in &placed {
        let finished = match news[line_of[id.as_str()]] {
            Some(m) => status(m).finished(),
            None => theirs.get(id).is_some_and(|t| t.status.finished()),
        };
        if !finished && let Some(Slot::Task(parent)) = work.slot(id) {
            let parent = parent.clone();
            ops::reopen(&mut work, &parent);
        }
    }

    // ---- new names
    for (i, line) in text.lines.iter().enumerate() {
        let Some(before) = had(line) else { continue };
        let id = &ids[i];
        if !here(id) {
            if line.title != before.title || news[i].is_some() || moved.contains(id) {
                let how = match theirs.space(id) {
                    Some(other) => format!("is in “{}” now", space_name(spaces, other)),
                    None => "was removed meanwhile".into(),
                };
                let name = ops::quoted(&before.title);
                notes.push(format!("{name} {how}, so your change to it is left out"));
            }
            continue;
        }
        if line.title == before.title {
            continue;
        }
        let is = theirs
            .get(id)
            .map_or(String::new(), |t| ops::one_line(&t.title));
        if is == before.title {
            ops::task(&mut work, id)?.title.clone_from(&line.title);
        } else if is != line.title {
            let name = ops::name(&theirs, id);
            notes.push(format!("{name} was renamed meanwhile, and keeps that name"));
        }
    }

    // ---- what was taken out
    let shown: HashSet<&str> = base_ids.iter().map(String::as_str).collect();
    let mut gone: HashSet<Id> = HashSet::new();
    for id in &base_ids {
        if line_of.contains_key(id.as_str()) || !here(id) {
            continue;
        }
        if theirs.get(id).is_some_and(|t| t.changed > as_of) {
            let name = ops::name(&theirs, id);
            notes.push(format!("{name} was changed meanwhile, so it stays"));
        } else {
            gone.insert(id.clone());
        }
    }
    // What is finished and not in the text goes with what it is part of. What
    // was added since moves up.
    let mut unseen: HashSet<Id> = HashSet::new();
    for id in theirs.walk() {
        let (Some(Slot::Task(parent)), Some(task)) = (theirs.slot(&id), theirs.get(&id)) else {
            continue;
        };
        if !gone.contains(parent)
            || shown.contains(id.as_str())
            || line_of.contains_key(id.as_str())
        {
            continue;
        }
        if task.status.finished() && task.changed <= as_of {
            gone.insert(id.clone());
            unseen.insert(id);
        } else {
            notes.push(format!(
                "{} was added or changed under {} meanwhile, so it moves up",
                ops::name(&theirs, &id),
                ops::name(&theirs, parent)
            ));
        }
    }
    // Deepest first, so that what stays moves up.
    for id in work.walk().into_iter().rev() {
        if gone.contains(&id) {
            work.dissolve(&id);
        }
    }

    // ---- marks
    let mut marks: Vec<(usize, char)> = Vec::new();
    for (i, line) in text.lines.iter().enumerate() {
        let Some(new) = news[i] else { continue };
        if let Some(before) = had(line) {
            let Some(task) = theirs.get(&ids[i]).filter(|_| here(&ids[i])) else {
                continue;
            };
            let is = plain(mark(task));
            if Some(is) != before.mark {
                if is != new {
                    let name = ops::name(&theirs, &ids[i]);
                    notes.push(format!("{name} was changed meanwhile, and keeps its mark"));
                }
                continue;
            }
            if task.open_question() && new == ' ' {
                let name = ops::name(&theirs, &ids[i]);
                notes.push(format!(
                    "{name} stays a question until it is answered or dropped"
                ));
                continue;
            }
        }
        marks.push((i, new));
    }
    let set = |work: &mut Book, id: &str, to: Status| -> Result<()> {
        if work.get(id).is_some_and(|t| t.status != to) {
            ops::set_status(work, id, to)?;
        }
        Ok(())
    };
    // What is opened from the top down, so that nothing is asked anew for
    // having had something opened under it.
    for &(i, m) in &marks {
        if !status(m).finished() {
            set(&mut work, &ids[i], status(m))?;
        }
    }
    // And what is ticked off from the bottom up.
    let mut left = HashSet::new();
    for &(i, m) in marks.iter().rev() {
        if !status(m).finished() {
            continue;
        }
        let id = &ids[i];
        let newer = work.subtree(id).into_iter().skip(1).find(|x| {
            work.get(x).is_some_and(|t| !t.status.finished())
                && line_of
                    .get(x.as_str())
                    .is_none_or(|&l| text.lines[l].id.is_some())
                && match (was.get(x.as_str()), theirs.get(x)) {
                    (Some(line), Some(now)) => {
                        Some(plain(mark(now))) != line.mark
                            || (!before.ancestors(x).contains(id)
                                && !after.ancestors(x).contains(id))
                    }
                    _ => true,
                }
        });
        match newer {
            // Whoever ticked it off didn't know of this.
            Some(other) => {
                notes.push(format!(
                    "{} stays open, as {} was added or changed under it meanwhile",
                    ops::name(&work, id),
                    ops::name(&work, &other)
                ));
                left.insert(i);
            }
            None => set(&mut work, id, status(m))?,
        }
    }
    let lost: Vec<Bad> = (marks.iter())
        .filter(|(i, m)| {
            !left.contains(i) && work.get(&ids[*i]).is_none_or(|t| t.status != status(*m))
        })
        .map(|&(i, m)| Bad {
            line: text.lines[i].n,
            why: format!("[{m}] can't be kept here"),
        })
        .collect();
    if !lost.is_empty() {
        let report = Report {
            errors: lost,
            ..Report::default()
        };
        return Ok(report.stamped());
    }

    // Nothing left open can be under something finished, so what was finished
    // meanwhile has opened again.
    for id in &base_ids {
        let open_in_text = was.get(id.as_str()).and_then(|l| l.mark);
        let open_in_text = open_in_text.is_some_and(|m| !status(m).finished());
        let finished = |book: &Book| book.get(id).map(|t| t.status.finished());
        if open_in_text && finished(&theirs) == Some(true) && finished(&work) == Some(false) {
            let name = ops::name(&work, id);
            notes.push(format!("{name} was finished meanwhile, and is open again"));
        }
    }
    if text.headings > 0 {
        let what = match text.headings {
            1 => "1 heading is left out".to_string(),
            n => format!("{n} headings are left out"),
        };
        notes.push(format!("{what}: a heading isn't a task"));
    }
    let hidden = (theirs.walk().into_iter())
        .filter(|id| here(id) && !shown.contains(id.as_str()))
        .filter(|id| theirs.get(id).is_some_and(|t| t.status.finished()))
        .count();
    let mut report = told(&theirs, &work, &unseen, notes);
    report.hidden = hidden;
    *book = work;
    Ok(report.stamped())
}

/// The lines of a text as a list of their own, to compare two of them.
fn tree(space: &str, lines: &[Line], ids: &[Id], saved: &Saved) -> Result<Book> {
    let mut book = Book::default();
    for (line, id) in lines.iter().zip(ids) {
        let slot = match line.parent {
            Some(p) => Slot::Task(ids[p].clone()),
            None => Slot::Space(space.to_string()),
        };
        ops::add(
            &mut book,
            id.clone(),
            slot,
            usize::MAX,
            &line.title,
            saved.by,
            saved.now,
        )?;
    }
    Ok(book)
}

fn space_name<'a>(spaces: &'a [Space], id: &str) -> &'a str {
    (spaces.iter().find(|s| s.id == id)).map_or("another space", |s| &s.name)
}

/// Why an ID that wasn't in the given text can't be read.
fn unknown(book: &Book, spaces: &[Space], space: &str, id: &str) -> String {
    match book.space(id) {
        Some(other) if other != space => format!(
            "^{id} is a task of “{}”. `m` in the list moves it here. Without the ID it is a new task",
            space_name(spaces, other)
        ),
        Some(_) => {
            format!("^{id} wasn't in the text you were given. Take the ID off to make a new task")
        }
        None => format!("there is no task ^{id}. Take the ID off to make a new task"),
    }
}

/// The kinds of change, in the order they are counted in.
const KINDS: [&str; 13] = [
    "added",
    "renamed",
    "moved",
    "finished",
    "dropped",
    "reopened",
    "started",
    "stopped",
    "waiting on you",
    "landed",
    "parked",
    "back to do",
    "removed",
];

fn word(was: Status, is: Status) -> &'static str {
    match (was, is) {
        (_, Status::Done) => "finished",
        (_, Status::Dropped) => "dropped",
        (_, Status::Doing) => "started",
        (_, Status::Waiting) => "waiting on you",
        (_, Status::Landed) => "landed",
        (_, Status::Parked) => "parked",
        (Status::Doing, Status::Todo) => "stopped",
        (Status::Waiting | Status::Landed | Status::Parked, Status::Todo) => "back to do",
        (_, Status::Todo) => "reopened",
    }
}

/// What differs between the two lists, in words.
fn told(theirs: &Book, work: &Book, unseen: &HashSet<Id>, mut notes: Vec<String>) -> Report {
    let diff = Diff::between(theirs, work);
    let [added, removed, moved, edited] = diff.parts();
    let at = |book: &Book| -> HashMap<Id, usize> { book.walk().into_iter().zip(0..).collect() };
    let (was_at, is_at) = (at(theirs), at(work));
    let asked = " (a question nobody answered)";
    // With where each goes in the report.
    let mut changes: Vec<(usize, usize, Change)> = Vec::new();
    let mut put = |kind: &'static str, id: Option<&Id>, pos: usize, what: String| {
        // What is lost is said first.
        let rank = match kind {
            "removed" => 0,
            _ => 1 + KINDS.iter().position(|k| *k == kind).unwrap_or(0),
        };
        let id = id.cloned();
        changes.push((rank, pos, Change { kind, id, what }));
    };
    for id in removed {
        let Some(task) = theirs.get(id) else { continue };
        let mut what = task.title.clone();
        if task.open_question() {
            what += asked;
        }
        if unseen.contains(id) {
            what += " (finished, and not in the text)";
        }
        put("removed", Some(id), was_at[id], what);
    }
    for id in added {
        let Some(task) = work.get(id) else { continue };
        let how = match task.status {
            Status::Todo => "",
            Status::Doing => " (in progress)",
            Status::Waiting => " (waiting on you)",
            Status::Landed => " (landed)",
            Status::Parked => " (parked)",
            Status::Done => " (done)",
            Status::Dropped => " (dropped)",
        };
        put("added", None, is_at[id], format!("{}{how}", task.title));
    }
    for id in edited {
        let (Some(was), Some(is)) = (theirs.get(id), work.get(id)) else {
            continue;
        };
        if was.title != is.title {
            let what = format!("“{}” becomes “{}”", was.title, is.title);
            put("renamed", Some(id), is_at[id], what);
        }
        if was.status != is.status {
            let mut what = is.title.clone();
            if was.open_question() && is.status.finished() {
                what += asked;
            }
            put(word(was.status, is.status), Some(id), is_at[id], what);
        }
        if was.answer.is_some() && is.answer.is_none() {
            let name = ops::name(work, id);
            notes.push(format!("{name} is asked anew, and its answer goes"));
        }
    }
    for id in moved {
        let Some(task) = work.get(id) else { continue };
        let mut what = task.title.clone();
        if theirs.slot(id) != work.slot(id) {
            what += &match work.slot(id) {
                Some(Slot::Task(parent)) => format!(", under {}", ops::name(work, parent)),
                _ => ", to the top level".into(),
            };
        }
        put("moved", Some(id), is_at[id], what);
    }
    changes.sort_by_key(|&(rank, pos, _)| (rank, pos));
    let counts = KINDS.iter().filter_map(|kind| {
        let n = changes.iter().filter(|c| c.2.kind == *kind).count();
        (n > 0).then(|| format!("{n} {kind}"))
    });
    let summary = counts.collect::<Vec<_>>().join(", ");
    Report {
        summary: match summary.is_empty() {
            true => "Nothing changed".into(),
            false => summary,
        },
        changes: changes.into_iter().map(|c| c.2).collect(),
        notes,
        ..Report::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines as "depth mark title ^id", and the errors.
    fn shape(text: &str) -> Vec<String> {
        let read = read(text);
        let mut depth = vec![0; read.lines.len()];
        for (i, line) in read.lines.iter().enumerate() {
            depth[i] = line.parent.map_or(0, |p| depth[p] + 1);
        }
        let lines = read.lines.iter().zip(depth).map(|(line, depth)| {
            let mark = line.mark.map_or("·".into(), |m| format!("[{m}]"));
            let id = line
                .id
                .as_ref()
                .map_or(String::new(), |id| format!(" ^{id}"));
            format!("{depth} {mark} {}{id}", line.title)
        });
        lines
            .chain(read.bad.iter().map(ToString::to_string))
            .collect()
    }

    #[test]
    fn pasted_lists_come_in_many_shapes() {
        assert_eq!(
            shape("- [ ] a  ^bcd\n* [X] b\n+ [x] c\n1. d\n12) e\n• f\n- [] g\n- [  ] h"),
            [
                "0 [ ] a ^bcd",
                "0 [x] b",
                "0 [x] c",
                "0 · d",
                "0 · e",
                "0 · f",
                "0 [ ] g",
                "0 [ ] h"
            ]
        );
        // Tabs, four spaces, two, and a line that is set in by one only.
        assert_eq!(
            shape("- a\n\t- b\n\t\t- c\n    - d\n  - e\n - f\n- g"),
            [
                "0 · a", "1 · b", "2 · c", "1 · d", "1 · e", "0 · f", "0 · g"
            ]
        );
        assert_eq!(
            shape("\u{feff}- a\r\n\r\n<!-- a note -->\r\n  - b\r\n"),
            ["0 · a", "1 · b"]
        );
        // A heading is no task, and neither is a link a box.
        let headed = read("# Plan\n\n## Later\n- [a](https://a.example) is here\n- [WIP] x");
        assert_eq!(headed.headings, 2);
        assert!(headed.bad.is_empty());
        assert_eq!(headed.lines[0].title, "[a](https://a.example) is here");
        assert_eq!(headed.lines[1].title, "[WIP] x");
    }

    #[test]
    fn what_cant_be_read_says_which_line() {
        for (text, why) in [
            ("- a\nand then b", "line 2: it isn't a task"),
            ("#hash", "line 1: it isn't a task"),
            ("---", "line 1: it isn't a task"),
            ("- [q] a", "line 1: [q] is no mark"),
            ("- [ ] ^bcd", "line 1: a task needs a title"),
            ("-", "line 1: a task needs a title"),
        ] {
            let read = read(text);
            assert!(read.bad[0].to_string().starts_with(why), "{text}: {read:?}");
        }
    }

    #[test]
    fn an_id_is_only_what_looks_like_one_at_the_end() {
        assert_eq!(split_id("a  ^bcd"), ("a", Some("bcd")));
        assert_eq!(split_id("a ^k3f"), ("a", Some("k3f")));
        assert_eq!(split_id("press ^c"), ("press ^c", None));
        assert_eq!(split_id("x^bcd"), ("x^bcd", None));
        assert_eq!(split_id("match ^abc  ^bcd"), ("match ^abc", Some("bcd")));
        assert_eq!(split_id("2 ^Big"), ("2 ^Big", None));
    }
}
