//! Labels: the topics of a task. Any words, and one label whatever their case
//! or the spaces around them.

use crate::book::{Book, Slot};
use crate::ops;
use crate::store::{Result, Space};

/// A label as it is kept: one line, without spaces at its ends.
pub fn name(text: &str) -> Result<String> {
    let text = ops::one_line(text);
    if text.is_empty() {
        return Err("a label needs a name".into());
    }
    Ok(text)
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

pub fn has(labels: &[String], name: &str) -> bool {
    labels.iter().any(|x| same(x, name))
}

/// The label, or one of the tasks under this one has it.
pub fn leads_to(book: &Book, id: &str, name: &str) -> bool {
    book.get(id).is_some_and(|t| has(&t.labels, name))
        || (book.children(&Slot::Task(id.to_string())).iter()).any(|x| leads_to(book, x, name))
}

/// Takes labels off a task and puts others on, as one change. Says what it did,
/// for the history.
pub fn change(
    book: &mut Book,
    spaces: &[Space],
    id: &str,
    add: &[String],
    remove: &[String],
) -> Result<String> {
    let add: Vec<_> = add.iter().map(|x| name(x)).collect::<Result<_>>()?;
    let remove: Vec<_> = remove.iter().map(|x| name(x)).collect::<Result<_>>()?;
    let before = ops::task(book, id)?.labels.clone();
    let mut labels = before.clone();
    labels.retain(|x| !has(&remove, x));
    for new in add {
        if !has(&labels, &new) {
            labels.push(written(book, spaces, id, &new).unwrap_or(new));
        }
    }
    let new: Vec<_> = labels.iter().filter(|x| !before.contains(x)).collect();
    let gone: Vec<_> = before.iter().filter(|x| !labels.contains(x)).collect();
    let task = ops::name(book, id);
    let said = match (new.as_slice(), gone.as_slice()) {
        (new, []) => format!("Label {task} with {}", words(new)),
        ([], gone) => format!("Take {} off {task}", words(gone)),
        _ => format!("Change the labels of {task}"),
    };
    ops::task(book, id)?.labels = labels;
    Ok(said)
}

fn words(labels: &[&String]) -> String {
    let all: Vec<_> = labels.iter().map(|x| x.as_str()).collect();
    all.join(", ")
}

/// How the project writes this label already, on a task other than this one.
fn written(book: &Book, spaces: &[Space], id: &str, name: &str) -> Option<String> {
    let here = ops::top(spaces, book.space(id)?);
    (book.walk().iter())
        .filter(|x| *x != id && book.space(x).is_some_and(|s| ops::top(spaces, s) == here))
        .filter_map(|x| book.get(x))
        .flat_map(|t| &t.labels)
        .find(|x| same(x, name))
        .cloned()
}
