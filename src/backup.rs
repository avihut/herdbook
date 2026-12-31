//! A copy of the whole database for each day on which the list changed, the last
//! 14 of them, and going back to one.
//!
//! The command makes it before the first change of the day, and before a new
//! version of Herdbook changes how the list is kept, so there is nothing
//! that has to run by itself. Each copy is the database as it was then, history
//! and all. Going back takes only the list from it, as one change that can be
//! undone. What agents were told stays as it is, or one would hear an old answer
//! again.

use crate::book::{Book, Id, Status, Task};
use crate::diff::Diff;
use crate::store::{Result, Store};
use crate::turn;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use serde_json::json;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

const KEPT: usize = 14;

fn folder(list: &Path) -> PathBuf {
    list.join("herdbook/backups")
}

/// Where it is noted that no copy could be made, until one can.
fn note(list: &Path) -> PathBuf {
    list.join("herdbook/backup-failed")
}

/// Makes today's copy if there is none. Without one the change still goes
/// through: what to say about it is returned, and noted beside the list so that
/// the panel says it too.
pub fn keep(db: &Connection, list: &Path, now: i64) -> Option<String> {
    match today(db, &folder(list), now) {
        Ok(made) => {
            if made {
                let _ = fs::remove_file(note(list));
            }
            None
        }
        Err(e) => {
            let said = format!("no backup of the list: {e}");
            let _ = fs::create_dir_all(list.join("herdbook"));
            let _ = fs::write(note(list), &said);
            // One that only took its time may have made it by now.
            let made = day(db, now).is_ok_and(|day| {
                let file = folder(list).join(format!("{day}.db"));
                file.is_file()
            });
            if made {
                let _ = fs::remove_file(note(list));
                return None;
            }
            Some(said)
        }
    }
}

/// Why there was no copy, if the last try failed.
pub fn trouble(list: &Path) -> Option<String> {
    fs::read_to_string(note(list)).ok()
}

/// The day this is where the person is.
fn day(db: &Connection, now: i64) -> Result<String> {
    Ok(db.query_row(
        "select date(?, 'unixepoch', 'localtime')",
        [now / 1000],
        |r| r.get(0),
    )?)
}

/// Says whether it made one.
fn today(db: &Connection, folder: &Path, now: i64) -> Result<bool> {
    let day = day(db, now)?;
    let file = folder.join(format!("{day}.db"));
    if file.exists() {
        return Ok(false);
    }
    if let Some(parent) = folder.parent() {
        fs::create_dir_all(parent)?;
    }
    if !folder.is_dir() {
        fs::create_dir(folder).or_else(|e| match folder.is_dir() {
            true => Ok(()),
            false => Err(e),
        })?;
    }
    only_yours(folder, 0o700)?;
    // Of two commands at once one makes it, and the other waits until it is
    // there, so that neither changes the list before. It doesn't wait for one
    // that is stopped, see `turn`.
    let _turn = turn::take(&folder.join(".lock"))?;
    if file.exists() {
        return Ok(false);
    }
    // It has its name only once it is whole.
    let part = folder.join(format!(".{day}.part"));
    let _ = fs::remove_file(&part);
    let made = (|| -> Result<()> {
        let to = part.to_str().ok_or("the folder's name isn't UTF-8")?;
        db.execute("vacuum into ?", [to])?;
        only_yours(&part, 0o600)?;
        File::open(&part)?.sync_all()?;
        fs::rename(&part, &file)?;
        Ok(())
    })();
    if let Err(e) = made {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    // Only old copies go. That one of them stays on is no failure.
    for old in days(folder).into_iter().skip(KEPT) {
        let _ = fs::remove_file(folder.join(format!("{old}.db")));
    }
    Ok(true)
}

#[cfg(unix)]
fn only_yours(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    Ok(fs::set_permissions(path, fs::Permissions::from_mode(mode))?)
}

#[cfg(not(unix))]
fn only_yours(_: &Path, _: u32) -> Result<()> {
    Ok(())
}

fn is_day(text: &str) -> bool {
    let shape = text.bytes().enumerate().all(|(i, b)| match i {
        4 | 7 => b == b'-',
        _ => b.is_ascii_digit(),
    });
    text.len() == 10 && shape
}

/// The days there is a copy of, newest first.
fn days(folder: &Path) -> Vec<String> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut days: Vec<_> = files
        .filter_map(|f| {
            let name = f.file_name().into_string().ok()?;
            let day = name.strip_suffix(".db")?;
            is_day(day).then(|| day.to_string())
        })
        .collect();
    days.sort_by(|a, b| b.cmp(a));
    days
}

#[derive(Debug, Serialize)]
pub struct Backup {
    pub day: String,
    /// How many tasks it has, and how many of them aren't finished. None if it
    /// can't be read.
    pub tasks: Option<usize>,
    pub open: Option<usize>,
}

/// Every copy there is, newest first.
pub fn all(list: &Path) -> Vec<Backup> {
    let folder = folder(list);
    let count = |day: &str| -> Result<(usize, usize)> {
        let file = folder.join(format!("{day}.db"));
        let db = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let (all, open): (i64, i64) = db.query_row(
            "select count(*), count(*) filter (where status not in ('done', 'dropped')) from task",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok((usize::try_from(all)?, usize::try_from(open)?))
    };
    (days(&folder).into_iter())
        .map(|day| {
            let count = count(&day).ok();
            Backup {
                tasks: count.map(|c| c.0),
                open: count.map(|c| c.1),
                day,
            }
        })
        .collect()
}

/// The list as it was in the copy of this day. A copy of an older version is
/// brought up to date first, in memory: the file stays as it is.
pub fn read(list: &Path, day: &str) -> Result<Book> {
    let file = folder(list).join(format!("{day}.db"));
    if !is_day(day) || !file.is_file() {
        return Err(format!("no backup of {day}. `herdbook backups` lists them").into());
    }
    let mut copy = Connection::open_in_memory()?;
    copy.restore(
        rusqlite::MAIN_DB,
        &file,
        None::<fn(rusqlite::backup::Progress)>,
    )
    .map_err(|e| format!("the backup of {day} can't be read: {e}"))?;
    Store::with(copy)?.book()
}

/// What the list becomes when it goes back from `now` to `then`: the list as it
/// was, but a task that reads the same stays as it is.
pub fn back(now: &Book, then: &Book) -> Book {
    let mut out = then.clone();
    for id in then.walk() {
        let (Some(is), Some(was)) = (now.get(&id), then.get(&id)) else {
            continue;
        };
        // When and by whom isn't something to go back to.
        let mut like = was.clone();
        like.created = is.created;
        like.created_by.clone_from(&is.created_by);
        like.changed = is.changed;
        if like.status.finished() && is.status.finished() {
            like.finished = is.finished;
            like.finished_by.clone_from(&is.finished_by);
        }
        if like == *is
            && let Some(task) = out.get_mut(&id)
        {
            *task = is.clone();
        }
    }
    out
}

/// What `herdbook backups` prints.
pub fn shown(all: &[Backup], json: bool) -> Result<String> {
    if json {
        return Ok(format!("{}\n", json!({ "backups": all })));
    }
    if all.is_empty() {
        return Ok("No backups yet. The first change of a day makes one.\n".into());
    }
    let mut out = String::new();
    for backup in all {
        match (backup.tasks, backup.open) {
            (Some(tasks), Some(open)) => {
                let s = if tasks == 1 { "" } else { "s" };
                writeln!(out, "{}  {tasks} task{s}, {open} open", backup.day)?;
            }
            _ => writeln!(out, "{}  can't be read", backup.day)?,
        }
    }
    Ok(out)
}

/// One task that going back would change.
#[derive(Debug, PartialEq, Serialize)]
pub struct Change {
    pub what: What,
    pub id: Id,
    pub title: String,
    /// What it gets back, in words.
    pub detail: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    /// It wasn't there yet.
    Remove,
    /// It was there.
    Add,
    Edit,
    Move,
}

/// As many as a preview names one by one.
const NAMED: usize = 30;

#[derive(Debug, Default, Serialize)]
pub struct Preview {
    pub changes: Vec<Change>,
    /// The numbers of the questions whose answer is taken back or changed,
    /// where an agent asked and so hears of it.
    pub answers: Vec<i64>,
}

impl Preview {
    /// "2 removed, 1 changed", or nothing if it is as it was then.
    pub fn tally(&self) -> String {
        let words = [
            (What::Add, "brought back"),
            (What::Remove, "removed"),
            (What::Edit, "changed"),
            (What::Move, "moved"),
        ];
        let parts = words.iter().filter_map(|(what, word)| {
            let n = self.changes.iter().filter(|c| c.what == *what).count();
            (n > 0).then(|| format!("{n} {word}"))
        });
        parts.collect::<Vec<_>>().join(", ")
    }

    /// What `herdbook restore` prints before it does anything.
    pub fn shown(&self, day: &str, json: bool) -> Result<String> {
        if json {
            let mut out = serde_json::to_value(self)?;
            out["day"] = day.into();
            out["tally"] = self.tally().into();
            return Ok(format!("{out}\n"));
        }
        if self.changes.is_empty() {
            return Ok("The list reads as it did then: nothing to change\n".into());
        }
        let mut out = format!("Going back to the backup of {day}: {}\n", self.tally());
        for change in self.changes.iter().take(NAMED) {
            let what = match change.what {
                What::Add => "brought back",
                What::Remove => "removed",
                What::Edit => "changed",
                What::Move => "moved",
            };
            write!(out, "{what:<14}“{}”", change.title)?;
            if !change.detail.is_empty() {
                write!(out, ": {}", change.detail.join(", "))?;
            }
            out.push('\n');
        }
        if let Some(more) = self.changes.len().checked_sub(NAMED).filter(|n| *n > 0) {
            writeln!(out, "and {more} more")?;
        }
        if !self.answers.is_empty() {
            let s = if self.answers.len() == 1 { "" } else { "s" };
            let nums: Vec<_> = self.answers.iter().map(|n| format!("#{n}")).collect();
            writeln!(
                out,
                "This changes or takes back the answer{s} of {}, and who asked hears of that.",
                nums.join(", ")
            )?;
        }
        writeln!(
            out,
            "Nothing is changed yet. `herdbook restore {day} --yes` does it, and `herdbook undo` takes it back."
        )?;
        Ok(out)
    }
}

/// What turning `now` into `target` comes to, said for each task.
pub fn preview(now: &Book, target: &Book) -> Preview {
    let diff = Diff::between(now, target);
    let [added, removed, moved, edited] = diff.parts();
    let title = |book: &Book, id: &str| book.get(id).map_or_else(String::new, |t| t.title.clone());
    let change = |what, book: &Book, id: &Id, detail| Change {
        what,
        id: id.clone(),
        title: title(book, id),
        detail,
    };
    let mut out = Preview::default();
    for id in added {
        out.changes.push(change(What::Add, target, id, Vec::new()));
    }
    for id in removed {
        out.changes.push(change(What::Remove, now, id, Vec::new()));
    }
    for id in edited {
        let (Some(is), Some(then)) = (now.get(id), target.get(id)) else {
            continue;
        };
        out.changes
            .push(change(What::Edit, now, id, detail(is, then)));
    }
    for id in moved {
        out.changes.push(change(What::Move, now, id, Vec::new()));
    }
    for id in now.walk() {
        let Some(is) = now.get(&id).filter(|t| t.answer.is_some()) else {
            continue;
        };
        // Nothing is said of one that is deleted, or closed without an answer.
        let heard = target.get(&id).is_some_and(|then| {
            then.answer != is.answer && (then.answer.is_some() || !then.status.finished())
        });
        if let Some(ask) = is.ask.as_ref().filter(|ask| heard && ask.by != "you") {
            out.answers.push(ask.num);
        }
    }
    out
}

fn status(status: Status) -> &'static str {
    match status {
        Status::Todo => "to do",
        Status::Doing => "in progress",
        Status::Waiting => "waiting on you",
        Status::Landed => "landed",
        Status::Parked => "parked",
        Status::Done => "done",
        Status::Dropped => "dropped",
    }
}

/// What a task that reads differently gets back.
fn detail(is: &Task, then: &Task) -> Vec<String> {
    let mut out = Vec::new();
    if is.title != then.title {
        out.push(format!("called “{}”", then.title));
    }
    if is.status != then.status {
        out.push(status(then.status).to_string());
    }
    if is.assignee != then.assignee {
        out.push(match &then.assignee {
            Some(name) => format!("assigned to {name}"),
            None => "assigned to nobody".into(),
        });
    }
    if is.importance != then.importance {
        out.push(format!("{:?} importance", then.importance).to_lowercase());
    }
    if is.labels != then.labels {
        out.push(match then.labels.as_slice() {
            [] => "without labels".into(),
            labels => format!("labeled {}", labels.join(", ")),
        });
    }
    if is.waits_for != then.waits_for {
        out.push("what it waits for".into());
    }
    if is.body != then.body {
        out.push("its text".into());
    }
    if is.ask != then.ask || is.assumed != then.assumed {
        out.push("its question".into());
    }
    if is.answer != then.answer {
        out.push(match &then.answer {
            Some(answer) => format!("answered “{}”", answer.gist()),
            None => "without an answer".into(),
        });
    }
    if is.plan != then.plan {
        out.push("its row of the plan".into());
    }
    out
}
