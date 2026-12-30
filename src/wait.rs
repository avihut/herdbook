//! `herdbook wait`: until one of these questions has ended, with an answer or
//! without one.
//!
//! For one question, what is printed is what would have been typed. With
//! several, every one that has ended by then is printed, so that two answers at
//! the same moment are both taken, and each only once. Then the rest is named,
//! with the command that waits for it.
//!
//! While it runs, none of the asker's questions on the list is typed into its
//! terminal, see [`tell::Ear`].

use crate::book::{Book, Id};
use crate::ops;
use crate::pictures::Shelf;
use crate::store::{Result, Store};
use crate::tell::{self, Ear, Fate, Heard};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::thread::sleep;
use std::time::Duration;

/// A question that has ended, and what there is to say about it.
struct Ended {
    id: Id,
    fate: Fate,
    text: String,
    /// Its asker had been told before.
    again: bool,
}

/// One that hasn't, or whose answer somebody else is just giving to the asker.
struct Open {
    id: Id,
    /// It is being typed into the terminal this runs in.
    coming: bool,
}

struct Outcome {
    ended: Vec<Ended>,
    open: Vec<Open>,
}

/// What to print, or nothing after `timeout` seconds.
pub fn run(
    store: &mut Store,
    shelf: &Shelf,
    ids: &[Id],
    by: &str,
    timeout: Option<u64>,
    json: bool,
) -> Result<String> {
    let mut seen = HashSet::new();
    let ids: Vec<Id> = (ids.iter())
        .filter(|id| seen.insert(id.as_str()))
        .cloned()
        .collect();
    let book = store.book()?;
    let mine: HashSet<&Id> = (ids.iter())
        .filter(|id| {
            let ask = book.get(id).and_then(|t| t.ask.as_ref());
            ask.is_some_and(|ask| ask.by == by)
        })
        .collect();
    // Then nothing is typed into its terminal as well.
    let _ears = (ids.iter())
        .filter(|id| mine.contains(id))
        .map(|id| Ear::new(shelf, id))
        .collect::<Result<Vec<_>>>()?;
    // A question that is deleted later is still spoken of by its number.
    let numbers = numbered(&book, &ids);
    let Some(outcome) = until_one_ends(store, shelf, &ids, &mine, by, timeout)? else {
        return Ok(String::new());
    };
    Ok(match (ids.len(), json) {
        (1, false) => outcome
            .ended
            .iter()
            .map(|e| format!("{}\n", e.text))
            .collect(),
        (1, true) => (outcome.ended.iter())
            .map(|e| Ok(format!("{}\n", Value::Object(fields(e)?))))
            .collect::<Result<String>>()?,
        (_, json) => {
            let mut numbers = numbers;
            numbers.extend(numbered(&store.book()?, &ids));
            match json {
                true => several_json(&outcome, &numbers)?,
                false => several(&outcome, &numbers),
            }
        }
    })
}

fn until_one_ends(
    store: &mut Store,
    shelf: &Shelf,
    ids: &[Id],
    mine: &HashSet<&Id>,
    by: &str,
    timeout: Option<u64>,
) -> Result<Option<Outcome>> {
    let start = tell::now()?;
    let mut seen = None;
    let mut due = None;
    loop {
        let at = tell::now()?;
        // Loading the list is only worth it after a change.
        let version = store.version()?;
        if seen != Some(version) || due.is_some_and(|due| due <= at) {
            seen = Some(version);
            let mut outcome = Outcome {
                ended: Vec::new(),
                open: Vec::new(),
            };
            due = None;
            for (id, heard) in ids.iter().zip(store.hear(ids, by, at)?) {
                match heard {
                    Heard::Settled(fate, text, again) => outcome.ended.push(Ended {
                        id: id.clone(),
                        fate,
                        text: shelf.spelled(&text),
                        again,
                    }),
                    Heard::At(next) => {
                        due = [due, next].into_iter().flatten().min();
                        outcome.open.push(Open {
                            id: id.clone(),
                            coming: next.is_some() && mine.contains(id),
                        });
                    }
                    Heard::Unknown => return Err(ops::missing(id).into()),
                }
            }
            if !outcome.ended.is_empty() {
                return Ok(Some(outcome));
            }
        }
        if timeout.is_some_and(|s| {
            at - start >= i64::try_from(s.saturating_mul(1_000)).unwrap_or(i64::MAX)
        }) {
            return Ok(None);
        }
        sleep(Duration::from_millis(100));
    }
}

/// The number of each of these that is a question.
fn numbered(book: &Book, ids: &[Id]) -> HashMap<Id, i64> {
    (ids.iter())
        .filter_map(|id| Some((id.clone(), book.get(id)?.ask.as_ref()?.num)))
        .collect()
}

/// As one question has been printed since there was waiting.
fn fields(ended: &Ended) -> Result<Map<String, Value>> {
    let Value::Object(mut out) = serde_json::to_value(&ended.fate)? else {
        unreachable!("a fate is always an object");
    };
    out.insert("text".into(), ended.text.clone().into());
    Ok(out)
}

/// "#2", or the id of one that has gone before its number was read.
fn call(id: &Id, numbers: &HashMap<Id, i64>) -> String {
    numbers
        .get(id)
        .map_or_else(|| format!("^{id}"), |n| format!("#{n}"))
}

fn several(outcome: &Outcome, numbers: &HashMap<Id, i64>) -> String {
    let mut blocks: Vec<String> = (outcome.ended.iter())
        .map(|e| match e.again {
            true => format!("You had this one already:\n{}", e.text),
            false => e.text.clone(),
        })
        .collect();
    let named = |coming: bool| -> Vec<&Open> {
        (outcome.open.iter())
            .filter(|o| o.coming == coming)
            .collect()
    };
    let list = |all: &[&Open]| {
        let names: Vec<_> = all.iter().map(|o| call(&o.id, numbers)).collect();
        names.join(", ")
    };
    let coming = named(true);
    if !coming.is_empty() {
        blocks.push(format!(
            "Being typed into your terminal right now: {}.",
            list(&coming)
        ));
    }
    let rest = named(false);
    if !rest.is_empty() {
        let ids: Vec<_> = rest.iter().map(|o| o.id.as_str()).collect();
        let them = if rest.len() == 1 { "it" } else { "them" };
        blocks.push(format!(
            "Still open: {}. `herdbook wait {}` waits for {them}.",
            list(&rest),
            ids.join(" ")
        ));
    }
    blocks.join("\n\n") + "\n"
}

fn several_json(outcome: &Outcome, numbers: &HashMap<Id, i64>) -> Result<String> {
    let ended = (outcome.ended.iter())
        .map(|e| {
            let mut out = fields(e)?;
            out.insert("id".into(), e.id.clone().into());
            out.insert("num".into(), json!(numbers.get(&e.id)));
            if e.again {
                out.insert("again".into(), true.into());
            }
            Ok(Value::Object(out))
        })
        .collect::<Result<Vec<_>>>()?;
    let open: Vec<_> = (outcome.open.iter())
        .map(|o| {
            let mut out = json!({ "id": o.id, "num": numbers.get(&o.id) });
            if o.coming {
                out["coming"] = true.into();
            }
            out
        })
        .collect();
    Ok(format!("{}\n", json!({ "ended": ended, "open": open })))
}
