//! The list in memory: tasks, and who sits under whom, in order.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub type Id = String;

/// Where a task hangs: at the top of a space, or under another task.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Slot {
    Space(Id),
    Task(Id),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Todo,
    Doing,
    Done,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Importance {
    Low,
    #[default]
    Normal,
    High,
}

/// Every field but `id` is part of what undo compares, so a new field is
/// undoable without further code.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: Id,
    pub title: String,
    pub body: Option<String>,
    pub status: Status,
    pub assignee: Option<String>,
    pub importance: Importance,
    pub created: i64,
    pub created_by: String,
    pub changed: i64,
    pub finished: Option<i64>,
    pub finished_by: Option<String>,
    /// The row of the project's plan it was made from, by that row's key. The
    /// plan keeps the text: this is only a link.
    #[serde(default)]
    pub plan: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    tasks: HashMap<Id, Task>,
    /// Never holds an empty list, so two equal books compare equal.
    kids: BTreeMap<Slot, Vec<Id>>,
    at: HashMap<Id, Slot>,
}

impl Book {
    pub fn get(&self, id: &str) -> Option<&Task> {
        self.tasks.get(id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Task> {
        self.tasks.get_mut(id)
    }

    pub fn slot(&self, id: &str) -> Option<&Slot> {
        self.at.get(id)
    }

    pub fn children(&self, slot: &Slot) -> &[Id] {
        self.kids.get(slot).map_or(&[], Vec::as_slice)
    }

    /// The space a task belongs to, however deep it is. None while it is
    /// detached, or when it sits under something detached.
    pub fn space(&self, id: &str) -> Option<&Id> {
        let mut slot = self.at.get(id)?;
        loop {
            match slot {
                Slot::Space(space) => return Some(space),
                Slot::Task(parent) => slot = self.at.get(parent)?,
            }
        }
    }

    pub fn ancestors(&self, id: &str) -> Vec<Id> {
        let mut out = Vec::new();
        let mut slot = self.at.get(id);
        while let Some(Slot::Task(parent)) = slot {
            out.push(parent.clone());
            slot = self.at.get(parent);
        }
        out
    }

    /// The task and everything under it, parents first.
    pub fn subtree(&self, id: &str) -> Vec<Id> {
        let mut out = vec![id.to_string()];
        let mut i = 0;
        while i < out.len() {
            let kids = self.children(&Slot::Task(out[i].clone())).to_vec();
            out.splice(i + 1..i + 1, kids);
            i += 1;
        }
        out
    }

    /// Everything, in the order it is drawn.
    pub fn walk(&self) -> Vec<Id> {
        let mut out = Vec::with_capacity(self.tasks.len());
        for (slot, kids) in &self.kids {
            if matches!(slot, Slot::Space(_)) {
                for id in kids {
                    out.extend(self.subtree(id));
                }
            }
        }
        out
    }

    pub fn insert(&mut self, task: Task, slot: Slot, index: usize) {
        let id = task.id.clone();
        self.tasks.insert(id.clone(), task);
        self.attach(&id, slot, index);
    }

    pub fn attach(&mut self, id: &str, slot: Slot, index: usize) {
        let list = self.kids.entry(slot.clone()).or_default();
        list.insert(index.min(list.len()), id.to_string());
        self.at.insert(id.to_string(), slot);
    }

    /// Takes a task out of its list. What is under it stays under it.
    pub fn detach(&mut self, id: &str) -> Option<(Slot, usize)> {
        let slot = self.at.remove(id)?;
        let list = self.kids.get_mut(&slot)?;
        let index = list.iter().position(|x| x == id)?;
        list.remove(index);
        if list.is_empty() {
            self.kids.remove(&slot);
        }
        Some((slot, index))
    }

    /// Removes one task. Whatever is under it takes its place.
    pub fn dissolve(&mut self, id: &str) {
        let kids = self.kids.remove(&Slot::Task(id.to_string()));
        if let Some((slot, index)) = self.detach(id) {
            for (i, kid) in kids.unwrap_or_default().into_iter().enumerate() {
                self.attach(&kid, slot.clone(), index + i);
            }
        }
        self.tasks.remove(id);
    }

    /// Removes a task and everything under it.
    pub fn remove(&mut self, id: &str) {
        for x in self.subtree(id).iter().rev() {
            self.dissolve(x);
        }
    }

    pub fn len(&self) -> usize {
        self.tasks.len()
    }
}
