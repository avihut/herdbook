//! What one change did, and how to take it back.
//!
//! A change is never a copy of the list. It is kept per task and per field, so
//! undoing it leaves everything somebody else did in the meantime alone.

use crate::book::{Book, Id, Slot, Task};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A position, described by its neighbors, so it can still be found after
/// others have added and moved things around it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    slot: Slot,
    /// Where to go when the parent is gone.
    space: Id,
    prev: Option<Id>,
    next: Option<Id>,
    index: usize,
    /// Position in the whole list: parents come before what is under them.
    order: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Put {
    task: Task,
    at: Place,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Move {
    id: Id,
    from: Place,
    to: Place,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edit {
    id: Id,
    fields: BTreeMap<String, (Value, Value)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Diff {
    added: Vec<Put>,
    removed: Vec<Put>,
    moved: Vec<Move>,
    edited: Vec<Edit>,
}

/// What replaying a change came to. `kept` counts what was left alone because
/// it had changed since.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Outcome {
    pub did: usize,
    pub kept: usize,
}

impl std::ops::AddAssign for Outcome {
    fn add_assign(&mut self, other: Self) {
        self.did += other.did;
        self.kept += other.kept;
    }
}

fn fields(task: &Task) -> Map<String, Value> {
    match serde_json::to_value(task) {
        Ok(Value::Object(mut map)) => {
            map.remove("id");
            map
        }
        _ => unreachable!("a task is always an object"),
    }
}

fn places(book: &Book) -> HashMap<Id, Place> {
    let mut out = HashMap::with_capacity(book.len());
    for (order, id) in book.walk().into_iter().enumerate() {
        let (Some(slot), Some(space)) = (book.slot(&id), book.space(&id)) else {
            continue;
        };
        let list = book.children(slot);
        // The previous sibling, if any, was walked already: no need to search.
        let index = match out_index(&out, list, &id) {
            Some(i) => i,
            None => list.iter().position(|x| *x == id).unwrap_or(0),
        };
        let place = Place {
            slot: slot.clone(),
            space: space.clone(),
            prev: index.checked_sub(1).map(|i| list[i].clone()),
            next: list.get(index + 1).cloned(),
            index,
            order,
        };
        out.insert(id, place);
    }
    out
}

/// Siblings are walked in order, so an unplaced task is the first unplaced one.
fn out_index(out: &HashMap<Id, Place>, list: &[Id], id: &str) -> Option<usize> {
    let i = list.partition_point(|x| out.contains_key(x));
    (list.get(i).map(String::as_str) == Some(id)).then_some(i)
}

/// The longest run that kept its order: only the others count as moved.
fn in_order(values: &[usize]) -> HashSet<usize> {
    let mut tails: Vec<usize> = Vec::new();
    let mut back = vec![None; values.len()];
    for (i, value) in values.iter().enumerate() {
        let at = tails.partition_point(|&t| values[t] < *value);
        back[i] = at.checked_sub(1).map(|p| tails[p]);
        if at == tails.len() {
            tails.push(i);
        } else {
            tails[at] = i;
        }
    }
    let mut keep = HashSet::new();
    let mut next = tails.last().copied();
    while let Some(i) = next {
        keep.insert(i);
        next = back[i];
    }
    keep
}

impl Diff {
    pub fn between(before: &Book, after: &Book) -> Self {
        let (a, b) = (places(before), places(after));
        let mut diff = Self::default();
        let mut stayed: BTreeMap<&Slot, Vec<Id>> = BTreeMap::new();
        for id in after.walk() {
            if !a.contains_key(&id) {
                diff.added.push(Put {
                    task: after.get(&id).cloned().expect("walked"),
                    at: b[&id].clone(),
                });
            }
        }
        for id in before.walk() {
            let was = before.get(&id).expect("walked");
            let Some(now) = after.get(&id) else {
                diff.removed.push(Put {
                    task: was.clone(),
                    at: a[&id].clone(),
                });
                continue;
            };
            if was != now {
                let mut new = fields(now);
                let fields: BTreeMap<_, _> = fields(was)
                    .into_iter()
                    .filter_map(|(k, old)| {
                        let new = new.remove(&k).unwrap_or(Value::Null);
                        (old != new).then_some((k, (old, new)))
                    })
                    .collect();
                diff.edited.push(Edit {
                    id: id.clone(),
                    fields,
                });
            }
            if a[&id].slot == b[&id].slot {
                stayed.entry(&a[&id].slot).or_default().push(id);
            } else {
                diff.moved.push(Move {
                    from: a[&id].clone(),
                    to: b[&id].clone(),
                    id,
                });
            }
        }
        for ids in stayed.into_values() {
            let now: Vec<usize> = ids.iter().map(|id| b[id].index).collect();
            let keep = in_order(&now);
            for (i, id) in ids.into_iter().enumerate() {
                if !keep.contains(&i) {
                    diff.moved.push(Move {
                        from: a[&id].clone(),
                        to: b[&id].clone(),
                        id,
                    });
                }
            }
        }
        diff
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The tasks it touched, the most telling one first.
    pub fn touched(&self) -> Vec<Id> {
        let mut seen = HashSet::new();
        (self.added.iter().chain(&self.removed).map(|p| &p.task.id))
            .chain(self.moved.iter().map(|m| &m.id))
            .chain(self.edited.iter().map(|e| &e.id))
            .filter(|id| seen.insert(*id))
            .cloned()
            .collect()
    }

    /// Why [`Diff::apply`] would find nothing left to do, or None where it
    /// would still do something.
    pub fn stuck(&self, book: &Book, back: bool) -> Option<&'static str> {
        let (come, go) = if back {
            (&self.removed, &self.added)
        } else {
            (&self.added, &self.removed)
        };
        let does = come.iter().any(|put| book.get(&put.task.id).is_none())
            || go.iter().any(|put| book.get(&put.task.id).is_some())
            || self.moved.iter().any(|m| {
                let from = if back { &m.to } else { &m.from };
                book.slot(&m.id) == Some(&from.slot)
            })
            || self.edited.iter().any(|edit| {
                book.get(&edit.id).is_some_and(|task| {
                    let is = fields(task);
                    // Every change sets `changed`, which alone says nothing.
                    edit.fields.iter().any(|(key, (old, new))| {
                        key != "changed" && is.get(key) == Some(if back { new } else { old })
                    })
                })
            });
        let gone = || self.touched().iter().all(|id| book.get(id).is_none());
        (!does).then(|| {
            if gone() {
                "the task is gone"
            } else {
                "changed since"
            }
        })
    }

    /// Only what was added, and of the moves those of the tasks `wanted`.
    pub fn only_places(mut self, wanted: impl Fn(&str) -> bool) -> Self {
        self.removed.clear();
        self.edited.clear();
        self.moved.retain(|m| wanted(&m.id));
        self
    }

    /// The tasks it added, removed, moved and edited.
    pub fn parts(&self) -> [Vec<&Id>; 4] {
        [
            self.added.iter().map(|p| &p.task.id).collect(),
            self.removed.iter().map(|p| &p.task.id).collect(),
            self.moved.iter().map(|m| &m.id).collect(),
            self.edited.iter().map(|e| &e.id).collect(),
        ]
    }

    /// Replays the change, or with `back` takes it back. Whatever somebody
    /// changed since is left as it is, and counted in `kept`.
    pub fn apply(&self, book: &mut Book, back: bool) -> Outcome {
        let mut out = Outcome::default();
        let (come, go) = if back {
            (&self.removed, &self.added)
        } else {
            (&self.added, &self.removed)
        };

        // Take everything off first, then put it all back in list order. That
        // way a neighbor named by a place is there before anyone asks for it.
        let mut land: Vec<(&Place, &Id, Option<&Task>)> = Vec::new();
        for put in come {
            if book.get(&put.task.id).is_some() {
                out.kept += 1;
            } else {
                land.push((&put.at, &put.task.id, Some(&put.task)));
            }
        }
        for m in &self.moved {
            let (from, to) = if back {
                (&m.to, &m.from)
            } else {
                (&m.from, &m.to)
            };
            if book.slot(&m.id) == Some(&from.slot) {
                land.push((to, &m.id, None));
            } else {
                out.kept += 1;
            }
        }
        for (_, id, _) in land.iter().filter(|x| x.2.is_none()) {
            book.detach(id);
        }
        land.sort_by_key(|(place, ..)| place.order);
        for (place, id, task) in land {
            let (slot, index) = find(book, place);
            match task {
                Some(task) => book.insert(task.clone(), slot, index),
                None => book.attach(id, slot, index),
            }
            out.did += 1;
        }

        for edit in &self.edited {
            let Some(task) = book.get_mut(&edit.id) else {
                out.kept += 1;
                continue;
            };
            let mut map = fields(task);
            for (key, (old, new)) in &edit.fields {
                let (from, to) = if back { (new, old) } else { (old, new) };
                if map.get(key) == Some(from) {
                    map.insert(key.clone(), to.clone());
                    out.did += 1;
                } else if key != "changed" {
                    out.kept += 1;
                }
            }
            map.insert("id".into(), Value::String(edit.id.clone()));
            if let Ok(new) = serde_json::from_value(Value::Object(map)) {
                *task = new;
            }
        }

        // Deepest first. What somebody else put under it moves up instead.
        for put in go.iter().rev() {
            if book.get(&put.task.id).is_some() {
                book.dissolve(&put.task.id);
                out.did += 1;
            }
        }
        out
    }
}

fn find(book: &Book, place: &Place) -> (Slot, usize) {
    if let Slot::Task(parent) = &place.slot
        && book.space(parent).is_none()
    {
        // The parent is gone, or is itself inside what is being moved.
        let slot = Slot::Space(place.space.clone());
        let end = book.children(&slot).len();
        return (slot, end);
    }
    let list = book.children(&place.slot);
    let spot = |id: &Option<Id>| id.as_ref().and_then(|id| list.iter().position(|x| x == id));
    let index = match (&place.prev, spot(&place.prev), spot(&place.next)) {
        (None, ..) => 0,
        (_, Some(prev), _) => prev + 1,
        (_, None, Some(next)) => next,
        _ => place.index.min(list.len()),
    };
    (place.slot.clone(), index)
}
