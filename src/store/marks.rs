//! Marks for what is new: what agents added and you haven't looked at yet.
//!
//! What you have seen is yours and not part of the history, so undo doesn't
//! step through it. Undoing a whole run is the one exception, see
//! [`restore`].

use super::{Result, Store};
use crate::book::{Book, Id, Task};
use rusqlite::{Transaction, params};
use std::collections::HashMap;

/// A mark that shows.
pub struct Mark {
    /// Who added it, and when.
    pub by: String,
    pub at: i64,
    /// What is new is a question on a task that was there before.
    pub(super) ask: bool,
}

impl Mark {
    /// A question that was taken back leaves nothing new about its task.
    pub fn shows(&self, task: &Task) -> bool {
        !self.ask || task.ask.is_some()
    }
}

/// Takes note of one change, after its dates are set: what an agent adds is
/// new, and what you change you have seen.
pub(super) fn note(
    tx: &Transaction,
    before: &Book,
    after: &Book,
    by: &str,
    now: i64,
) -> Result<()> {
    for id in after.walk() {
        let task = after.get(&id).expect("walked");
        let was = before.get(&id);
        if by == "you" {
            // Not a task that only got another place among its neighbors: which
            // of them moved, you know and the list doesn't.
            if was.is_some_and(|was| was != task) {
                see(tx, &id, now)?;
            }
            continue;
        }
        let Some(was) = was else {
            tx.execute(
                "insert or ignore into mark (task, at, by, ask) values (?, ?, ?, 0)",
                params![id, now, by],
            )?;
            continue;
        };
        // A task that is still marked stays as it was added.
        if task.open_question() && question(was) != question(task) {
            tx.execute(
                "insert into mark (task, at, by, ask) values (?, ?, ?, 1)
                 on conflict (task) do update
                 set at = excluded.at, by = excluded.by, ask = 1, seen = null
                 where seen is not null",
                params![id, now, by],
            )?;
        }
    }
    Ok(())
}

/// What is asked, without its number and where the answer goes: those change
/// when a task moves to another project, or its asker to another terminal.
fn question(task: &Task) -> Option<impl PartialEq + '_> {
    let ask = task.ask.as_ref()?;
    Some((&ask.by, &ask.options, ask.recommended, &ask.many))
}

/// Puts out the mark of a task. Says whether it had one.
fn see(tx: &Transaction, id: &str, now: i64) -> Result<bool> {
    let changed = tx.execute(
        "update mark set seen = ? where task = ? and seen is null",
        params![now, id],
    )?;
    Ok(changed > 0)
}

/// Brings back the marks that went out in this time. Whoever undoes a run may
/// be undoing keys that were meant for somewhere else, and those put marks out
/// too.
pub(super) fn restore(tx: &Transaction, from: i64, to: i64) -> Result<()> {
    tx.execute(
        "update mark set seen = null where seen between ? and ?",
        [from, to],
    )?;
    Ok(())
}

impl Store {
    /// What is new, by task.
    pub fn marks(&self) -> Result<HashMap<Id, Mark>> {
        let mut q = (self.db).prepare("select task, at, by, ask from mark where seen is null")?;
        let rows = q.query_map([], |r| {
            let mark = Mark {
                at: r.get(1)?,
                by: r.get(2)?,
                ask: r.get(3)?,
            };
            Ok((r.get(0)?, mark))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Notes that you have seen these, or with None every mark that shows.
    /// Returns the ones that were new until now.
    pub fn see(&mut self, ids: Option<&[String]>, now: i64) -> Result<Vec<Id>> {
        let all = match ids {
            Some(ids) => ids.to_vec(),
            None => {
                let book = self.book()?;
                let shows = |id: &Id, m: &Mark| book.get(id).is_some_and(|t| m.shows(t));
                let marks = self.marks()?.into_iter();
                (marks.filter(|(id, m)| shows(id, m)).map(|(id, _)| id)).collect()
            }
        };
        let tx = self.write()?;
        let mut out = Vec::new();
        for id in all {
            if see(&tx, &id, now)? {
                out.push(id);
            }
        }
        tx.commit()?;
        Ok(out)
    }

    /// Makes these new again, as before [`Store::see`].
    pub fn unsee(&mut self, ids: &[String]) -> Result<Vec<Id>> {
        let tx = self.write()?;
        let mut out = Vec::new();
        for id in ids {
            let changed = tx.execute(
                "update mark set seen = null where task = ? and seen is not null",
                [id],
            )?;
            if changed > 0 {
                out.push(id.clone());
            }
        }
        tx.commit()?;
        Ok(out)
    }
}
