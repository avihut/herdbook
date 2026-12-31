//! The database: one file for every project. All changes go through
//! [`Store::change`], which is what makes each of them undoable.

use crate::backup;
mod listeners;
mod marks;

use crate::book::{Book, Id, Importance, Slot, Status, Task};
use crate::diff::{Diff, Outcome};
use crate::markdown;
use crate::tell::{self, Fate, Heard, Message, Sent};
pub use marks::Mark;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub type Result<T, E = Box<dyn std::error::Error>> = std::result::Result<T, E>;

/// Changes with no longer pause than this between them are one run.
pub const GAP: i64 = 10_000;

/// Each entry brings the database from its index to the next version.
const MIGRATIONS: &[&str] = &[
    "
    create table space (
        id text primary key,
        name text not null,
        parent text references space (id),
        herdr text unique
    ) strict;
    create table task (
        id text primary key,
        space text references space (id),
        parent text references task (id) deferrable initially deferred,
        pos integer not null,
        title text not null,
        body text,
        status text not null,
        assignee text,
        importance text not null,
        created integer not null,
        created_by text not null,
        changed integer not null,
        finished integer,
        finished_by text,
        check ((space is null) <> (parent is null))
    ) strict;
    create index task_parent on task (parent);
    create table change (
        n integer primary key autoincrement,
        at integer not null,
        by text not null,
        label text not null,
        diff text not null,
        state text not null default 'on',
        hits text,
        hits_on integer
    ) strict;
    create index change_state on change (by, state);
    create index change_hits on change (n) where hits is not null;
    create table counter (next integer not null) strict;
    insert into counter values (0);
",
    "
    alter table task add column plan text;
",
    "
    alter table task add column ask text;
    alter table task add column assumed integer;
    alter table task add column answer text;
    alter table space add column asked integer not null default 0;
    create table told (
        task text primary key,
        name text not null,
        terminal text,
        num integer not null,
        title text not null,
        assumed text,
        fate text not null,
        due integer,
        busy integer,
        trouble text
    ) strict;
    create index told_due on told (due) where due is not null;
",
    "
    create table mark (
        task text primary key,
        at integer not null,
        by text not null,
        ask integer not null,
        seen integer
    ) strict;
",
    "
    alter table task add column labels text;
",
    "
    alter table task add column waits text;
",
    "
    create table listener (
        terminal text primary key,
        name text not null,
        also text not null,
        own integer not null,
        pid integer not null,
        born text not null,
        since integer not null,
        knows text not null,
        news text not null,
        due integer,
        busy integer
    ) strict;
",
];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Space {
    pub id: Id,
    pub name: String,
    pub parent: Option<Id>,
    /// Herdr's own id for the space, when it came from there.
    pub herdr: Option<String>,
}

/// A space as Herdr describes it. Both ids are Herdr's.
#[derive(Debug, Deserialize)]
pub struct HerdrSpace {
    pub id: String,
    pub name: String,
    /// Empty: at the top. Missing: whoever says this doesn't know.
    pub parent: Option<String>,
}

/// One line of the history.
#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub n: i64,
    pub at: i64,
    pub by: String,
    pub label: String,
    /// Whether its effect is in the list now.
    pub on: bool,
    /// Whether `redo` still gets to it, for whoever made it.
    #[serde(skip)]
    pub redoable: bool,
}

/// What an undo or redo came to.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Stepped {
    pub labels: Vec<String>,
    /// The tasks it touched that are in the list now, the most telling first.
    pub ids: Vec<Id>,
    #[serde(flatten)]
    pub outcome: Outcome,
}

pub struct Store {
    db: Connection,
    /// Whether what was done here has to be told to somebody.
    pub owes: bool,
    /// The folder the list is in, where its daily backups go. None for one
    /// that is only in memory.
    folder: Option<PathBuf>,
    /// Why there is no backup from before the change, if making one failed.
    pub warning: Option<String>,
}

/// What a change may ask for that is never given out twice, also not after an
/// undo.
pub struct Fresh<'a>(&'a Connection);

impl Fresh<'_> {
    pub fn id(&self) -> Result<Id> {
        next_id(self.0)
    }

    /// The highest number a project's questions ever had.
    pub fn last(&self, root: &str) -> Result<i64> {
        Ok((self.0).query_row("select asked from space where id = ?", [root], |r| r.get(0))?)
    }

    /// Takes a number, and with it all the lower ones.
    pub fn number(&self, root: &str, num: i64) -> Result<i64> {
        self.0.execute(
            "update space set asked = max(asked, ?) where id = ?",
            params![num, root],
        )?;
        Ok(num)
    }
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let db = Connection::open(path)?;
        // No write-ahead log: every program here runs for milliseconds, and
        // SQLite doesn't wait for others while it switches that on.
        db.busy_timeout(Duration::from_secs(10))?;
        let folder = path.parent().map(Path::to_path_buf);
        // Before a new version changes how the list is kept. An empty file is
        // no list yet.
        let have: i64 = db.query_row("pragma user_version", [], |r| r.get(0))?;
        let older = have > 0 && usize::try_from(have)? < MIGRATIONS.len();
        if let Some(folder) = folder.as_ref().filter(|_| older) {
            backup::keep(&db, folder, tell::now()?);
        }
        let mut store = Self::with(db)?;
        store.folder = folder;
        Ok(store)
    }

    #[cfg(test)]
    pub fn in_memory() -> Result<Self> {
        Self::with(Connection::open_in_memory()?)
    }

    pub fn with(mut db: Connection) -> Result<Self> {
        db.pragma_update(None, "foreign_keys", true)?;
        let version = |db: &Connection| -> Result<usize> {
            let have: i64 = db.query_row("pragma user_version", [], |r| r.get(0))?;
            Ok(usize::try_from(have)?)
        };
        let have = version(&db)?;
        if have > MIGRATIONS.len() {
            return Err(
                "this list was written by a newer Herdbook. Update herdbook to open it".into(),
            );
        }
        if have < MIGRATIONS.len() {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            // Somebody else may have done it while we waited for the lock.
            let have = version(&tx)?;
            for step in &MIGRATIONS[have..] {
                tx.execute_batch(step)?;
            }
            tx.pragma_update(None, "user_version", i64::try_from(MIGRATIONS.len())?)?;
            tx.commit()?;
        }
        Ok(Self {
            db,
            owes: false,
            folder: None,
            warning: None,
        })
    }

    /// Copies the database before the first change of a day, see [`backup`].
    /// Called before a transaction: there can be no copy from inside one.
    fn back_up(&mut self, now: i64) {
        if let Some(folder) = &self.folder {
            self.warning = backup::keep(&self.db, folder, now);
        }
    }

    pub fn book(&self) -> Result<Book> {
        load(&self.db)
    }

    /// Where the list is, unless it is only in memory.
    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// The list as it was in the backup of this day.
    pub fn backup(&self, day: &str) -> Result<Book> {
        let folder = self.folder.as_deref().ok_or("this list has no backups")?;
        backup::read(folder, day)
    }

    /// Why the last try to make a backup or a copy failed, until one works.
    pub fn trouble(&self) -> Option<String> {
        let folder = self.folder.as_deref()?;
        let all = [backup::trouble(folder), markdown::trouble(folder)];
        let all: Vec<_> = all.into_iter().flatten().collect();
        (!all.is_empty()).then(|| all.join("; "))
    }

    /// Writes the copy of every list as Markdown anew, see [`markdown`].
    pub fn markdown(&self) -> Result<markdown::Report> {
        let folder = self.folder.as_deref().ok_or("this list has no folder")?;
        let current = || Ok((self.book()?, self.spaces()?));
        Ok(markdown::write(folder, markdown::Why::All, current))
    }

    /// Brings the copies up to date. `after` is the list as a change just left
    /// it, with the version of the database it then had: unless somebody else
    /// has written since, it need not be read again. That copies can't be
    /// written never fails a change. It is told, as with backups.
    fn copy(&mut self, why: markdown::Why, after: Option<(Book, i64)>) {
        let Some(folder) = &self.folder else { return };
        let current = || {
            let book = match after {
                Some((book, seen)) if self.version()? == seen => book,
                _ => self.book()?,
            };
            Ok((book, self.spaces()?))
        };
        if let Some(said) = markdown::write(folder, why, current).said() {
            self.warning = Some(match self.warning.take() {
                Some(before) => format!("{before}; {said}"),
                None => said,
            });
        }
    }

    pub fn spaces(&self) -> Result<Vec<Space>> {
        let mut q = self
            .db
            .prepare("select id, name, parent, herdr from space order by name, id")?;
        let rows = q.query_map([], |r| {
            Ok(Space {
                id: r.get(0)?,
                name: r.get(1)?,
                parent: r.get(2)?,
                herdr: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn add_space(&mut self, name: &str, parent: Option<&str>) -> Result<Id> {
        let tx = self.write()?;
        let id = next_id(&tx)?;
        tx.execute(
            "insert into space (id, name, parent) values (?, ?, ?)",
            params![id, name, parent],
        )?;
        tx.commit()?;
        Ok(id)
    }

    /// Runs `then` while nobody can change the list.
    pub fn locked(&mut self, then: impl FnOnce(&Connection) -> Result<()>) -> Result<()> {
        let tx = self.write()?;
        then(&tx)?;
        tx.commit()?;
        Ok(())
    }

    /// Takes over Herdr's spaces: adds the ones that are missing, and follows
    /// new names and parents. Spaces that aren't mentioned stay as they are.
    pub fn sync_spaces(&mut self, spaces: &[HerdrSpace]) -> Result<()> {
        let was = self.spaces()?;
        let tx = self.write()?;
        for space in spaces {
            // Two programs can meet here on their first use of a space.
            let known = tx.execute(
                "update space set name = ? where herdr = ?",
                [&space.name, &space.id],
            )?;
            if known == 0 {
                tx.execute(
                    "insert into space (id, name, herdr) values (?, ?, ?)",
                    [&next_id(&tx)?, &space.name, &space.id],
                )?;
            }
        }
        for space in spaces.iter().filter(|s| s.parent.is_some()) {
            tx.execute(
                "update space set parent = (select id from space where herdr = ?) where herdr = ?",
                params![space.parent, space.id],
            )?;
        }
        tx.commit()?;
        if self.spaces()? != was {
            self.copy(markdown::Why::Spaces(was), None);
        }
        Ok(())
    }

    fn write(&mut self) -> Result<Transaction<'_>> {
        Ok(self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?)
    }

    /// Makes one change and records what it did. Returns its number and label
    /// in the history, or None when nothing changed.
    pub fn change(
        &mut self,
        by: &str,
        now: i64,
        edit: impl FnOnce(&mut Book, &Fresh) -> Result<String>,
    ) -> Result<Option<(i64, String)>> {
        self.record(by, now, None, edit)
    }

    fn record(
        &mut self,
        by: &str,
        now: i64,
        hits: Option<(&[i64], bool)>,
        edit: impl FnOnce(&mut Book, &Fresh) -> Result<String>,
    ) -> Result<Option<(i64, String)>> {
        self.back_up(now);
        let tx = self.write()?;
        let before = load(&tx)?;
        let mut after = before.clone();
        let label = edit(&mut after, &Fresh(&tx))?;
        stamp(&before, &mut after, by, now);
        let diff = Diff::between(&before, &after);
        if diff.is_empty() {
            return Ok(None);
        }
        save(&tx, &before, &after)?;
        // Bringing something back from the history adds nothing new.
        if by == "you" || hits.is_none() {
            marks::note(&tx, &before, &after, by, now)?;
        }
        let owes = owe(&tx, &before, &after, by, now)?;
        let owes = listeners::owe(&tx, &before, &after, by, now)? || owes;
        // What was undone before this can't be redone any more. It stays in
        // the history, where it can still be brought back by itself.
        tx.execute(
            "update change set state = 'buried' where by = ? and state = 'undone'",
            [by],
        )?;
        tx.execute(
            "insert into change (at, by, label, diff, hits, hits_on) values (?, ?, ?, ?, ?, ?)",
            params![
                now,
                by,
                label,
                serde_json::to_string(&diff)?,
                hits.map(|h| serde_json::to_string(h.0)).transpose()?,
                hits.map(|h| h.1),
            ],
        )?;
        let n = tx.last_insert_rowid();
        let seen = tx.query_row("pragma data_version", [], |r| r.get(0))?;
        tx.commit()?;
        self.owes |= owes;
        let touched = markdown::Touched::of(&before, &after, &diff.touched());
        self.copy(markdown::Why::Change(touched), Some((after, seen)));
        Ok(Some((n, label)))
    }

    /// Takes back your latest change, or with `run` every one you made without
    /// a pause. Other people's and agents' changes are never touched.
    pub fn undo(&mut self, by: &str, now: i64, run: bool) -> Result<Stepped> {
        self.step(by, now, true, run, None)
    }

    pub fn redo(&mut self, by: &str, now: i64, run: bool) -> Result<Stepped> {
        self.step(by, now, false, run, None)
    }

    /// Takes back every change you made from the one numbered `n` on, or with
    /// `back` false brings back what you undid, up to and including it. One
    /// step after the other, as `undo` or `redo` would.
    pub fn step_to(&mut self, by: &str, now: i64, back: bool, n: i64) -> Result<Stepped> {
        let entry = self.entry(n)?;
        let word = if back { "undo" } else { "redo" };
        let why = if entry.by != by {
            "isn't yours"
        } else if back && !entry.on {
            "is already undone"
        } else if !back && entry.on {
            "is already in effect"
        } else if !back && !entry.redoable {
            "is out of reach of redo"
        } else {
            return self.step(by, now, back, false, Some(n));
        };
        Err(format!("change {n} {why}. `{word} --only {n}` takes one change by itself").into())
    }

    fn entry(&self, n: i64) -> Result<Entry> {
        let found = self.history()?.into_iter().find(|e| e.n == n);
        found.ok_or_else(|| format!("no change {n} in the history").into())
    }

    /// What one change did.
    pub fn diff(&self, n: i64) -> Result<Diff> {
        let mut q = self
            .db
            .prepare_cached("select diff from change where n = ?")?;
        let diff: String = q.query_row([n], |r| r.get(0))?;
        Ok(serde_json::from_str(&diff)?)
    }

    fn step(
        &mut self,
        by: &str,
        now: i64,
        back: bool,
        run: bool,
        until: Option<i64>,
    ) -> Result<Stepped> {
        let to = if back { "undone" } else { "on" };
        self.back_up(now);
        let tx = self.write()?;
        let before = load(&tx)?;
        let mut after = before.clone();
        let mut done = Stepped::default();
        let mut last = None;
        // When the first and the latest of the changes were made.
        let mut span: Option<(i64, i64)> = None;
        // Looked up anew each time: undoing a change that took back another
        // one by itself puts that one in effect again, so it comes next.
        while let Some((n, at, label, diff)) = next_step(&tx, by, back)? {
            if last.is_some_and(|last: i64| (last - at).abs() > GAP)
                || until.is_some_and(|until| if back { n < until } else { n > until })
            {
                break;
            }
            let diff: Diff = serde_json::from_str(&diff)?;
            done.outcome += diff.apply(&mut after, back);
            done.ids.extend(diff.touched());
            done.labels.push(label);
            tx.execute("update change set state = ? where n = ?", params![to, n])?;
            span = Some(span.map_or((at, at), |(a, b)| (a.min(at), b.max(at))));
            if !run && until.is_none() {
                break;
            }
            last = run.then_some(at);
        }
        save(&tx, &before, &after)?;
        if let Some((first, latest)) = span.filter(|_| run && back && by == "you") {
            marks::restore(&tx, first - GAP, latest + GAP)?;
        }
        let owes = owe(&tx, &before, &after, by, now)?;
        let owes = listeners::owe(&tx, &before, &after, by, now)? || owes;
        let seen = tx.query_row("pragma data_version", [], |r| r.get(0))?;
        tx.commit()?;
        self.owes |= owes;
        // Also of those that are gone now.
        let touched = markdown::Touched::of(&before, &after, &done.ids);
        done.ids.retain(|id| after.get(id).is_some());
        if !done.labels.is_empty() {
            self.copy(markdown::Why::Change(touched), Some((after, seen)));
        }
        Ok(done)
    }

    /// Takes back, or brings back, one change from anywhere in the history.
    /// That is a change itself, so undo works on it.
    pub fn pluck(&mut self, by: &str, now: i64, n: i64, on: bool) -> Result<Stepped> {
        self.pluck_all(by, now, &[n], on)
    }

    /// The same for several, as one change.
    pub fn pluck_all(&mut self, by: &str, now: i64, ns: &[i64], on: bool) -> Result<Stepped> {
        let mut ns = ns.to_vec();
        // Taken back newest first, and brought back in the order they were made.
        ns.sort_unstable();
        ns.dedup();
        if !on {
            ns.reverse();
        }
        let history = self.history()?;
        let mut diffs = Vec::with_capacity(ns.len());
        let mut first = None;
        for n in &ns {
            let entry = (history.iter().find(|e| e.n == *n))
                .ok_or_else(|| format!("no change {n} in the history"))?;
            if entry.on == on {
                let state = if on { "in effect" } else { "undone" };
                return Err(format!("change {n} is already {state}").into());
            }
            first = Some(&entry.label);
            diffs.push(self.diff(*n)?);
        }
        let word = if on { "Redo" } else { "Undo" };
        let label = match (diffs.len(), first) {
            (0, _) => return Ok(Stepped::default()),
            (1, Some(label)) => format!("{word}: {label}"),
            (all, _) => format!("{word} {all} changes"),
        };
        let mut outcome = Outcome::default();
        let made = self.record(by, now, Some((&ns, on)), |book, _| {
            for diff in &diffs {
                outcome += diff.apply(book, !on);
            }
            Ok(label.clone())
        })?;
        let book = self.book()?;
        let mut seen = HashSet::new();
        let ids = (diffs.iter().flat_map(Diff::touched))
            .filter(|id| book.get(id).is_some() && seen.insert(id.clone()))
            .collect();
        Ok(Stepped {
            labels: made.map(|_| label).into_iter().collect(),
            ids,
            outcome,
        })
    }

    /// Newest first.
    pub fn history(&self) -> Result<Vec<Entry>> {
        let settled = settled(&self.db)?;
        let mut q = self
            .db
            .prepare("select n, at, by, label, state from change order by n desc")?;
        let rows = q.query_map([], |r| {
            let n = r.get(0)?;
            let state: String = r.get(4)?;
            let on = settled.get(&n).copied().unwrap_or(state == "on");
            Ok(Entry {
                n,
                at: r.get(1)?,
                by: r.get(2)?,
                label: r.get(3)?,
                on,
                redoable: state == "undone" && !on,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

// ---- what askers were told

impl Store {
    /// Goes up whenever another program has changed something.
    pub fn version(&self) -> Result<i64> {
        Ok((self.db).query_row("pragma data_version", [], |r| r.get(0))?)
    }

    /// When the next thing has to be said.
    pub fn due(&self) -> Result<Option<i64>> {
        Ok((self.db).query_row(
            "select min(at) from (
                select max(due, coalesce(busy, 0)) as at from told
                union all
                select max(due, coalesce(busy, 0)) from listener)",
            [],
            |r| r.get(0),
        )?)
    }

    /// For the panel, by task: "soon" before its asker hears of an answer,
    /// "later" if that has to wait, "told" once it has, "missed" if nobody was
    /// there.
    pub fn news(&self) -> Result<HashMap<Id, String>> {
        let mut q = (self.db).prepare(
            "select task, coalesce(trouble, iif(due is null, 'told', 'soon')) from told
             where due is not null or trouble is not null
                or json_extract(fate, '$.state') not in ('waiting', 'assumed')",
        )?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Takes the next thing that is due. Until it is said, nobody else says
    /// anything about the same question. An asker who waits takes it itself.
    pub fn claim(&mut self, now: i64, waited: impl Fn(&str) -> bool) -> Result<Option<Message>> {
        let tx = self.write()?;
        let due: Vec<(Id, i64)> = tx
            .prepare(
                "select task, due from told where due <= ?1 and coalesce(busy, 0) <= ?1
                 order by due",
            )?
            .query_map([now], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<std::result::Result<_, _>>()?;
        let next = (due.into_iter()).find(|(id, due)| now - due >= tell::GRACE || !waited(id));
        let Some((id, _)) = next else { return Ok(None) };
        tx.execute(
            "update told set busy = ? where task = ?",
            params![now + tell::LEASE, id],
        )?;
        let message = message(&tx, &load(&tx)?, &id)?;
        tx.commit()?;
        Ok(message)
    }

    /// Notes how that went. If things have changed while it was being said,
    /// there is more to say.
    pub fn told(&mut self, message: &Message, sent: &Sent, now: i64, retry: i64) -> Result<()> {
        let tx = self.write()?;
        let id = &message.task;
        tx.execute("update told set busy = null where task = ?", [id])?;
        if matches!(sent, Sent::Later) {
            tx.execute(
                "update told set due = ?, trouble = 'later' where task = ? and due is not null",
                params![now + retry, id],
            )?;
        } else {
            // Without a text it hasn't heard anything new.
            if message.text.is_some() {
                heard(&tx, id, &message.fate)?;
            }
            let more = (self::message(&tx, &load(&tx)?, id)?).is_some_and(|m| m.text.is_some());
            tx.execute(
                "update told set due = ?, trouble = ? where task = ?",
                params![
                    more.then_some(now),
                    matches!(sent, Sent::Missed).then_some("missed"),
                    id
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// What somebody who waits for answers gets, for each question it waits
    /// for. When it is the asker, that counts as told, and nothing is typed into
    /// its terminal. All are looked at in one go, and nothing is given out when
    /// one of them was never there.
    pub fn hear(&mut self, ids: &[Id], by: &str, now: i64) -> Result<Vec<Heard>> {
        let tx = self.write()?;
        let book = load(&tx)?;
        let all = (ids.iter())
            .map(|id| hear(&tx, &book, id, by, now))
            .collect::<Result<Vec<_>>>()?;
        if !all.iter().any(|h| matches!(h, Heard::Unknown)) {
            tx.commit()?;
        }
        Ok(all)
    }
}

fn hear(db: &Connection, book: &Book, id: &str, by: &str, now: i64) -> Result<Heard> {
    let fate = tell::fate(book.get(id));
    let Some(message) = message(db, book, id)? else {
        // Nobody has to be told of your own questions.
        let Some((task, ask)) = book.get(id).and_then(|t| Some((t, t.ask.as_ref()?))) else {
            return Ok(Heard::Unknown);
        };
        let choice = task.option(task.assumed).map(|c| &*c.title);
        let text = tell::words(&Fate::Waiting, &fate, ask.num, &task.title, choice);
        return Ok(text.map_or(Heard::At(None), |text| Heard::Settled(fate, text, false)));
    };
    let asker = message.name == by;
    let (busy, trouble): (Option<i64>, Option<String>) =
        db.query_row("select busy, trouble from told where task = ?", [id], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
    let Some(text) = message.whole else {
        return Ok(Heard::At(None));
    };
    if busy.is_some_and(|busy| busy > now) {
        return Ok(Heard::At(busy));
    }
    // What was sent where nobody was hasn't been heard.
    let again = asker && message.known && trouble.as_deref() != Some("missed");
    if asker {
        heard(db, id, &fate)?;
    }
    Ok(Heard::Settled(fate, text, again))
}

/// The asker knows this now.
fn heard(db: &Connection, id: &str, fate: &Fate) -> Result<()> {
    db.execute(
        "update told set fate = ?, due = null, trouble = null where task = ?",
        params![serde_json::to_string(fate)?, id],
    )?;
    Ok(())
}

/// What there is to say about a question. None when there is nobody to tell.
fn message(db: &Connection, book: &Book, id: &str) -> Result<Option<Message>> {
    let row = db
        .query_row(
            "select name, terminal, num, title, assumed, fate from told where task = ?",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                ))
            },
        )
        .optional()?;
    let Some((name, terminal, num, title, assumed, was)) = row else {
        return Ok(None);
    };
    let was: Fate = serde_json::from_str(&was)?;
    let fate = tell::fate(book.get(id));
    let words = |was: &Fate| tell::words(was, &fate, num, &title, assumed.as_deref());
    Ok(Some(Message {
        task: id.into(),
        name,
        to: (terminal.map(|t| serde_json::from_str(&t))).transpose()?,
        known: was == fate,
        text: if was == fate { None } else { words(&was) },
        whole: words(&Fate::Waiting),
        fate,
    }))
}

/// Compares every question that a change touched with what its asker was told
/// last, and sets when to tell it. Says whether there is anything to tell.
fn owe(tx: &Transaction, before: &Book, after: &Book, by: &str, now: i64) -> Result<bool> {
    let questions = |book: &Book| -> Vec<Id> {
        (book.walk().into_iter())
            .filter(|id| book.get(id).is_some_and(|t| t.ask.is_some()))
            .collect()
    };
    let mut ids = questions(after);
    ids.extend(
        questions(before)
            .into_iter()
            .filter(|id| !ids.contains(id))
            .collect::<Vec<_>>(),
    );
    let mut owes = false;
    for id in ids {
        let task = after.get(&id);
        if before.get(&id) == task {
            continue;
        }
        let fate = tell::fate(task);
        if let Some((task, ask)) = task.and_then(|t| Some((t, t.ask.as_ref()?))) {
            // You see it in the panel.
            if ask.by == "you" {
                tx.execute("delete from told where task = ?", [&id])?;
                continue;
            }
            // Who asks knows that it did.
            tx.execute(
                "insert into told (task, name, terminal, num, title, assumed, fate)
                 values (?, ?, ?, ?, ?, ?, ?)
                 on conflict (task) do update set
                    name = excluded.name, terminal = excluded.terminal, num = excluded.num,
                    title = excluded.title, assumed = excluded.assumed",
                params![
                    id,
                    ask.by,
                    (ask.from.as_ref().map(serde_json::to_string)).transpose()?,
                    ask.num,
                    task.title,
                    task.option(task.assumed).map(|c| &c.title),
                    serde_json::to_string(&fate)?,
                ],
            )?;
        }
        // Another title or text doesn't start the wait anew.
        if tell::fate(before.get(&id)) == fate {
            continue;
        }
        let Some(message) = message(tx, after, &id)? else {
            continue;
        };
        if message.name == by {
            heard(tx, &id, &fate)?;
            continue;
        }
        let due = message.text.is_some().then_some(now);
        tx.execute(
            "update told set due = ?, trouble = null where task = ?",
            params![due, id],
        )?;
        owes |= due.is_some();
    }
    Ok(owes)
}

/// What `by` would undo or redo next: number, time, label, what it did.
fn next_step(db: &Connection, by: &str, back: bool) -> Result<Option<(i64, i64, String, String)>> {
    let (state, order) = if back {
        ("on", "desc")
    } else {
        ("undone", "asc")
    };
    let settled = settled(db)?;
    let mut q = db.prepare_cached(&format!(
        "select n, at, label, diff from change where by = ? and state = ? order by n {order}"
    ))?;
    let mut rows = q.query([by, state])?;
    while let Some(r) = rows.next()? {
        let n = r.get(0)?;
        if settled.get(&n) != Some(&!back) {
            return Ok(Some((n, r.get(1)?, r.get(2)?, r.get(3)?)));
        }
    }
    Ok(None)
}

/// The changes that a later one took back or brought back by itself, and
/// whether that left them in effect. For them, this counts and not `state`.
fn settled(db: &Connection) -> Result<HashMap<i64, bool>> {
    let mut q = db.prepare_cached(
        "select n, state = 'on', hits, hits_on from change where hits is not null order by n desc",
    )?;
    let mut rows = q.query([])?;
    let mut out = HashMap::new();
    while let Some(r) = rows.next()? {
        let on: bool = r.get(1)?;
        if *out.get(&r.get(0)?).unwrap_or(&on) {
            let hits: Vec<i64> = serde_json::from_str(&r.get::<_, String>(2)?)?;
            for hit in hits {
                out.entry(hit).or_insert(r.get(3)?);
            }
        }
    }
    Ok(out)
}

/// Sets the dates a change implies, so no command has to remember to.
fn stamp(before: &Book, after: &mut Book, by: &str, now: i64) {
    for id in after.walk() {
        let moved = before.slot(&id) != after.slot(&id);
        let was = before.get(&id);
        let task = after.get_mut(&id).expect("walked");
        match (task.status.finished(), task.finished) {
            (true, None) => {
                task.finished = Some(now);
                task.finished_by = Some(by.to_string());
            }
            (false, Some(_)) => {
                task.finished = None;
                task.finished_by = None;
            }
            _ => {}
        }
        if was.is_some_and(|was| was != task || moved) {
            task.changed = now;
        }
    }
}

const LETTERS: &[u8; 20] = b"bcdfghjklmnpqrstvwxz";

/// Short, never used twice, no digits to mistake for a line number and no
/// vowels to spell something. Neighbors look different, to survive a typo.
fn encode(n: u64) -> Id {
    let (mut width, mut size, mut n) = (3, 8_000, n);
    while n >= size {
        n -= size;
        width += 1;
        size *= 20;
    }
    let mut x = (n * 3_011 + 1_234) % size;
    let mut out = vec![0; width];
    for byte in out.iter_mut().rev() {
        *byte = LETTERS[(x % 20) as usize];
        x /= 20;
    }
    String::from_utf8(out).expect("letters")
}

fn next_id(db: &Connection) -> Result<Id> {
    let n: i64 = db.query_row(
        "update counter set next = next + 1 returning next - 1",
        [],
        |r| r.get(0),
    )?;
    Ok(encode(u64::try_from(n)?))
}

fn word<T: Serialize>(value: T) -> Result<String> {
    match serde_json::to_value(value)? {
        serde_json::Value::String(s) => Ok(s),
        other => Err(format!("{other} is not a word").into()),
    }
}

fn load(db: &Connection) -> Result<Book> {
    let mut book = Book::default();
    let mut q = db.prepare_cached(
        "select id, space, parent, title, body, status, assignee, importance,
                created, created_by, changed, finished, finished_by, plan, ask, assumed, answer,
                labels, waits
         from task order by pos",
    )?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        let parse = |i| -> Result<serde_json::Value> { Ok(r.get::<_, String>(i)?.into()) };
        let json = |i| -> Result<Option<String>> { Ok(r.get(i)?) };
        let slot = match r.get::<_, Option<Id>>(1)? {
            Some(space) => Slot::Space(space),
            None => Slot::Task(r.get(2)?),
        };
        let status: Status = serde_json::from_value(parse(5)?)?;
        let importance: Importance = serde_json::from_value(parse(7)?)?;
        let task = Task {
            id: r.get(0)?,
            title: r.get(3)?,
            body: r.get(4)?,
            status,
            assignee: r.get(6)?,
            importance,
            created: r.get(8)?,
            created_by: r.get(9)?,
            changed: r.get(10)?,
            finished: r.get(11)?,
            finished_by: r.get(12)?,
            plan: r.get(13)?,
            ask: (json(14)?.map(|s| serde_json::from_str(&s))).transpose()?,
            assumed: (r.get::<_, Option<i64>>(15)?.map(usize::try_from)).transpose()?,
            answer: (json(16)?.map(|s| serde_json::from_str(&s))).transpose()?,
            labels: (json(17)?.map(|s| serde_json::from_str(&s)))
                .transpose()?
                .unwrap_or_default(),
            waits_for: (json(18)?.map(|s| serde_json::from_str(&s)))
                .transpose()?
                .unwrap_or_default(),
        };
        book.insert(task, slot, usize::MAX);
    }
    Ok(book)
}

/// Writes only the rows that differ.
fn save(tx: &Transaction, before: &Book, after: &Book) -> Result<()> {
    let rows = |book: &Book| -> HashMap<Id, (Slot, usize)> {
        let mut next: HashMap<String, usize> = HashMap::new();
        (book.walk().into_iter())
            .map(|id| {
                let slot = book.slot(&id).expect("walked").clone();
                let pos = next.entry(format!("{slot:?}")).or_default();
                *pos += 1;
                (id, (slot, *pos - 1))
            })
            .collect()
    };
    let (was, now) = (rows(before), rows(after));
    let mut put = tx.prepare_cached(
        "insert into task (id, space, parent, pos, title, body, status, assignee, importance,
                           created, created_by, changed, finished, finished_by, plan,
                           ask, assumed, answer, labels, waits)
         values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         on conflict (id) do update set
            space = excluded.space, parent = excluded.parent, pos = excluded.pos,
            title = excluded.title, body = excluded.body, status = excluded.status,
            assignee = excluded.assignee, importance = excluded.importance,
            created = excluded.created, created_by = excluded.created_by,
            changed = excluded.changed, finished = excluded.finished,
            finished_by = excluded.finished_by, plan = excluded.plan,
            ask = excluded.ask, assumed = excluded.assumed, answer = excluded.answer,
            labels = excluded.labels, waits = excluded.waits",
    )?;
    for (id, (slot, pos)) in &now {
        let task = after.get(id).expect("walked");
        if was.get(id) == Some(&(slot.clone(), *pos)) && before.get(id) == Some(task) {
            continue;
        }
        let (space, parent) = match slot {
            Slot::Space(id) => (Some(id), None),
            Slot::Task(id) => (None, Some(id)),
        };
        put.execute(params![
            id,
            space,
            parent,
            i64::try_from(*pos)?,
            task.title,
            task.body,
            word(task.status)?,
            task.assignee,
            word(task.importance)?,
            task.created,
            task.created_by,
            task.changed,
            task.finished,
            task.finished_by,
            task.plan,
            (task.ask.as_ref().map(serde_json::to_string)).transpose()?,
            task.assumed.map(i64::try_from).transpose()?,
            (task.answer.as_ref().map(serde_json::to_string)).transpose()?,
            (!task.labels.is_empty())
                .then(|| serde_json::to_string(&task.labels))
                .transpose()?,
            (!task.waits_for.is_empty())
                .then(|| serde_json::to_string(&task.waits_for))
                .transpose()?,
        ])?;
    }
    let mut del = tx.prepare_cached("delete from task where id = ?")?;
    for id in was.keys().filter(|id| !now.contains_key(*id)) {
        del.execute([id])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
