//! The history, read in pages, with what each change of it can still do.

use crate::book::Id;
use crate::store::{Entry, GAP, Result, Store};
use serde::Serialize;

/// One change, as a program that shows the history needs it.
#[derive(Debug, Serialize)]
pub struct Line {
    #[serde(flatten)]
    pub entry: Entry,
    /// A task it touched that is in the list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<Id>,
    /// Why taking it back, or bringing it back, would do nothing any more.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stuck: Option<&'static str>,
    /// How many changes `undo --from` takes back. None for one that isn't
    /// yours, or isn't in effect.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<usize>,
    /// How many `redo --to` brings back. None where redo doesn't reach.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<usize>,
}

/// The changes before the one numbered `before`, newest first: `limit` of
/// them, and more where that would cut a run in two, up to five times as many.
/// Who puts the pages together gets a longer run whole with the next one.
pub fn page(store: &Store, by: &str, limit: usize, before: Option<i64>) -> Result<Vec<Line>> {
    let all = store.history()?;
    let start = before.map_or(0, |before| all.partition_point(|e| e.n >= before));
    let mut end = start.saturating_add(limit).min(all.len());
    let most = limit.saturating_mul(5);
    while end > start && end < all.len() && end - start < most && together(&all[end - 1], &all[end])
    {
        end += 1;
    }
    // Counted from the newest down, also over what isn't on this page.
    let mine = |e: &&Entry| e.by == by;
    let mut from = all[..start].iter().filter(mine).filter(|e| e.on).count();
    let mut to = all[start..]
        .iter()
        .filter(mine)
        .filter(|e| e.redoable)
        .count();
    let book = store.book()?;
    let mut out = Vec::with_capacity(end - start);
    for entry in &all[start..end] {
        let diff = store.diff(entry.n)?;
        let own = entry.by == by;
        from += usize::from(own && entry.on);
        out.push(Line {
            task: diff.touched().into_iter().find(|id| book.get(id).is_some()),
            stuck: diff.stuck(&book, entry.on),
            from: (own && entry.on).then_some(from),
            to: (own && entry.redoable).then_some(to),
            entry: entry.clone(),
        });
        to -= usize::from(own && entry.redoable);
    }
    Ok(out)
}

/// Whether two changes, the newer first, are part of the same run.
fn together(newer: &Entry, older: &Entry) -> bool {
    newer.by == older.by && newer.at - older.at <= GAP
}
