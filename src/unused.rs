//! Files that no text uses any more. What is dropped into a text is copied
//! beside the list (see `files` and `pictures`), and nothing removes it by
//! itself.
//!
//! A copy may go only if nothing names it. So all of the list's folder is read:
//! the list with its history, the backups, the drafts, the link previews and
//! whatever else is there, and what the panel keeps unsaved in the app's folder.
//! Every copy's name starts with a sum of what is in it, and that sum anywhere
//! keeps the file. So does anything that can't be read, since it could hold the
//! name.

use crate::pictures::Shelf;
use crate::store::{Result, Store};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::collections::HashSet;
use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DAY: i64 = 24 * 60 * 60 * 1000;
/// A text that is being written may not be kept anywhere yet. So a file that
/// came this recently stays.
const NEW: i64 = 7 * DAY;
/// Folders of Herdbook's own. It reads through them if they are links.
const PLACES: [&str; 5] = ["backups", "drafts", "links", "play", "tasks"];
const DATABASE: &[u8] = b"SQLite format 3\0";

/// A copy of what was dropped.
#[derive(Serialize)]
pub struct Dropped {
    pub name: String,
    pub bytes: u64,
    /// When it came here, in ms.
    pub added: i64,
    #[serde(skip)]
    sum: u64,
}

#[derive(Default, Serialize)]
pub struct Files {
    pub folder: PathBuf,
    /// How many copies there are, and what they take.
    pub files: usize,
    pub bytes: u64,
    /// How many of them something names.
    pub named: usize,
    /// How many nothing names that came in the last week.
    pub new: usize,
    /// What could go.
    pub unused: Vec<Dropped>,
    /// What went.
    pub removed: Vec<Dropped>,
    /// Why nothing may go, if something stands against it.
    pub doubts: Vec<String>,
    /// What should have gone and couldn't.
    pub failed: Vec<String>,
}

/// Looks for the sums of copies, sixteen hex digits, in what it is fed.
struct Seek {
    wanted: HashSet<u64>,
    found: HashSet<u64>,
    /// The last sixteen digits, and how many there were in a row.
    last: u64,
    run: usize,
}

impl Seek {
    fn new(wanted: impl Iterator<Item = u64>) -> Self {
        Self {
            wanted: wanted.collect(),
            found: HashSet::new(),
            last: 0,
            run: 0,
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            let Some(digit) = char::from(byte).to_digit(16) else {
                self.run = 0;
                continue;
            };
            self.last = self.last << 4 | u64::from(digit);
            self.run += 1;
            if self.run >= 16 && self.wanted.contains(&self.last) {
                self.found.insert(self.last);
            }
        }
    }

    /// What comes next is something else.
    fn end(&mut self) {
        self.run = 0;
    }
}

/// Where the panel keeps the texts and answers that were left without saving,
/// for as long as somebody likes: in the app's folder, beside the list. The
/// panel may also show a list that is elsewhere, so the usual app folder too.
pub fn panel(list: &Path, usual: Option<PathBuf>) -> Vec<PathBuf> {
    let own = list.parent().unwrap_or(list).to_path_buf();
    let mut all: Vec<_> = [Some(own), usual]
        .into_iter()
        .flatten()
        .map(|app| app.join("shared.json"))
        .collect();
    all.dedup();
    all
}

/// Looks for names in what the panel keeps.
fn unsaved(panel: &[PathBuf], seek: &mut Seek, doubts: &mut Vec<String>) {
    for file in panel {
        match kept(file) {
            Ok(all) => {
                seek.feed(&all);
                seek.end();
            }
            Err(e) => doubts.push(cant(file, &e)),
        }
    }
}

/// What such a file says, which is nothing if there is none.
fn kept(file: &Path) -> Result<Vec<u8>> {
    if fs::symlink_metadata(file).is_err_and(|e| e.kind() == ErrorKind::NotFound) {
        return Ok(Vec::new());
    }
    // Reading a pipe would never end.
    if !fs::metadata(file)?.is_file() {
        return Err("not a file".into());
    }
    let all = fs::read(file)?;
    // Half written, it may lack a name.
    serde_json::from_slice::<serde::de::IgnoredAny>(&all)?;
    Ok(all)
}

/// What there is, and what could go.
pub fn look(list: &Path, panel: &[PathBuf], now: i64) -> Result<Files> {
    let shelf = list.join("herdbook");
    let mut out = Files {
        folder: shelf.clone(),
        ..Files::default()
    };
    if fs::symlink_metadata(&shelf).is_ok_and(|is| is.is_symlink()) {
        let why = "is a link, and nothing is removed through one";
        out.doubts.push(format!("{} {why}", shelf.display()));
    }
    let copies = copies(list)?;
    out.files = copies.len();
    out.bytes = copies.iter().map(|c| c.bytes).sum();
    if copies.is_empty() {
        return Ok(out);
    }
    let mut seek = Seek::new(copies.iter().map(|c| c.sum));
    walk(list, &mut seek, &mut out.doubts);
    unsaved(panel, &mut seek, &mut out.doubts);
    for copy in copies {
        if seek.found.contains(&copy.sum) {
            out.named += 1;
        } else if copy.added > now - NEW {
            out.new += 1;
        } else {
            out.unused.push(copy);
        }
    }
    (out.unused).sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

/// Removes what could go, while nobody can save a text.
pub fn clean(list: &Path, panel: &[PathBuf], store: &mut Store, now: i64) -> Result<Files> {
    let mut out = look(list, panel, now)?;
    if !out.doubts.is_empty() || out.unused.is_empty() {
        return Ok(out);
    }
    store.locked(|db| {
        // What was saved, or left unsaved, while the folder was read.
        let mut seek = Seek::new(out.unused.iter().map(|c| c.sum));
        rows(db, &mut seek)?;
        unsaved(panel, &mut seek, &mut out.doubts);
        if !out.doubts.is_empty() {
            return Ok(());
        }
        for copy in std::mem::take(&mut out.unused) {
            let path = out.folder.join(&copy.name);
            // Nor what was dropped again in the meantime.
            let still =
                fs::symlink_metadata(&path).is_ok_and(|is| is.is_file() && added(&is) <= now - NEW);
            if seek.found.contains(&copy.sum) || !still {
                continue;
            }
            match fs::remove_file(&path) {
                Ok(()) => out.removed.push(copy),
                Err(e) => out.failed.push(cant(&path, &e)),
            }
        }
        Ok(())
    })?;
    Ok(out)
}

/// The copies beside the list: files with the names that only copies have. A
/// link with such a name isn't one.
fn copies(list: &Path) -> Result<Vec<Dropped>> {
    let shelf = Shelf::beside(list);
    let entries = match fs::read_dir(shelf.folder()) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(cant(shelf.folder(), &e).into()),
    };
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        // This doesn't follow a link.
        let is = entry.metadata()?;
        if !is.is_file() || !shelf.has(&name) {
            continue;
        }
        let sum = u64::from_str_radix(&name[..16], 16)?;
        out.push(Dropped {
            bytes: is.len(),
            added: added(&is),
            name,
            sum,
        });
    }
    Ok(out)
}

/// The latest of its times. A copy can keep when its original was written, so
/// that alone says nothing about when it came.
fn added(is: &Metadata) -> i64 {
    let ms = |time: io::Result<SystemTime>| {
        let since = time.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        since.map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
    };
    let changed = is.ctime().saturating_mul(1000);
    ms(is.modified()).max(ms(is.created())).max(changed)
}

fn cant(path: &Path, why: &dyn std::fmt::Display) -> String {
    format!("{}: {why}", path.display())
}

/// Reads every file in the list's folder, and notes what can't be read.
fn walk(list: &Path, seek: &mut Seek, doubts: &mut Vec<String>) {
    let shelf = list.join("herdbook");
    let mut next = vec![list.to_path_buf()];
    let mut seen = HashSet::new();
    while let Some(folder) = next.pop() {
        let entries =
            fs::read_dir(&folder).and_then(|all| all.collect::<io::Result<Vec<fs::DirEntry>>>());
        let entries = match entries {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => {
                doubts.push(cant(&folder, &e));
                continue;
            }
        };
        for entry in entries {
            let path = entry.path();
            match what(&path, &shelf) {
                Ok(Some(is)) if is.is_dir() => {
                    if seen.insert((is.dev(), is.ino())) {
                        next.push(path);
                    }
                }
                // Not a socket or a pipe: reading one can take forever.
                Ok(Some(is)) if is.is_file() => {
                    if let Err(e) = read(&path, &shelf, seek)
                        // One that went meanwhile names nothing.
                        && !fs::symlink_metadata(&path)
                            .is_err_and(|e| e.kind() == ErrorKind::NotFound)
                    {
                        doubts.push(cant(&path, &e));
                    }
                }
                Ok(_) => {}
                Err(doubt) => doubts.push(doubt),
            }
        }
    }
}

/// What is at a path, or None where it is left out.
fn what(path: &Path, shelf: &Path) -> std::result::Result<Option<Metadata>, String> {
    let is = match fs::symlink_metadata(path) {
        Ok(is) => is,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(cant(path, &e)),
    };
    if !is.is_symlink() {
        return Ok(Some(is));
    }
    // Links are followed only where Herdbook reads through them itself.
    if !path.starts_with(shelf) {
        return Ok(None);
    }
    let place = path == shelf
        || path.parent() == Some(shelf)
            && (path.file_name()).is_some_and(|name| PLACES.iter().any(|p| name == *p));
    match fs::metadata(path) {
        Ok(to) if to.is_file() || place => Ok(Some(to)),
        // Such as backups on a disk that isn't there now.
        Err(e) if place => Err(cant(path, &e)),
        _ => Ok(None),
    }
}

/// Feeds a file to the search. A database is asked for its rows: a long text is
/// split up in the file, and a name in it may be too.
fn read(path: &Path, shelf: &Path, seek: &mut Seek) -> Result<()> {
    let mut file = File::open(path)?;
    let mut chunk = Vec::new();
    (&mut file).take(16).read_to_end(&mut chunk)?;
    // A backup that doesn't start as one is broken, and will say so.
    let backup = path.starts_with(shelf) && path.extension().is_some_and(|e| e == "db");
    if chunk == DATABASE || backup {
        let how = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = Connection::open_with_flags(path, how)?;
        db.busy_timeout(Duration::from_secs(10))?;
        return rows(&db, seek);
    }
    seek.feed(&chunk);
    chunk.resize(1 << 16, 0);
    loop {
        match file.read(&mut chunk)? {
            0 => break,
            n => seek.feed(&chunk[..n]),
        }
    }
    seek.end();
    Ok(())
}

/// Every value of every table, of whatever version the list is.
fn rows(db: &Connection, seek: &mut Seek) -> Result<()> {
    let tables: Vec<String> = db
        .prepare("select name from sqlite_master where type = 'table'")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for table in tables {
        let mut q = db.prepare(&format!("select * from \"{}\"", table.replace('"', "\"\"")))?;
        let columns = q.column_count();
        let mut rows = q.query([])?;
        while let Some(row) = rows.next()? {
            for i in 0..columns {
                if let ValueRef::Text(bytes) | ValueRef::Blob(bytes) = row.get_ref(i)? {
                    seek.feed(bytes);
                    seek.end();
                }
            }
        }
    }
    Ok(())
}

/// How many days later than it is a test says it is. A test can't make a file
/// old, since the system notes when it came. Only a debug build listens.
pub fn later() -> i64 {
    let said = std::env::var("HERDBOOK_DAYS_LATER").ok();
    let days = said.filter(|_| cfg!(debug_assertions));
    days.and_then(|d| d.parse::<i64>().ok()).unwrap_or(0) * DAY
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", bytes.div_ceil(1024)),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

impl Files {
    /// What `herdbook files` prints.
    pub fn shown(&self, clean: bool, now: i64) -> String {
        if self.files == 0 {
            return "No files are copied beside the list\n".into();
        }
        let mut out = format!(
            "{} beside the list, {}, in {}\n{} named somewhere, {} more from the last week\n",
            match self.files {
                1 => "1 file".into(),
                n => format!("{n} files"),
            },
            size(self.bytes),
            self.folder.display(),
            self.named,
            self.new,
        );
        let (all, what) = match clean {
            true => (&self.removed, "Removed"),
            false => (&self.unused, "Could go:"),
        };
        if all.is_empty() {
            out += if clean {
                "Nothing to remove\n"
            } else {
                "Nothing could go\n"
            };
        } else {
            let bytes = all.iter().map(|c| c.bytes).sum();
            out += &format!("{what} {}, {}\n", all.len(), size(bytes));
            for copy in all {
                let days = (now - copy.added).max(0) / DAY;
                out += &format!("{:>9}  {days:>4} days  {}\n", size(copy.bytes), copy.name);
            }
        }
        for why in &self.failed {
            out += &format!("Not removed: {why}\n");
        }
        if !self.doubts.is_empty() {
            out += "Nothing is removed, since this could name any of them:\n";
            for doubt in &self.doubts {
                out += &format!("  {doubt}\n");
            }
        } else if !clean && !all.is_empty() {
            out += "`herdbook files --clean` removes what could go\n";
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finding_a_sum() {
        let sum = 0x0123_4567_89ab_cdef;
        let found = |parts: &[&str]| {
            let mut seek = Seek::new([sum].into_iter());
            for part in parts {
                seek.feed(part.as_bytes());
            }
            !seek.found.is_empty()
        };
        for yes in [
            "0123456789abcdef",
            "![](/a/0123456789abcdef-8x4.png)",
            // In a longer run of digits, and in capitals: when in doubt.
            "ff0123456789abcdef00",
            "0123456789ABCDEF",
        ] {
            assert!(found(&[yes]), "{yes}");
        }
        assert!(found(&["x0123456", "789abcdef y"]), "cut in two");
        for no in ["0123456789abcde", "0123456 789abcdef", "0123456789abcdee"] {
            assert!(!found(&[no]), "{no}");
        }
    }

    #[test]
    fn sizes() {
        for (bytes, said) in [
            (0, "0 B"),
            (1023, "1023 B"),
            (1024, "1 KB"),
            (1025, "2 KB"),
            (3 * 1024 * 1024 / 2, "1.5 MB"),
        ] {
            assert_eq!(size(bytes), said);
        }
    }
}
