//! The list as Markdown, for whoever reads it without the command: for each
//! project `<project>/tasks.md` beside the database, as `list` prints it, and in
//! `<project>/notes/` what `show` prints of each task that says more. It is
//! written after every change and never read back.
//!
//! The folder is shared with Herdr and other tools. Nothing there is replaced or
//! removed but what starts with our first line.

use crate::book::{Book, Id, Slot};
use crate::ops;
use crate::pictures::Shelf;
use crate::store::{Result, Space};
use crate::{turn, waits};
use serde::{Deserialize, Serialize};
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{ErrorKind, Read, Write as _};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// How the first line of a list starts, and of a task's note.
const PROJECT: &str = "<!-- herdbook copy of project ";
const TASK: &str = "<!-- herdbook copy of task ";
const LIST: &str = "tasks.md";
const NOTES: &str = "notes";
/// Where a file is until all of it is there. One at a time writes.
const PART: &str = ".herdbook.part";
/// A file name can have 255 bytes, and `-id` goes after it.
const LONGEST: usize = 120;

/// What the copies may show otherwise after a change.
#[derive(Default)]
pub struct Touched {
    /// The spaces in which a line may read otherwise.
    spaces: HashSet<Id>,
    /// The tasks whose note may read otherwise, with the spaces they were or are
    /// in.
    notes: HashMap<Id, Vec<Id>>,
}

impl Touched {
    /// `ids` are the tasks that `before` and `after` differ in.
    pub fn of(before: &Book, after: &Book, ids: &[Id]) -> Self {
        // Who waits for whom, now and until now.
        let mut waiters: HashMap<Id, Vec<Id>> = HashMap::new();
        let now = after.walk();
        let now = now.iter().filter_map(|id| after.get(id));
        let was = ids.iter().filter_map(|id| before.get(id));
        for task in now.chain(was) {
            for other in &task.waits_for {
                let all = waiters.entry(other.clone()).or_default();
                all.push(task.id.clone());
            }
        }
        let books = [before, after];
        let ids: HashSet<&Id> = ids.iter().collect();
        // Their own lines, those under them, which move along, and those of what
        // waits for any of these.
        let mut lines: HashSet<Id> = HashSet::new();
        for &id in &ids {
            for book in books.iter().filter(|b| b.get(id).is_some()) {
                lines.extend(book.subtree(id));
            }
        }
        let held = lines.iter().filter_map(|id| waiters.get(id)).flatten();
        let held: Vec<_> = held.cloned().collect();
        lines.extend(held);
        // A note prints the task's line, and those of what it waits for and of
        // what it holds up.
        let mut notes = lines.clone();
        for id in &lines {
            notes.extend(waiters.get(id).into_iter().flatten().cloned());
            for task in books.iter().filter_map(|b| b.get(id)) {
                notes.extend(task.waits_for.iter().cloned());
            }
        }
        let spaces_of = |id: &Id| {
            let found = books.iter().filter_map(|b| b.space(id).cloned());
            found.collect::<Vec<_>>()
        };
        Self {
            spaces: lines.iter().flat_map(spaces_of).collect(),
            notes: (notes.into_iter())
                .map(|id| {
                    let spaces = spaces_of(&id);
                    (id, spaces)
                })
                .collect(),
        }
    }
}

pub enum Why {
    /// Tasks have changed.
    Change(Touched),
    /// Spaces have come, or changed their names or places. These they were.
    Spaces(Vec<Space>),
    /// All of it anew, for the first time and for repair.
    All,
}

/// What became of it.
#[derive(Default, Serialize)]
pub struct Report {
    pub copies: Vec<Copied>,
    /// What stays because it isn't ours.
    pub left: Vec<String>,
    pub failed: Vec<String>,
}

#[derive(Serialize)]
pub struct Copied {
    pub project: Id,
    pub name: String,
    pub file: PathBuf,
    /// Whether it read otherwise.
    pub wrote: bool,
}

impl Report {
    /// What to tell about it, if there is anything.
    pub fn said(&self) -> Option<String> {
        let failed = (!self.failed.is_empty()).then(|| {
            format!(
                "no copy of the list as Markdown: {}",
                self.failed.join("; ")
            )
        });
        let all: Vec<_> = failed.into_iter().chain(self.left.clone()).collect();
        (!all.is_empty()).then(|| all.join("; "))
    }
}

/// Where it is noted that a copy couldn't be written. While it is there, all of
/// it is due: the next one to have its turn takes it away, and writes all.
fn note(list: &Path) -> PathBuf {
    list.join("herdbook/markdown-failed")
}

/// Notes what failed, if anything did.
fn owe(list: &Path, report: &Report) {
    if let Some(said) = report.said().filter(|_| !report.failed.is_empty()) {
        let _ = fs::write(note(list), said);
    }
}

/// Why the last try failed, if it did.
pub fn trouble(list: &Path) -> Option<String> {
    fs::read_to_string(note(list)).ok()
}

/// Where each project's copy is, so that it can be taken along when the
/// project gets another name, or away when it is gone.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
struct Index {
    /// Something couldn't be written, so all of it is next time.
    #[serde(default)]
    stale: bool,
    projects: BTreeMap<Id, Kept>,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
struct Kept {
    folder: String,
    /// Whether we made these folders, and so may take them away again.
    made: bool,
    made_notes: bool,
}

const INDEX: &str = "markdown.json";

impl Index {
    fn read(list: &Path) -> Option<Self> {
        let text = fs::read_to_string(list.join("herdbook").join(INDEX)).ok()?;
        let mut index: Self = serde_json::from_str(&text).ok()?;
        // It only ever names folders in the list's folder.
        (index.projects).retain(|_, k| Path::new(&k.folder).file_name() == Some(k.folder.as_ref()));
        Some(index)
    }
}

/// Brings the copies up to date. One command at a time does, and reads the list
/// when it is its turn, so no older one is ever written over a newer one. One
/// that doesn't get its turn leaves the copies to the next.
pub fn write(
    list: &Path,
    why: Why,
    current: impl FnOnce() -> Result<(Book, Vec<Space>)>,
) -> Report {
    let mut report = Report::default();
    let shelf = Shelf::beside(list);
    let turn = fs::create_dir_all(shelf.folder())
        .and_then(|()| turn::take(&shelf.folder().join("markdown.lock")));
    let _turn = match turn {
        Ok(turn) => turn,
        Err(e) => {
            report.failed.push(e.to_string());
            // Whoever has the turn may have read the list before this change.
            owe(list, &report);
            return report;
        }
    };
    // Gone before the list is read: a note that comes from now on is about a
    // change that what is read may not have.
    let missed = fs::remove_file(note(list)).is_ok();
    let mut saved = Index::read(list);
    let mut new = saved.clone().unwrap_or_default();
    let all = matches!(why, Why::All) || missed || saved.as_ref().is_none_or(|i| i.stale);
    // Kept in the index until it is done, should this one not get to the end.
    if missed {
        new.stale = true;
        if save(&shelf, &new).is_ok() {
            saved = Some(new.clone());
        }
    }
    match current() {
        Ok((book, spaces)) => {
            let writer = Writer {
                list,
                shelf: Shelf::beside(list),
                book: &book,
                holds: OnceCell::new(),
            };
            writer.all(&spaces, why, all, &mut new, &mut report);
        }
        Err(e) => report.failed.push(e.to_string()),
    }
    new.stale = !report.failed.is_empty();
    if saved.as_ref() != Some(&new)
        && let Err(e) = save(&shelf, &new)
    {
        report.failed.push(e.to_string());
        // Without it the next change writes all of it too.
        let _ = fs::remove_file(shelf.folder().join(INDEX));
    }
    owe(list, &report);
    report
}

fn save(shelf: &Shelf, index: &Index) -> Result<()> {
    shelf.write(INDEX, &serde_json::to_string(index)?)
}

/// A project that has tasks.
struct Project<'a> {
    id: &'a str,
    name: &'a str,
    /// Its spaces that have any, the top one first.
    spaces: Vec<&'a Space>,
}

/// The space at the top of each space's project.
fn roots(spaces: &[Space]) -> HashMap<&str, &str> {
    (spaces.iter())
        .map(|s| (s.id.as_str(), ops::top(spaces, &s.id)))
        .collect()
}

fn projects<'a>(
    book: &Book,
    spaces: &'a [Space],
    roots: &HashMap<&'a str, &'a str>,
) -> Vec<Project<'a>> {
    let mut out: Vec<Project> = Vec::new();
    for space in spaces {
        if book.children(&Slot::Space(space.id.clone())).is_empty() {
            continue;
        }
        let top = roots[space.id.as_str()];
        match out.iter_mut().find(|p| p.id == top) {
            Some(project) => project.spaces.push(space),
            None => {
                let name = spaces.iter().find(|s| s.id == top).map(|s| s.name.as_str());
                out.push(Project {
                    id: top,
                    name: name.unwrap_or_default(),
                    spaces: vec![space],
                });
            }
        }
    }
    for project in &mut out {
        project.spaces.sort_by_key(|s| s.id != project.id);
    }
    out
}

/// What a project's folder is called: its name, without what a path is made of
/// or a file system wouldn't take.
fn folder_name(name: &str) -> String {
    let name: String = (name.chars())
        .map(|c| match c {
            '/' | '\\' | ':' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    // A dot at the start hides it, and "." and ".." are no names.
    let name = name.trim_matches(['.', ' ']);
    let mut end = name.len().min(LONGEST);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    let name = name[..end].trim_end_matches(['.', ' ']);
    if name.is_empty() {
        "project".into()
    } else {
        name.into()
    }
}

/// Its name, or where that is taken, its name with its ID.
fn names(project: &Project) -> Vec<String> {
    let plain = folder_name(project.name);
    let own = format!("{plain}-{}", project.id);
    // What the list's folder has of ours already.
    let low = plain.to_lowercase();
    let reserved = low == "herdbook" || low.starts_with("herdbook.db");
    let plain = Some(plain).filter(|_| !reserved);
    plain.into_iter().chain([own]).collect()
}

/// What is where a project's copy would be.
enum At {
    Nothing,
    Ours,
    /// The copy of another project.
    Another,
    Theirs(PathBuf),
}

fn at(list: &Path, folder: &str, project: &str, live: &HashSet<&str>) -> Result<At> {
    let path = list.join(folder);
    match kind(&path)? {
        None => return Ok(At::Nothing),
        Some(is) if !is.is_dir() => return Ok(At::Theirs(path)),
        Some(_) => {}
    }
    let file = path.join(LIST);
    Ok(match kind(&file)? {
        None => At::Nothing,
        Some(is) if is.is_file() => match marked(&file, PROJECT) {
            Some(id) if id != project && live.contains(id.as_str()) => At::Another,
            Some(_) => At::Ours,
            None => At::Theirs(file),
        },
        Some(_) => At::Theirs(file),
    })
}

/// What is at a path. A link is a link, and isn't followed.
fn kind(path: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(is) => Ok(Some(is)),
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Ok(None),
        Err(e) => Err(failed(path, &e)),
    }
}

/// Whose copy a file says it is, in its first line.
fn marked(file: &Path, mark: &str) -> Option<String> {
    let mut start = Vec::new();
    (fs::File::open(file).ok()?.take(64))
        .read_to_end(&mut start)
        .ok()?;
    let rest = start.strip_prefix(mark.as_bytes())?;
    let end = rest.iter().position(|b| *b == b'.')?;
    String::from_utf8(rest[..end].to_vec()).ok()
}

fn failed(path: &Path, why: &std::io::Error) -> Box<dyn std::error::Error> {
    format!("{}: {why}", path.display()).into()
}

fn theirs(path: &Path) -> String {
    format!("{} isn't Herdbook's, so it stays as it is", path.display())
}

/// Makes a folder that only you can read, and says whether it did.
fn folder_at(path: &Path) -> Result<bool> {
    match fs::DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::AlreadyExists && path.is_dir() => Ok(false),
        Err(e) => Err(failed(path, &e)),
    }
}

enum Put {
    Same,
    Written,
    Theirs,
}

/// Writes a file whole or not at all, and only if it would read otherwise.
fn put(folder: &Path, name: &str, text: &str, mark: &str) -> Result<Put> {
    let to = folder.join(name);
    match kind(&to)? {
        Some(is) if is.is_file() => {
            let same = is.len() == text.len() as u64
                && fs::read(&to).map_err(|e| failed(&to, &e))? == text.as_bytes();
            if same {
                return Ok(Put::Same);
            }
            if marked(&to, mark).is_none() {
                return Ok(Put::Theirs);
            }
        }
        Some(_) => return Ok(Put::Theirs),
        None => {}
    }
    let part = folder.join(PART);
    let _ = fs::remove_file(&part);
    let done = (|| {
        let mut options = fs::OpenOptions::new();
        let mut file = (options.write(true).create_new(true).mode(0o600)).open(&part)?;
        file.write_all(text.as_bytes())?;
        fs::rename(&part, &to)
    })();
    if let Err(e) = done {
        let _ = fs::remove_file(&part);
        return Err(failed(&to, &e));
    }
    Ok(Put::Written)
}

/// Removes a file if it says it is ours, and whose copy if that is asked.
fn remove_ours(file: &Path, mark: &str, of: Option<&str>) -> Result<()> {
    let ours = kind(file)?.is_some_and(|is| is.is_file())
        && marked(file, mark).is_some_and(|id| of.is_none_or(|of| of == id));
    if ours {
        fs::remove_file(file).map_err(|e| failed(file, &e))?;
    }
    Ok(())
}

/// Our notes in a folder, but for those in `keep`.
fn remove_notes(folder: &Path, keep: &HashSet<&str>) -> Result<()> {
    if !kind(folder)?.is_some_and(|is| is.is_dir()) {
        return Ok(());
    }
    for file in fs::read_dir(folder).map_err(|e| failed(folder, &e))? {
        let file = file.map_err(|e| failed(folder, &e))?.path();
        let stem = file.file_stem().and_then(|s| s.to_str());
        let is_note = file.extension().is_some_and(|e| e == "md");
        if is_note && !stem.is_some_and(|s| keep.contains(s)) {
            remove_ours(&file, TASK, None)?;
        }
    }
    Ok(())
}

/// Takes a copy away: what is ours in it, and the folders we made, if that
/// leaves them empty.
fn take_away(list: &Path, kept: &Kept) -> Result<()> {
    let folder = list.join(&kept.folder);
    if !kind(&folder)?.is_some_and(|is| is.is_dir()) {
        return Ok(());
    }
    let notes = folder.join(NOTES);
    remove_notes(&notes, &HashSet::new())?;
    remove_ours(&folder.join(LIST), PROJECT, None)?;
    let _ = fs::remove_file(folder.join(PART));
    let _ = fs::remove_file(notes.join(PART));
    // Neither goes while anything else is in it.
    if kept.made_notes {
        let _ = fs::remove_dir(&notes);
    }
    if kept.made {
        let _ = fs::remove_dir(&folder);
    }
    Ok(())
}

/// Whether two folders are one, as names that differ only in case are on a Mac.
fn one(a: &Path, b: &Path) -> bool {
    match (fs::metadata(a), fs::metadata(b)) {
        (Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(), b.ino()),
        _ => false,
    }
}

struct Writer<'a> {
    list: &'a Path,
    shelf: Shelf,
    book: &'a Book,
    /// What each task holds up, worked out once if a note is written.
    holds: OnceCell<HashMap<Id, Vec<Id>>>,
}

impl Writer<'_> {
    fn all(&self, spaces: &[Space], why: Why, all: bool, index: &mut Index, report: &mut Report) {
        let top = roots(spaces);
        let projects = projects(self.book, spaces, &top);
        let live: HashSet<&str> = projects.iter().map(|p| p.id).collect();
        // Which are written whole, which in part, and with which notes.
        let mut whole: HashSet<&str> = HashSet::new();
        let mut partly: HashSet<&str> = HashSet::new();
        let mut notes: HashMap<&str, BTreeSet<&str>> = HashMap::new();
        match &why {
            Why::All => {}
            Why::Change(touched) => {
                let found = touched.spaces.iter().filter_map(|s| top.get(s.as_str()));
                partly.extend(found);
                for (id, spaces) in &touched.notes {
                    for space in spaces.iter().chain(self.book.space(id)) {
                        if let Some(&project) = top.get(space.as_str()) {
                            notes.entry(project).or_default().insert(id);
                        }
                    }
                }
            }
            Why::Spaces(old) => {
                let top = roots(old);
                let before = self::projects(self.book, old, &top);
                let shape = |p: &Project| {
                    let spaces = p.spaces.iter().map(|s| (s.id.clone(), s.name.clone()));
                    (p.name.to_string(), spaces.collect::<Vec<_>>())
                };
                let differs = |p: &&Project| {
                    let was = before.iter().find(|q| q.id == p.id);
                    was.is_none_or(|was| shape(was) != shape(p))
                };
                whole.extend(projects.iter().filter(differs).map(|p| p.id));
            }
        }
        // Emptied, or a part of another project now.
        let gone = index
            .projects
            .keys()
            .filter(|id| !live.contains(id.as_str()));
        for id in gone.cloned().collect::<Vec<_>>() {
            match take_away(self.list, &index.projects[&id]) {
                Ok(()) => {
                    index.projects.remove(&id);
                }
                Err(e) => report.failed.push(e.to_string()),
            }
        }
        for project in &projects {
            let fits = index.projects.get(project.id).is_some_and(|kept| {
                let low = kept.folder.to_lowercase();
                names(project).iter().any(|n| n.to_lowercase() == low)
            });
            let whole = all || whole.contains(project.id);
            let notes = notes.get(project.id);
            if whole || !fits || partly.contains(project.id) || notes.is_some() {
                let done = self.one(project, whole, notes, &live, index, report);
                if let Err(e) = done {
                    report.failed.push(e.to_string());
                }
            }
        }
        if matches!(why, Why::All)
            && report.failed.is_empty()
            && let Err(e) = self.sweep(index)
        {
            report.failed.push(e.to_string());
        }
    }

    /// Writes one project's copy, with all its notes if `whole`.
    fn one(
        &self,
        project: &Project,
        whole: bool,
        notes: Option<&BTreeSet<&str>>,
        live: &HashSet<&str>,
        index: &mut Index,
        report: &mut Report,
    ) -> Result<()> {
        let was = index.projects.get(project.id).cloned();
        // The folder it has, while that fits its name, or else the first one of
        // its names that is free.
        let others: HashSet<String> = (index.projects.iter())
            .filter(|(id, _)| *id != project.id)
            .map(|(_, kept)| kept.folder.to_lowercase())
            .collect();
        let names = names(project);
        let mine = was.as_ref().map(|k| k.folder.clone()).filter(|folder| {
            let low = folder.to_lowercase();
            names.iter().any(|n| n.to_lowercase() == low)
        });
        let mut found = None;
        let mut passed = None;
        for name in mine.into_iter().chain(names) {
            if others.contains(&name.to_lowercase()) {
                continue;
            }
            match at(self.list, &name, project.id, live)? {
                At::Theirs(path) => passed = passed.or(Some(path)),
                At::Another => {}
                there => {
                    found = Some((name, matches!(there, At::Nothing)));
                    break;
                }
            }
        }
        let Some((folder, empty)) = found else {
            if let Some(path) = passed {
                let name = project.name;
                (report.left).push(format!("{}, and there is no copy of {name}", theirs(&path)));
            }
            return Ok(());
        };
        let moved = was.as_ref().is_none_or(|k| k.folder != folder);
        // Once, when it first has to go elsewhere. Not at every change.
        if let Some(path) = passed.filter(|_| moved || whole) {
            let (name, to) = (project.name, self.list.join(&folder));
            report.left.push(format!(
                "{}, and the copy of {name} is in {}",
                theirs(&path),
                to.display()
            ));
        }
        let path = self.list.join(&folder);
        let same = was.as_ref().filter(|_| !moved);
        let mut new = Kept {
            made: folder_at(&path)? || same.is_some_and(|k| k.made),
            made_notes: same.is_some_and(|k| k.made_notes),
            folder,
        };
        let whole = whole || moved || empty;
        let all: Vec<Id>;
        let ids: Vec<&str> = match whole {
            true => {
                all = (project.spaces.iter())
                    .flat_map(|s| self.book.children(&Slot::Space(s.id.clone())))
                    .flat_map(|id| self.book.subtree(id))
                    .collect();
                all.iter().map(String::as_str).collect()
            }
            false => notes.into_iter().flatten().copied().collect(),
        };
        let folder = path.join(NOTES);
        let here = |id: &str| {
            let space = self.book.space(id);
            space.is_some_and(|s| project.spaces.iter().any(|x| x.id == *s))
        };
        let texts: Vec<_> = (ids.iter())
            .map(|&id| (id, self.note(id).filter(|_| here(id))))
            .collect();
        let mut there = kind(&folder)?;
        if texts.iter().any(|(_, text)| text.is_some()) {
            match &there {
                None => {
                    new.made_notes |= folder_at(&folder)?;
                    there = kind(&folder)?;
                }
                Some(is) if !is.is_dir() => report.left.push(theirs(&folder)),
                Some(_) => {}
            }
        }
        // Not through a link.
        let can = there.is_some_and(|is| is.is_dir());
        let mut kept = HashSet::new();
        for (id, text) in &texts {
            let name = format!("{id}.md");
            match text {
                Some(text) if can => {
                    kept.insert(*id);
                    if let Put::Theirs = put(&folder, &name, text, TASK)? {
                        report.left.push(theirs(&folder.join(name)));
                    }
                }
                None if can => remove_ours(&folder.join(name), TASK, Some(id))?,
                _ => {}
            }
        }
        if whole {
            remove_notes(&folder, &kept)?;
        }
        // Last: while it is missing, the next time writes all of it anew.
        let file = path.join(LIST);
        match put(&path, LIST, &self.list_of(project)?, PROJECT)? {
            Put::Theirs => report.left.push(theirs(&file)),
            done => report.copies.push(Copied {
                project: project.id.into(),
                name: project.name.into(),
                file,
                wrote: matches!(done, Put::Written),
            }),
        }
        if let Some(old) = was.filter(|_| moved)
            && !one(&self.list.join(&old.folder), &path)
        {
            take_away(self.list, &old)?;
        }
        index.projects.insert(project.id.into(), new);
        Ok(())
    }

    /// What `list` prints of each of its spaces.
    fn list_of(&self, project: &Project) -> Result<String> {
        let mut out = format!(
            "{PROJECT}{}. Edits here are not picked up: change the list with the herdbook command. \
             What a task says, and what a question offers, is in notes/. -->\n",
            project.id
        );
        for space in &project.spaces {
            out += &format!("\n# {}\n", space.name);
            let slot = Slot::Space(space.id.clone());
            crate::print(&mut out, self.book, &slot, 0, None)?;
        }
        Ok(crate::safe(&out, false))
    }

    /// What `show` prints of a task that says more than its line does.
    fn note(&self, id: &str) -> Option<String> {
        let task = self.book.get(id)?;
        if task.body.is_none() && task.ask.is_none() {
            return None;
        }
        let holds = self.holds.get_or_init(|| {
            let mut all: HashMap<Id, Vec<Id>> = HashMap::new();
            for waiter in self.book.walk() {
                for other in waits::blocked_by(self.book, &waiter) {
                    all.entry(other).or_default().push(waiter.clone());
                }
            }
            all
        });
        let holds = holds.get(id).map_or(&[][..], Vec::as_slice);
        let held = waits::blocked_by(self.book, id);
        let mut out = format!(
            "{TASK}{id}. Edits here are not picked up: change it with the herdbook command. -->\n\n"
        );
        out += &crate::about(self.book, &self.shelf, task, &held, holds);
        Some(crate::safe(&out, false))
    }

    /// Copies of ours that no project has: left behind when something went
    /// wrong.
    fn sweep(&self, index: &Index) -> Result<()> {
        let used: HashSet<String> = (index.projects.values())
            .map(|k| k.folder.to_lowercase())
            .collect();
        for entry in fs::read_dir(self.list).map_err(|e| failed(self.list, &e))? {
            let entry = entry.map_err(|e| failed(self.list, &e))?;
            let Ok(folder) = entry.file_name().into_string() else {
                continue;
            };
            let file = entry.path().join(LIST);
            let stray = !used.contains(&folder.to_lowercase())
                && entry.file_type().is_ok_and(|t| t.is_dir())
                && kind(&file)?.is_some_and(|is| is.is_file())
                && marked(&file, PROJECT).is_some();
            if stray {
                take_away(
                    self.list,
                    &Kept {
                        folder,
                        made: true,
                        made_notes: true,
                    },
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    #[test]
    fn a_change_that_gave_up_is_written_by_the_next() {
        let dir = tempfile::tempdir().unwrap();
        let list = dir.path();
        let mut store = Store::in_memory().unwrap();
        let space = store.add_space("auth", None).unwrap();
        let mut add = |title: &str| {
            let slot = Slot::Space(space.clone());
            store
                .change("you", 1, |book, next| {
                    ops::add(book, next.id()?, slot, usize::MAX, title, "you", 1)
                })
                .unwrap();
            (store.book().unwrap(), store.spaces().unwrap())
        };
        let (then, now) = (add("First"), add("Late"));
        let read = || fs::read_to_string(list.join("auth/tasks.md")).unwrap();
        let change = || Why::Change(Touched::default());

        // One has its turn and has read the list. Now "Late" comes, and gives up.
        write(list, Why::All, || {
            let late = write(list, change(), || panic!("it has no turn"));
            assert_eq!(late.failed.len(), 1, "{:?}", late.failed);
            Ok(then)
        });
        assert!(!read().contains("Late"));
        assert!(
            trouble(list).is_some(),
            "the one that had its turn leaves it"
        );

        // The next one touches nothing there, and writes all of it anyway.
        write(list, change(), || Ok(now));
        assert!(read().contains("Late"));
        assert_eq!(trouble(list), None);
    }

    #[test]
    fn what_a_folder_is_called() {
        let long = "é".repeat(200);
        for (name, folder) in [
            ("auth", "auth"),
            ("Sign in / out", "Sign in - out"),
            ("a\\b:c", "a-b-c"),
            ("../../etc", "-..-etc"),
            ("..", "project"),
            (".hidden.", "hidden"),
            ("  \t ", "project"),
            ("a\nb", "a b"),
            (
                "\u{5de}\u{5e9}\u{5d9}\u{5de}\u{5d4} 2",
                "\u{5de}\u{5e9}\u{5d9}\u{5de}\u{5d4} 2",
            ),
            (long.as_str(), &long[..LONGEST]),
        ] {
            let found = folder_name(name);
            assert_eq!(found, folder, "{name:?}");
            assert_eq!(Path::new(&found).file_name().unwrap(), found.as_str());
        }
    }
}
