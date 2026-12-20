//! The database: one file for every project. All changes go through
//! [`Store::change`], which is what makes each of them undoable.

use crate::book::{Book, Id, Importance, Slot, Status, Task};
use crate::diff::{Diff, Outcome};
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

pub type Result<T, E = Box<dyn std::error::Error>> = std::result::Result<T, E>;

/// Changes with no longer pause than this between them are one run.
const GAP: i64 = 10_000;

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
        Self::with(db)
    }

    #[cfg(test)]
    pub fn in_memory() -> Result<Self> {
        Self::with(Connection::open_in_memory()?)
    }

    fn with(mut db: Connection) -> Result<Self> {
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
        Ok(Self { db })
    }

    pub fn book(&self) -> Result<Book> {
        load(&self.db)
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

    /// Takes over Herdr's spaces: adds the ones that are missing, and follows
    /// new names and parents. Spaces that aren't mentioned stay as they are.
    pub fn sync_spaces(&mut self, spaces: &[HerdrSpace]) -> Result<()> {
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
        edit: impl FnOnce(&mut Book, &mut dyn FnMut() -> Result<Id>) -> Result<String>,
    ) -> Result<Option<(i64, String)>> {
        self.record(by, now, None, edit)
    }

    fn record(
        &mut self,
        by: &str,
        now: i64,
        hits: Option<(&[i64], bool)>,
        edit: impl FnOnce(&mut Book, &mut dyn FnMut() -> Result<Id>) -> Result<String>,
    ) -> Result<Option<(i64, String)>> {
        let tx = self.write()?;
        let before = load(&tx)?;
        let mut after = before.clone();
        let label = edit(&mut after, &mut || next_id(&tx))?;
        stamp(&before, &mut after, by, now);
        let diff = Diff::between(&before, &after);
        if diff.is_empty() {
            return Ok(None);
        }
        save(&tx, &before, &after)?;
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
        tx.commit()?;
        Ok(Some((n, label)))
    }

    /// Takes back your latest change, or with `run` every one you made without
    /// a pause. Other people's and agents' changes are never touched.
    pub fn undo(&mut self, by: &str, run: bool) -> Result<Stepped> {
        self.step(by, true, run)
    }

    pub fn redo(&mut self, by: &str, run: bool) -> Result<Stepped> {
        self.step(by, false, run)
    }

    fn step(&mut self, by: &str, back: bool, run: bool) -> Result<Stepped> {
        let to = if back { "undone" } else { "on" };
        let tx = self.write()?;
        let before = load(&tx)?;
        let mut after = before.clone();
        let mut done = Stepped::default();
        let mut last = None;
        // Looked up anew each time: undoing a change that took back another
        // one by itself puts that one in effect again, so it comes next.
        while let Some((n, at, label, diff)) = next_step(&tx, by, back)? {
            if last.is_some_and(|last: i64| (last - at).abs() > GAP) {
                break;
            }
            let diff: Diff = serde_json::from_str(&diff)?;
            done.outcome += diff.apply(&mut after, back);
            done.ids.extend(diff.touched());
            done.labels.push(label);
            tx.execute("update change set state = ? where n = ?", params![to, n])?;
            if !run {
                break;
            }
            last = Some(at);
        }
        save(&tx, &before, &after)?;
        tx.commit()?;
        done.ids.retain(|id| after.get(id).is_some());
        Ok(done)
    }

    /// Takes back, or brings back, one change from anywhere in the history.
    /// That is a change itself, so undo works on it.
    pub fn pluck(&mut self, by: &str, now: i64, n: i64, on: bool) -> Result<Stepped> {
        let entry = (self.history()?.into_iter().find(|e| e.n == n))
            .ok_or_else(|| format!("no change {n} in the history"))?;
        if entry.on == on {
            let state = if on { "in effect" } else { "undone" };
            return Err(format!("change {n} is already {state}").into());
        }
        let diff: String =
            (self.db).query_row("select diff from change where n = ?", [n], |r| r.get(0))?;
        let diff: Diff = serde_json::from_str(&diff)?;
        let mut outcome = Outcome::default();
        let word = if on { "Redo" } else { "Undo" };
        let label = format!("{word}: {}", entry.label);
        let made = self.record(by, now, Some((&[n], on)), |book, _| {
            outcome = diff.apply(book, !on);
            Ok(label.clone())
        })?;
        let book = self.book()?;
        let mut ids = diff.touched();
        ids.retain(|id| book.get(id).is_some());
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
            Ok(Entry {
                n,
                at: r.get(1)?,
                by: r.get(2)?,
                label: r.get(3)?,
                on: match settled.get(&n) {
                    Some(on) => *on,
                    None => r.get::<_, String>(4)? == "on",
                },
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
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
        match (task.status, task.finished) {
            (Status::Done, None) => {
                task.finished = Some(now);
                task.finished_by = Some(by.to_string());
            }
            (Status::Todo | Status::Doing, Some(_)) => {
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
                created, created_by, changed, finished, finished_by, plan
         from task order by pos",
    )?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        let parse = |i| -> Result<serde_json::Value> { Ok(r.get::<_, String>(i)?.into()) };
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
                           created, created_by, changed, finished, finished_by, plan)
         values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         on conflict (id) do update set
            space = excluded.space, parent = excluded.parent, pos = excluded.pos,
            title = excluded.title, body = excluded.body, status = excluded.status,
            assignee = excluded.assignee, importance = excluded.importance,
            created = excluded.created, created_by = excluded.created_by,
            changed = excluded.changed, finished = excluded.finished,
            finished_by = excluded.finished_by, plan = excluded.plan",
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
