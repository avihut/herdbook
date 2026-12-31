//! The rules of the list: what finishing, reopening, moving and so on mean.

use crate::book::{Answer, Ask, Book, Choice, Id, Picked, Slot, Status, Task, Terminal};
use crate::store::{Fresh, Result, Space};
use std::cmp::Reverse;

pub fn task<'a>(book: &'a mut Book, id: &str) -> Result<&'a mut Task> {
    book.get_mut(id).ok_or_else(|| missing(id).into())
}

pub fn missing(id: &str) -> String {
    format!("no task {id}. `herdbook list` shows the ids")
}

/// For labels: long enough to recognize, short enough for one line.
pub fn name(book: &Book, id: &str) -> String {
    quoted(book.get(id).map_or("", |t| &t.title))
}

/// A title as `name` gives it, of a task that needn't be in the list.
pub fn quoted(title: &str) -> String {
    let title = title.trim();
    if title.is_empty() {
        return "a task without a title".into();
    }
    let short: String = title.chars().take(32).collect();
    let more = if title.chars().count() > 32 {
        "…"
    } else {
        ""
    };
    format!("“{}{more}”", short.trim_end())
}

/// Titles and names: no line breaks, and nothing that steers a terminal.
pub fn one_line(text: &str) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn title(text: &str) -> Result<String> {
    let text = one_line(text);
    if text.is_empty() {
        return Err("a task needs a title".into());
    }
    Ok(text)
}

pub fn add(
    book: &mut Book,
    id: Id,
    slot: Slot,
    index: usize,
    text: &str,
    by: &str,
    now: i64,
) -> Result<String> {
    let title = title(text)?;
    if let Slot::Task(parent) = &slot {
        if book.get(parent).is_none() {
            return Err(missing(parent).into());
        }
        // Something left to do under a finished task means it isn't finished.
        let parent = parent.clone();
        reopen(book, &parent);
    }
    let task = Task {
        id: id.clone(),
        title,
        body: None,
        status: Status::Todo,
        assignee: None,
        importance: Default::default(),
        labels: Vec::new(),
        waits_for: Vec::new(),
        created: now,
        created_by: by.to_string(),
        changed: now,
        finished: None,
        finished_by: None,
        plan: None,
        ask: None,
        assumed: None,
        answer: None,
    };
    book.insert(task, slot, index);
    Ok(format!("Add {}", name(book, &id)))
}

/// The space at the top of a space's project.
pub fn top<'a>(spaces: &'a [Space], id: &'a str) -> &'a str {
    let mut at = id;
    // As many steps as there are spaces, should two ever be in each other.
    for _ in spaces {
        match spaces.iter().find(|s| s.id == at).map(|s| &s.parent) {
            Some(Some(parent)) => at = parent,
            _ => break,
        }
    }
    at
}

/// The task that already stands for this row of the plan, in the same project
/// as `id`. Every project has a plan of its own, so others don't count.
pub fn linked(book: &Book, spaces: &[Space], id: &str, row: &str) -> Option<Id> {
    let here = top(spaces, book.space(id)?);
    in_project(book, spaces, here)
        .find(|x| x != id && (book.get(x)).is_some_and(|t| t.plan.as_deref() == Some(row)))
}

/// What waits on the person, in this project or in all: the important first,
/// questions before tasks, and then the oldest, as the panel shows them. A
/// question whose asker went on without an answer doesn't wait.
pub fn waiting(book: &Book, spaces: &[Space], root: Option<&str>) -> Vec<Id> {
    let here = |id: &Id| match root {
        Some(root) => book.space(id).is_some_and(|s| top(spaces, s) == root),
        None => true,
    };
    let waits = |id: &Id| book.get(id).is_some_and(Task::on_person);
    let mut ids: Vec<_> = (book.walk().into_iter())
        .filter(|id| waits(id) && here(id))
        .collect();
    ids.sort_by_key(|id| {
        book.get(id)
            .map(|t| (Reverse(t.importance), t.ask.is_none(), t.created))
    });
    ids
}

fn in_project<'a>(
    book: &'a Book,
    spaces: &'a [Space],
    root: &'a str,
) -> impl Iterator<Item = Id> + 'a {
    (book.walk().into_iter())
        .filter(move |id| book.space(id).is_some_and(|s| top(spaces, s) == root))
}

// ---- decisions

/// The questions with this number, in one project or in all of them. A project
/// has two of them if it was two projects before.
pub fn numbered(book: &Book, spaces: &[Space], root: Option<&str>, num: i64) -> Vec<Id> {
    (book.walk().into_iter())
        .filter(|id| {
            book.get(id)
                .and_then(|t| t.ask.as_ref())
                .is_some_and(|a| a.num == num)
        })
        .filter(|id| root.is_none_or(|r| book.space(id).is_some_and(|s| top(spaces, s) == r)))
        .collect()
}

pub struct Question {
    pub by: String,
    pub from: Option<Terminal>,
    pub options: Vec<Choice>,
    /// Any number of them can be picked.
    pub many: bool,
    /// One at most, unless many can be picked.
    pub recommended: Vec<usize>,
    pub assumed: Option<usize>,
    /// Its number elsewhere, when it comes from another list.
    pub num: Option<i64>,
}

/// “Title: why”. Without a why, the title is all there is.
pub fn choice(text: &str) -> Result<Choice> {
    let (name, why) = match text.trim().split_once(": ") {
        Some((name, why)) => (name, Some(why.trim().to_string())),
        None => (text, None),
    };
    let title = one_line(name);
    if title.is_empty() {
        return Err("an option needs a title".into());
    }
    Ok(Choice {
        title,
        text: why.filter(|w| !w.is_empty()),
        picture: None,
        movie: None,
    })
}

/// Makes a task a question. One that has no answer yet can be asked anew.
pub fn ask(
    book: &mut Book,
    spaces: &[Space],
    fresh: &Fresh,
    id: &str,
    new: Question,
) -> Result<String> {
    let label = format!("Ask {}", name(book, id));
    let space = book.space(id).ok_or_else(|| missing(id))?.clone();
    let root = top(spaces, &space);
    if new.many && new.options.is_empty() {
        return Err("there is nothing to pick from. Give it options".into());
    }
    if !new.many && new.recommended.len() > 1 {
        return Err("only one option can be recommended, unless many can be picked".into());
    }
    for &i in new.recommended.iter().chain(&new.assumed) {
        if i >= new.options.len() {
            return Err(no_option(i, &new.options).into());
        }
    }
    for (i, option) in new.options.iter().enumerate() {
        if new.options[..i].iter().any(|o| o.title == option.title) {
            return Err(format!("two options are called “{}”", option.title).into());
        }
    }
    let was = book.get(id).ok_or_else(|| missing(id))?;
    if was.answer.is_some() {
        return Err(answered(book, id).into());
    }
    if was.status.finished() {
        return Err(format!("{} is finished. Reopen it first", name(book, id)).into());
    }
    let had = was.ask.as_ref().map(|a| a.num);
    let num = match (new.num, had) {
        (Some(num), _) if num < 1 => return Err("numbers start at 1".into()),
        (Some(num), had) if had != Some(num) => {
            if let Some(other) = numbered(book, spaces, Some(root), num).first() {
                let name = name(book, other);
                return Err(format!("#{num} is taken by {name}, ^{other}").into());
            }
            fresh.number(root, num)?;
            num
        }
        (_, Some(num)) => num,
        _ => next_number(book, spaces, fresh, root)?,
    };
    let task = task(book, id)?;
    task.ask = Some(Ask {
        num,
        by: new.by,
        from: new.from,
        options: new.options,
        recommended: (new.recommended.first().copied()).filter(|_| !new.many),
        many: new.many.then_some(new.recommended),
    });
    task.assumed = new.assumed;
    if task.status == Status::Waiting {
        task.status = Status::Todo; // the question says so from now on
    }
    Ok(label)
}

fn next_number(book: &Book, spaces: &[Space], fresh: &Fresh, root: &str) -> Result<i64> {
    // Two projects can have become one, and only one of them has its count.
    let most = (in_project(book, spaces, root))
        .filter_map(|id| Some(book.get(&id)?.ask.as_ref()?.num))
        .max();
    fresh.number(root, most.unwrap_or(0).max(fresh.last(root)?) + 1)
}

/// After a move to another project: numbers belong to a project, so the
/// questions that came along get new ones.
pub fn renumber(
    book: &mut Book,
    spaces: &[Space],
    fresh: &Fresh,
    id: &str,
    was: &str,
) -> Result<Vec<i64>> {
    let Some(space) = book.space(id).cloned() else {
        return Ok(Vec::new());
    };
    let root = top(spaces, &space);
    if root == top(spaces, was) {
        return Ok(Vec::new());
    }
    let mut moved = book.subtree(id);
    moved.retain(|id| book.get(id).is_some_and(|t| t.ask.is_some()));
    let set = |book: &mut Book, id: &Id, num| {
        if let Some(ask) = book.get_mut(id).and_then(|t| t.ask.as_mut()) {
            ask.num = num;
        }
    };
    // The old numbers say nothing about this project.
    for id in &moved {
        set(book, id, 0);
    }
    let mut out = Vec::new();
    for id in &moved {
        out.push(next_number(book, spaces, fresh, root)?);
        set(book, id, out[out.len() - 1]);
    }
    Ok(out)
}

fn no_option(i: usize, options: &[Choice]) -> String {
    match options.len() {
        0 => "it has no options, so answer in your own words".into(),
        n => format!("there is no option {}, only 1 to {n}", i + 1),
    }
}

fn answered(book: &Book, id: &str) -> String {
    let gist = (book.get(id))
        .and_then(|t| t.answer.as_ref())
        .map_or("", |a| a.gist());
    format!(
        "{} has an answer: “{gist}”. `herdbook reopen {id}` asks it again",
        name(book, id)
    )
}

/// Answers a question with one of its options, in other words, or with both.
/// When many can be picked, `options` are all of those, and none is an answer
/// too. None as a whole: no word about the options.
pub fn answer(
    book: &mut Book,
    id: &str,
    options: Option<Vec<usize>>,
    text: Option<String>,
    by: &str,
) -> Result<String> {
    let label = name(book, id);
    let on = book.get(id).ok_or_else(|| missing(id))?;
    let Some(ask) = &on.ask else {
        return Err(format!("{label} is a task and not a question").into());
    };
    if on.answer.is_some() {
        return Err(answered(book, id).into());
    }
    let mut options = options;
    if let Some(all) = &mut options {
        all.sort_unstable();
        all.dedup();
    }
    let named = |&i: &usize| {
        let title = (ask.options.get(i)).map(|o| o.title.clone());
        title.ok_or_else(|| no_option(i, &ask.options))
    };
    let (option, choice, picked) = match &options {
        None if text.is_none() => return Err("choose an option or write an answer".into()),
        None => (None, None, None),
        Some(all) if ask.many.is_some() => {
            let titles = all.iter().map(named).collect::<Result<Vec<_>, _>>()?;
            let line = match titles.is_empty() {
                true => "None of them".to_string(),
                false => titles.join(", "),
            };
            let picked = all.iter().zip(titles);
            let picked = picked.map(|(&option, title)| Picked { option, title });
            (None, Some(line), Some(picked.collect()))
        }
        Some(all) => match all[..] {
            [i] => (Some(i), Some(named(&i)?), None),
            _ => return Err("it asks for one of its options, or for your own words".into()),
        },
    };
    let label = match on.assumed {
        None => format!("Answer {label}"),
        Some(_) if option == on.assumed => format!("Keep the choice in {label}"),
        Some(_) => format!("Change the choice in {label}"),
    };
    let answer = Answer {
        option,
        choice,
        picked,
        text,
        by: by.to_string(),
    };
    task(book, id)?.answer = Some(answer);
    // What was put under it may still have to be done.
    let left = (book.subtree(id).iter().skip(1))
        .any(|kid| book.get(kid).is_some_and(|t| !t.status.finished()));
    if !left {
        task(book, id)?.status = Status::Done;
    }
    Ok(label)
}

pub fn set_status(book: &mut Book, id: &str, status: Status) -> Result<String> {
    let was = task(book, id)?.status;
    // A question can be dropped, and its asker hears that.
    if !matches!(status, Status::Todo | Status::Dropped) && task(book, id)?.open_question() {
        return Err(format!(
            "{} is a question. `herdbook answer {id}` answers it, and `herdbook remove {id}` takes it away",
            name(book, id)
        )
        .into());
    }
    let word = match (was, status) {
        (_, Status::Done) => "Finish",
        (_, Status::Dropped) => "Drop",
        (_, Status::Doing) => "Start",
        (_, Status::Waiting) => "Waiting on you:",
        (_, Status::Landed) => "Landed:",
        (_, Status::Parked) => "Park",
        (Status::Doing, Status::Todo) => "Stop",
        (Status::Waiting | Status::Landed | Status::Parked, Status::Todo) => "Back to do:",
        (_, Status::Todo) => "Reopen",
    };
    if status.finished() {
        // What was finished before stays as it was: done, or dropped.
        for kid in book.subtree(id) {
            let task = task(book, &kid)?;
            if kid == id || !task.status.finished() {
                task.status = status;
            }
        }
        if was.finished() && was != status {
            task(book, id)?.finished = None; // from now on
        }
    } else {
        reopen(book, id);
        let task = task(book, id)?;
        task.status = status;
        if word == "Reopen" {
            task.answer = None;
        }
    }
    Ok(format!("{word} {}", name(book, id)))
}

/// A finished task can't hold an unfinished one.
pub fn reopen(book: &mut Book, id: &str) {
    let mut line = book.ancestors(id);
    line.push(id.to_string());
    for id in line {
        if let Some(task) = book.get_mut(&id)
            && task.status.finished()
        {
            task.status = Status::Todo;
        }
    }
}

/// Moves a task, with everything under it, to a place in `slot`.
pub fn place(book: &mut Book, id: &str, slot: Slot, index: usize) -> Result<String> {
    task(book, id)?;
    if let Slot::Task(parent) = &slot {
        if book.get(parent).is_none() {
            return Err(missing(parent).into());
        }
        if book.subtree(id).contains(parent) {
            return Err("a task can't go under itself".into());
        }
    }
    book.detach(id);
    book.attach(id, slot.clone(), index);
    if let Slot::Task(parent) = slot
        && book.get(id).is_some_and(|t| !t.status.finished())
    {
        reopen(book, &parent);
    }
    Ok(format!("Move {}", name(book, id)))
}

pub fn remove(book: &mut Book, id: &str) -> Result<String> {
    task(book, id)?;
    let under = book.subtree(id).len() - 1;
    let label = match under {
        0 => format!("Delete {}", name(book, id)),
        1 => format!("Delete {} and 1 subtask", name(book, id)),
        n => format!("Delete {} and {n} subtasks", name(book, id)),
    };
    book.remove(id);
    Ok(label)
}
