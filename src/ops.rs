//! The rules of the list: what finishing, reopening, moving and so on mean.

use crate::book::{Book, Id, Slot, Status, Task};
use crate::store::{Result, Space};

pub fn task<'a>(book: &'a mut Book, id: &str) -> Result<&'a mut Task> {
    book.get_mut(id).ok_or_else(|| missing(id).into())
}

pub fn missing(id: &str) -> String {
    format!("no task {id}. `herdbook list` shows the ids")
}

/// For labels: long enough to recognize, short enough for one line.
pub fn name(book: &Book, id: &str) -> String {
    let title = book.get(id).map_or("", |t| t.title.trim());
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
        created: now,
        created_by: by.to_string(),
        changed: now,
        finished: None,
        finished_by: None,
        plan: None,
    };
    book.insert(task, slot, index);
    Ok(format!("Add {}", name(book, &id)))
}

/// The task that already stands for this row of the plan, in the same project
/// as `id`. Every project has a plan of its own, so others don't count.
pub fn linked(book: &Book, spaces: &[Space], id: &str, row: &str) -> Option<Id> {
    let root = |id: &Id| {
        let mut at = id;
        // As many steps as there are spaces, should two ever be in each other.
        for _ in spaces {
            match spaces.iter().find(|s| s.id == *at)?.parent.as_ref() {
                Some(parent) => at = parent,
                None => break,
            }
        }
        Some(at.clone())
    };
    let here = root(book.space(id)?);
    (book.walk().into_iter()).find(|x| {
        x != id
            && (book.get(x)).is_some_and(|t| t.plan.as_deref() == Some(row))
            && book.space(x).and_then(root) == here
    })
}

pub fn set_status(book: &mut Book, id: &str, status: Status) -> Result<String> {
    let word = match (task(book, id)?.status, status) {
        (_, Status::Done) => "Finish",
        (_, Status::Doing) => "Start",
        (Status::Doing, Status::Todo) => "Stop",
        (_, Status::Todo) => "Reopen",
    };
    if status == Status::Done {
        for id in book.subtree(id) {
            task(book, &id)?.status = Status::Done;
        }
    } else {
        reopen(book, id);
        task(book, id)?.status = status;
    }
    Ok(format!("{word} {}", name(book, id)))
}

/// A finished task can't hold an unfinished one.
fn reopen(book: &mut Book, id: &str) {
    let mut line = book.ancestors(id);
    line.push(id.to_string());
    for id in line {
        if let Some(task) = book.get_mut(&id)
            && task.status == Status::Done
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
    if let (Slot::Task(parent), Some(Status::Todo | Status::Doing)) =
        (slot, book.get(id).map(|t| t.status))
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
