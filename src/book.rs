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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// To do
    #[default]
    Todo,
    /// In progress
    Doing,
    /// It can't go on until the person does or says something
    Waiting,
    /// Merged, and not out yet
    Landed,
    /// Kept, but not now
    Parked,
    /// Done, and everything under it
    Done,
    /// Decided against, with everything under it that is still open
    Dropped,
}

impl Status {
    /// Nothing is left to do, whether it was done or not.
    pub fn finished(self) -> bool {
        matches!(self, Self::Done | Self::Dropped)
    }
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum Importance {
    Low,
    #[default]
    Normal,
    High,
}

/// What makes a task a decision: a question, and who wants to know.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    /// Counted per project and never given out twice, so it can be cited.
    pub num: i64,
    pub by: String,
    /// Where the answer goes. None when nobody can be reached there.
    pub from: Option<Terminal>,
    /// Without any, the answer is in one's own words.
    pub options: Vec<Choice>,
    pub recommended: Option<usize>,
    /// With this, any number of the options can be picked. It says which are
    /// recommended, and `recommended` says nothing then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub many: Option<Vec<usize>>,
}

impl Ask {
    pub fn recommends(&self, i: usize) -> bool {
        match &self.many {
            Some(all) => all.contains(&i),
            None => self.recommended == Some(i),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Terminal {
    pub id: String,
    /// Herdr's id of the space it was in.
    pub space: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub title: String,
    pub text: Option<String>,
    /// What it looks like: the name of a copy, see `pictures`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// The movie that the picture is of, the name of a copy too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub movie: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub option: Option<usize>,
    /// What that option was called, should the question change later. When any
    /// number could be picked: all of them in one line.
    pub choice: Option<String>,
    /// Those that were picked, perhaps none, when it could be any number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picked: Option<Vec<Picked>>,
    /// A note, or an answer that wasn't among the options.
    pub text: Option<String>,
    pub by: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picked {
    pub option: usize,
    pub title: String,
}

impl Answer {
    /// The answer in one line.
    pub fn gist(&self) -> &str {
        (self.choice.as_deref())
            .or(self.text.as_deref())
            .unwrap_or_default()
    }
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
    /// Its topics, in any words.
    #[serde(default)]
    pub labels: Vec<String>,
    /// The tasks that are to be done before this one can start. Which of them
    /// still hold it up is worked out, see `waits`.
    #[serde(default)]
    pub waits_for: Vec<Id>,
    pub created: i64,
    pub created_by: String,
    pub changed: i64,
    pub finished: Option<i64>,
    pub finished_by: Option<String>,
    /// The row of the project's plan it was made from, by that row's key. The
    /// plan keeps the text: this is only a link.
    #[serde(default)]
    pub plan: Option<String>,
    #[serde(default)]
    pub ask: Option<Ask>,
    /// The option its asker went on with, without waiting for an answer.
    #[serde(default)]
    pub assumed: Option<usize>,
    #[serde(default)]
    pub answer: Option<Answer>,
}

impl Task {
    /// A question that nobody has answered, and that isn't closed either.
    pub fn open_question(&self) -> bool {
        self.ask.is_some() && self.answer.is_none() && !self.status.finished()
    }

    /// Somebody can't go on until the person answers, or does something.
    pub fn on_person(&self) -> bool {
        match self.open_question() {
            true => self.assumed.is_none(),
            false => self.status == Status::Waiting,
        }
    }

    pub fn option(&self, i: Option<usize>) -> Option<&Choice> {
        self.ask.as_ref()?.options.get(i?)
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_asked_before_stays_as_it_was() {
        let ask = r#"{"num":1,"by":"a","from":null,"options":[],"recommended":1}"#;
        let answer = r#"{"option":1,"choice":"B","text":null,"by":"you"}"#;
        let read: Ask = serde_json::from_str(ask).unwrap();
        assert!(read.recommends(1) && !read.recommends(0));
        assert_eq!(serde_json::to_string(&read).unwrap(), ask);
        let read: Answer = serde_json::from_str(answer).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), answer);
    }
}
