//! Waiting: a task that can't start before another is done. What holds it up by
//! now follows from how the others stand, so finishing, dropping, removing,
//! reopening and undo need nothing of their own.

use crate::book::{Book, Id};
use crate::ops;
use crate::store::Result;
use std::collections::{HashMap, HashSet};

/// One of the two is part of the other, however deep. Then neither waits for the
/// other: the whole needs its parts already.
fn related(book: &Book, a: &str, b: &str) -> bool {
    book.ancestors(a).iter().any(|x| x == b) || book.ancestors(b).iter().any(|x| x == a)
}

/// What holds a task up by now: of those it waits for, the ones that are there
/// and neither done nor dropped. Nothing holds up a finished one.
pub fn blocked_by(book: &Book, id: &str) -> Vec<Id> {
    let open = |id: &str| book.get(id).filter(|t| !t.status.finished());
    let Some(task) = open(id) else {
        return Vec::new();
    };
    (task.waits_for.iter())
        .filter(|other| open(other).is_some() && !related(book, id, other))
        .cloned()
        .collect()
}

/// The tasks that `id` holds up.
pub fn holds_up(book: &Book, id: &str) -> Vec<Id> {
    (book.walk().into_iter())
        .filter(|x| blocked_by(book, x).iter().any(|y| y == id))
        .collect()
}

/// What can't be finished before `id` is: itself, what it is part of, what waits
/// for one of those, and so on. Waiting for any of them would go in a circle.
fn after(book: &Book, id: &str) -> HashSet<Id> {
    let all = book.walk();
    let mut waiting: HashMap<&str, Vec<&Id>> = HashMap::new();
    for x in &all {
        for other in book.get(x).iter().flat_map(|t| &t.waits_for) {
            if !related(book, x, other) {
                waiting.entry(other).or_default().push(x);
            }
        }
    }
    let mut out = HashSet::new();
    let mut next = vec![id.to_string()];
    while let Some(x) = next.pop() {
        if !out.insert(x.clone()) {
            continue;
        }
        next.extend(book.ancestors(&x).into_iter().take(1)); // what it is part of
        next.extend((waiting.get(x.as_str()).into_iter().flatten()).map(|w| (*w).clone()));
    }
    out
}

/// Why `id` can't wait for `other`, if it can't.
fn check(book: &Book, id: &str, other: &str) -> Result<()> {
    let Some(task) = book.get(other) else {
        return Err(ops::missing(other).into());
    };
    if id == other {
        return Err("a task can't wait for itself".into());
    }
    let (me, it) = (ops::name(book, id), ops::name(book, other));
    if book.ancestors(id).iter().any(|x| x == other) {
        return Err(format!("{me} is a part of {it}, so it can't wait for it").into());
    }
    if book.ancestors(other).iter().any(|x| x == id) {
        return Err(format!("{it} is a part of {me}, so {me} needs it already").into());
    }
    if task.status.finished() {
        return Err(format!("{it} is finished, so there is nothing to wait for").into());
    }
    if after(book, id).contains(other) {
        return Err(
            format!("that would go in a circle: {it} can't be finished before {me} is").into(),
        );
    }
    Ok(())
}

/// Makes a task wait for others, and no longer for some, as one change. Says
/// what it did, for the history.
pub fn change(book: &mut Book, id: &str, add: &[Id], remove: &[Id]) -> Result<String> {
    let before = ops::task(book, id)?.waits_for.clone();
    let mut waits = before.clone();
    waits.retain(|x| !remove.contains(x));
    ops::task(book, id)?.waits_for = waits.clone();
    for other in add {
        if waits.contains(other) {
            continue;
        }
        check(book, id, other)?; // against what has been added so far too
        waits.push(other.clone());
        ops::task(book, id)?.waits_for = waits.clone();
    }
    let names = |all: Vec<&Id>| {
        let all: Vec<_> = all.into_iter().map(|x| ops::name(book, x)).collect();
        all.join(", ")
    };
    let new: Vec<_> = waits.iter().filter(|x| !before.contains(x)).collect();
    let gone: Vec<_> = before.iter().filter(|x| !waits.contains(x)).collect();
    let me = ops::name(book, id);
    Ok(match (new.is_empty(), gone.is_empty()) {
        (false, true) => format!("Make {me} wait for {}", names(new)),
        (true, false) => format!("Stop {me} waiting for {}", names(gone)),
        _ => format!("Change what {me} waits for"),
    })
}
