mod book;
mod diff;
mod herdr;
mod ops;
mod plan;
mod store;

use book::{Book, Id, Importance, Slot, Status};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use std::cell::OnceCell;
use std::fmt::Write as _;
use std::io::{IsTerminal, Read, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};
use store::{HerdrSpace, Result, Space, Stepped, Store};

/// A nested task list for the Herdr desktop app, shared by you and your agents.
#[derive(Parser)]
#[command(version, arg_required_else_help = true)]
struct Cli {
    /// The space to work in: a name or an id [default: the one this terminal is in]
    #[arg(long, global = true, env = "HERDBOOK_SPACE")]
    space: Option<String>,

    /// Who is making the change [default: the agent in this terminal, or you]
    #[arg(long = "as", global = true, env = "HERDBOOK_AS", value_name = "NAME")]
    by: Option<String>,

    /// Print JSON
    #[arg(long, global = true)]
    json: bool,

    /// With --json: also print every list as it is now, to save a second call
    #[arg(long, global = true, requires = "json", hide = true)]
    with_list: bool,

    /// Where the list is kept
    #[arg(long, global = true, env = "HERDBOOK_DIR", hide = true)]
    dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show the tasks of this space
    #[command(visible_alias = "ls")]
    List {
        /// Show every space
        #[arg(long)]
        all: bool,
    },
    /// Show one task with its text
    Show { id: Id },
    /// Add a task
    Add {
        #[arg(required_unless_present = "plan")]
        title: Vec<String>,
        /// Link it to this row of the plan, and take the row's title if you give none
        #[arg(long, value_name = "ROW")]
        plan: Option<String>,
        /// The plan's repository, as in `herdbook plan`
        #[arg(long, value_name = "FOLDER", requires = "plan")]
        repo: Vec<PathBuf>,
        /// Put it under this task
        #[arg(long, value_name = "ID", conflicts_with_all = ["before", "after"])]
        under: Option<Id>,
        #[arg(long, value_name = "ID", conflicts_with = "after")]
        before: Option<Id>,
        #[arg(long, value_name = "ID")]
        after: Option<Id>,
    },
    /// Mark a task as in progress
    Start { id: Id },
    /// Finish a task, and everything under it
    Done { id: Id },
    /// Mark a task as to do again
    Reopen { id: Id },
    /// Change a task's title
    Edit {
        id: Id,
        #[arg(required = true)]
        title: Vec<String>,
    },
    /// Replace a task's text with what is piped in. Nothing piped in clears it
    Body { id: Id },
    /// Give a task to someone. Without a name, to nobody
    Assign { id: Id, name: Option<String> },
    /// Set how important a task is
    Importance { id: Id, level: Importance },
    /// Move a task, with everything under it. Without a place, to the end of --space
    Move {
        id: Id,
        /// Make it the last one under this task
        #[arg(long, value_name = "ID", conflicts_with_all = ["before", "after"])]
        under: Option<Id>,
        #[arg(long, value_name = "ID", conflicts_with = "after")]
        before: Option<Id>,
        #[arg(long, value_name = "ID")]
        after: Option<Id>,
    },
    /// Delete a task, and everything under it
    #[command(visible_alias = "rm")]
    Remove { id: Id },
    /// Take back your latest change. Never touches anybody else's
    Undo {
        /// Every change you made without a pause of 10 seconds
        #[arg(long)]
        run: bool,
        /// Only this change, by its number in the history
        #[arg(long, value_name = "N", conflicts_with = "run")]
        only: Option<i64>,
    },
    /// Bring back what you undid last
    Redo {
        /// Everything you undid that was made without a pause
        #[arg(long)]
        run: bool,
        /// Only this change, by its number in the history
        #[arg(long, value_name = "N", conflicts_with = "run")]
        only: Option<i64>,
    },
    /// Show every change, newest first
    History {
        #[arg(long, short = 'n', default_value_t = 20)]
        limit: usize,
    },
    /// Show the project's plan: the checklist in docs/plan.md, as it is on the main branch
    Plan {
        /// Show all that this row says: its ID, or what follows ^
        row: Option<String>,
        /// Also show what is finished
        #[arg(long)]
        all: bool,
        /// The plan's repository: any folder in it. The first of several that has a plan counts [default: this folder]
        #[arg(long, value_name = "FOLDER")]
        repo: Vec<PathBuf>,
        /// With --json: say only "same" if the plan is still this version
        #[arg(long, value_name = "ID", hide = true)]
        have: Option<String>,
    },
    /// Show the spaces, or add one
    Spaces {
        /// Add a space with this name
        #[arg(long, value_name = "NAME")]
        add: Option<String>,
        /// Put it under this space, so both are one project
        #[arg(long, value_name = "SPACE", requires = "add")]
        under: Option<String>,
        /// Take over Herdr's spaces: a JSON array of {id, name, parent}
        #[arg(long, value_name = "JSON", conflicts_with = "add")]
        sync: Option<String>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let json = cli.json;
    let done = match run(cli) {
        Ok(text) => {
            // `herdbook list | head` closes the pipe on us. That is no failure.
            match std::io::stdout()
                .lock()
                .write_all(safe(&text, json).as_bytes())
            {
                Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(e.into()),
                _ => Ok(()),
            }
        }
        Err(e) => Err(e),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if json => {
            println!(
                "{}",
                safe(&json!({ "error": e.to_string() }).to_string(), json)
            );
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("herdbook: {}", safe(&e.to_string(), json));
            ExitCode::FAILURE
        }
    }
}

/// Tasks can carry text from anywhere. None of it may steer the terminal.
fn safe(text: &str, json: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\n' | '\t' => out.push(c),
            // Only ever inside a string, where the escape means the same.
            c if c.is_control() && json => out += &format!("\\u{:04x}", u32::from(c)),
            c if c.is_control() => out.push('\u{fffd}'),
            c => out.push(c),
        }
    }
    out
}

struct Context {
    space: Option<String>,
    by: Option<String>,
    here: OnceCell<Option<herdr::Here>>,
}

impl Context {
    /// Asks Herdr at most once, and only when the answer is needed.
    fn here(&self) -> Option<&herdr::Here> {
        self.here.get_or_init(herdr::here).as_ref()
    }

    fn by(&self) -> String {
        (self.by.clone())
            .or_else(|| self.here()?.agent.clone())
            .map(|name| ops::one_line(&name))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "you".into())
    }

    fn space(&self, store: &mut Store) -> Result<Id> {
        if let Some(wanted) = &self.space {
            return Ok(pick(&store.spaces()?, wanted)?.id.clone());
        }
        let here = self
            .here()
            .ok_or("not in a Herdr terminal, so say which space with --space")?;
        let find = |spaces: Vec<Space>| {
            let mut spaces = spaces.into_iter();
            spaces.find(|s| s.herdr.as_ref() == Some(&here.id) && s.name == here.space)
        };
        if let Some(space) = find(store.spaces()?) {
            return Ok(space.id);
        }
        store.sync_spaces(&[HerdrSpace {
            id: here.id.clone(),
            name: here.space.clone(),
            parent: None,
        }])?;
        Ok(find(store.spaces()?).ok_or("this space has gone")?.id)
    }
}

fn pick<'a>(spaces: &'a [Space], wanted: &str) -> Result<&'a Space> {
    let is = |s: &&Space| s.id == wanted || s.herdr.as_deref() == Some(wanted);
    if let Some(space) = spaces.iter().find(is) {
        return Ok(space);
    }
    let named: Vec<_> = spaces.iter().filter(|s| s.name == wanted).collect();
    match named[..] {
        [space] => Ok(space),
        [] => Err(format!(
            "no space called {wanted}. `herdbook spaces` lists them, and `herdbook spaces --add {wanted}` adds one"
        )
        .into()),
        _ => Err(format!(
            "{} spaces are called {wanted}. Use an id from `herdbook spaces`",
            named.len()
        )
        .into()),
    }
}

/// What to print.
fn run(cli: Cli) -> Result<String> {
    if let Cmd::Plan {
        row,
        all,
        repo,
        have,
    } = cli.command
    {
        return show_plan(row, all, repo, have, cli.json);
    }
    let mut store = Store::open(&dir(cli.dir)?.join("herdbook.db"))?;
    let at = Context {
        space: cli.space,
        by: cli.by,
        here: OnceCell::new(),
    };
    let now = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
    let mut out = String::new();

    // Every command below this match changes the list.
    let mut new = None;
    let entry = match cli.command {
        Cmd::List { all } => {
            let only = if all {
                None
            } else {
                Some(at.space(&mut store)?)
            };
            if cli.json {
                let lists = lists(&store, only.as_ref())?;
                writeln!(out, "{}", json!({ "spaces": lists }))?;
            } else {
                let (book, spaces) = (store.book()?, store.spaces()?);
                let mut gap = "";
                for space in spaces {
                    if only.as_ref().is_none_or(|id| *id == space.id) {
                        writeln!(out, "{gap}# {}", space.name)?;
                        print(&mut out, &book, &Slot::Space(space.id), 0)?;
                        gap = "\n";
                    }
                }
            }
            return Ok(out);
        }
        Cmd::Show { id } => {
            let book = store.book()?;
            let task = book.get(&id).ok_or_else(|| ops::missing(&id))?;
            if cli.json {
                writeln!(out, "{}", serde_json::to_string(task)?)?;
            } else {
                writeln!(out, "{}", line(&book, &id))?;
                if let Some(body) = &task.body {
                    writeln!(out, "\n{}", body.trim_end())?;
                }
            }
            return Ok(out);
        }
        Cmd::History { limit } => {
            let entries = store.history()?;
            let shown = &entries[..limit.min(entries.len())];
            if cli.json {
                writeln!(out, "{}", serde_json::to_string(shown)?)?;
            } else {
                for e in shown {
                    let undone = if e.on { "" } else { "  (undone)" };
                    writeln!(
                        out,
                        "{:>5}  {:>4}  {}  {}{undone}",
                        e.n,
                        ago(now - e.at),
                        e.by,
                        e.label
                    )?;
                }
            }
            return Ok(out);
        }
        Cmd::Spaces { add, under, sync } => {
            if let Some(name) = add {
                let spaces = store.spaces()?;
                let parent = under
                    .map(|p| pick(&spaces, &p).map(|s| s.id.clone()))
                    .transpose()?;
                store.add_space(&ops::title(&name)?, parent.as_deref())?;
            }
            if let Some(json) = sync {
                let mut spaces: Vec<HerdrSpace> = serde_json::from_str(&json)?;
                for space in &mut spaces {
                    space.name = ops::one_line(&space.name);
                }
                store.sync_spaces(&spaces)?;
            }
            let spaces = store.spaces()?;
            if cli.json {
                writeln!(out, "{}", serde_json::to_string(&spaces)?)?;
            } else {
                for s in &spaces {
                    let parent = (s.parent.as_ref())
                        .and_then(|p| spaces.iter().find(|x| x.id == *p))
                        .map_or(String::new(), |p| format!("  in {}", p.name));
                    writeln!(out, "{}  {}{parent}", s.id, s.name)?;
                }
            }
            return Ok(out);
        }
        Cmd::Undo { run, only } => {
            let done = match only {
                Some(n) => store.pluck(&at.by(), now, n, false)?,
                None => store.undo(&at.by(), run)?,
            };
            return stepped(
                &store,
                cli.json,
                cli.with_list,
                "Undid",
                "Nothing to undo",
                &done,
            );
        }
        Cmd::Redo { run, only } => {
            let done = match only {
                Some(n) => store.pluck(&at.by(), now, n, true)?,
                None => store.redo(&at.by(), run)?,
            };
            return stepped(
                &store,
                cli.json,
                cli.with_list,
                "Redid",
                "Nothing to redo",
                &done,
            );
        }

        Cmd::Plan { .. } => unreachable!("handled above"),
        Cmd::Add {
            title,
            plan,
            repo,
            under,
            before,
            after,
        } => {
            let top = match (&under, &before, &after) {
                (None, None, None) => Some(at.space(&mut store)?),
                _ => None,
            };
            let by = at.by();
            let mut title = title.join(" ");
            if let Some(row) = &plan {
                let (_, groups) = read_plan(repo)?;
                let (_, row) = plan::find(&groups, row).ok_or_else(|| no_row(row))?;
                if title.is_empty() {
                    title.clone_from(&row.title);
                }
            }
            let spaces = store.spaces()?;
            store.change(&by, now, |book, next| {
                let id = next()?;
                new = Some(id.clone());
                let (slot, index) = spot(book, &id, top, under, before, after)?;
                let label = ops::add(book, id.clone(), slot, index, &title, &by, now)?;
                let Some(row) = plan else { return Ok(label) };
                // Two agents can reach for the same row.
                if let Some(other) = ops::linked(book, &spaces, &id, &row) {
                    let name = ops::name(book, &other);
                    return Err(format!("{row} is a task already: {name}, ^{other}").into());
                }
                ops::task(book, &id)?.plan = Some(row);
                Ok(format!("{label} from the plan"))
            })?
        }
        Cmd::Start { id } => {
            store.change(&at.by(), now, |b, _| ops::set_status(b, &id, Status::Doing))?
        }
        Cmd::Done { id } => {
            store.change(&at.by(), now, |b, _| ops::set_status(b, &id, Status::Done))?
        }
        Cmd::Reopen { id } => {
            store.change(&at.by(), now, |b, _| ops::set_status(b, &id, Status::Todo))?
        }
        Cmd::Edit { id, title } => store.change(&at.by(), now, |book, _| {
            let label = format!("Edit {}", ops::name(book, &id));
            ops::task(book, &id)?.title = ops::title(&title.join(" "))?;
            Ok(label)
        })?,
        Cmd::Body { id } => {
            let mut text = String::new();
            let mut stdin = std::io::stdin();
            if stdin.is_terminal() {
                return Err("pipe the text in, for example: herdbook body ID < notes.md".into());
            }
            stdin.read_to_string(&mut text)?;
            let text = text.trim_end();
            store.change(&at.by(), now, |book, _| {
                let task = ops::task(book, &id)?;
                task.body = (!text.is_empty()).then(|| text.to_string());
                let word = if text.is_empty() { "Clear" } else { "Edit" };
                Ok(format!("{word} the text of {}", ops::name(book, &id)))
            })?
        }
        Cmd::Assign { id, name } => store.change(&at.by(), now, |book, _| {
            let name = name.as_deref().map(ops::one_line).filter(|n| !n.is_empty());
            let to = name.as_deref().unwrap_or("nobody");
            let label = format!("Assign {} to {to}", ops::name(book, &id));
            ops::task(book, &id)?.assignee = name;
            Ok(label)
        })?,
        Cmd::Importance { id, level } => store.change(&at.by(), now, |book, _| {
            ops::task(book, &id)?.importance = level;
            let word = format!("{level:?}").to_lowercase();
            Ok(format!("Make {} {word} importance", ops::name(book, &id)))
        })?,
        Cmd::Move {
            id,
            under,
            before,
            after,
        } => {
            let top = match (&under, &before, &after) {
                (None, None, None) => Some(at.space(&mut store)?),
                _ => None,
            };
            store.change(&at.by(), now, |book, _| {
                let (slot, index) = spot(book, &id, top, under, before, after)?;
                ops::place(book, &id, slot, index)
            })?
        }
        Cmd::Remove { id } => store.change(&at.by(), now, |book, _| ops::remove(book, &id))?,
    };

    if cli.json {
        let (change, label) = entry.unzip();
        let mut done = json!({ "change": change, "label": label, "id": new });
        if cli.with_list {
            done["spaces"] = lists(&store, None)?.into();
        }
        writeln!(out, "{done}")?;
    } else if let Some(id) = new {
        writeln!(out, "{}", line(&store.book()?, &id))?;
    } else {
        let label = entry.map_or("Nothing to change".into(), |(_, label)| label);
        writeln!(out, "{label}")?;
    }
    Ok(out)
}

/// The plan of the first of these folders that has one, or of this folder.
fn read_plan(mut repo: Vec<PathBuf>) -> Result<(plan::Source, Vec<plan::Group>)> {
    if repo.is_empty() {
        repo.push(".".into());
    }
    let none = || {
        format!(
            "no plan here: there is no {} on the main branch",
            plan::FILE
        )
    };
    let source = plan::Source::find(&repo).ok_or_else(none)?;
    let groups = source.read()?;
    Ok((source, groups))
}

fn no_row(row: &str) -> String {
    format!("no row {row} in the plan. `herdbook plan --all` lists them")
}

fn show_plan(
    row: Option<String>,
    all: bool,
    mut repo: Vec<PathBuf>,
    have: Option<String>,
    json: bool,
) -> Result<String> {
    if repo.is_empty() {
        repo.push(".".into());
    }
    if json && row.is_none() {
        // The panel asks this of every project. Having no plan is no error.
        let Some(source) = plan::Source::find(&repo) else {
            return Ok("{\"id\":null}\n".into());
        };
        let mut out = json!({ "id": source.id, "file": plan::FILE, "branch": source.branch });
        if have.as_ref() == Some(&source.id) {
            out["same"] = true.into();
        } else {
            out["groups"] = serde_json::to_value(source.read()?)?;
        }
        return Ok(format!("{out}\n"));
    }
    let (source, groups) = read_plan(repo)?;
    if let Some(key) = &row
        && let Some(group) = groups.iter().find(|g| g.key == *key)
    {
        if json {
            let out = json!({ "key": group.key, "title": group.title, "text": group.text });
            return Ok(format!("{out}\n"));
        }
        return Ok(format!("# {}\n\n{}\n", group.title, group.text));
    }
    if let Some(key) = row {
        let (group, row) = plan::find(&groups, &key).ok_or_else(|| no_row(&key))?;
        if json {
            let mut out = serde_json::to_value(row)?;
            out["text"] = row.text.clone().into();
            out["group"] = group.title.clone().into();
            return Ok(format!("{out}\n"));
        }
        let mut out = plan_row(row);
        if !row.text.is_empty() {
            write!(out, "\n{}\n", row.text)?;
        }
        plan::walk(&row.kids, &mut |kid, depth| {
            out += &format!("{}{}", "  ".repeat(depth), plan_row(kid));
        });
        return Ok(out);
    }
    let (mut open, mut done) = (0, 0);
    let mut lists = String::new();
    for group in &groups {
        let mut rows = String::new();
        plan::walk(&group.rows, &mut |row, depth| {
            *(if row.done { &mut done } else { &mut open }) += 1;
            // A finished row stays while something under it isn't.
            if all || !row.over() {
                rows += &format!("{}{}", "  ".repeat(depth), plan_row(row));
            }
        });
        if !rows.is_empty() {
            let above = group.above.iter().map(|t| format!("{t} > "));
            let above: String = above.collect();
            writeln!(lists, "\n# {above}{}\n{rows}", group.title)?;
        }
    }
    let lists = lists.replace("\n\n\n", "\n\n");
    Ok(format!(
        "{} on {}: {open} open, {done} finished\n{}\n",
        plan::FILE,
        source.branch,
        lists.trim_end()
    ))
}

fn plan_row(row: &plan::Row) -> String {
    let mark = if row.done { 'x' } else { ' ' };
    let more = if row.text.is_empty() { "" } else { "  …" };
    let mut out = format!("- [{mark}] {}{more}", row.title);
    if !row.labels.is_empty() {
        out += &format!("  ({})", row.labels.join(", "));
    }
    if !row.needs.is_empty() {
        out += &format!("  needs {}", row.needs.join(", "));
    }
    out + &format!("  ^{}\n", row.key)
}

fn dir(given: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(dir) = given {
        return Ok(dir);
    }
    let herdr = match std::env::var_os("HERDR_APP_HOME") {
        Some(dir) => PathBuf::from(dir),
        None => std::env::home_dir()
            .ok_or("no home folder to keep the list in")?
            .join(".config/herdr-app"),
    };
    Ok(herdr.join("memory"))
}

/// Where a move goes. The index counts without the task that is moving.
fn spot(
    book: &Book,
    id: &str,
    top: Option<Id>,
    under: Option<Id>,
    before: Option<Id>,
    after: Option<Id>,
) -> Result<(Slot, usize)> {
    if let Some(space) = top {
        return Ok((Slot::Space(space), usize::MAX));
    }
    if let Some(parent) = under {
        return Ok((Slot::Task(parent), usize::MAX));
    }
    let next = before.is_some();
    let near = before.or(after).ok_or("say where to move it")?;
    if near == id {
        return Err("a task can't go next to itself".into());
    }
    let slot = book.slot(&near).ok_or_else(|| ops::missing(&near))?.clone();
    let index = (book.children(&slot).iter())
        .filter(|x| *x != id)
        .position(|x| *x == near)
        .unwrap_or(usize::MAX);
    Ok((slot, if next { index } else { index.saturating_add(1) }))
}

fn stepped(
    store: &Store,
    json: bool,
    with_list: bool,
    word: &str,
    none: &str,
    done: &Stepped,
) -> Result<String> {
    if json {
        let mut done = serde_json::to_value(done)?;
        if with_list {
            done["spaces"] = lists(store, None)?.into();
        }
        return Ok(format!("{done}\n"));
    }
    let mut text = match &done.labels[..] {
        [] if done.outcome.kept > 0 => "Nothing left to take back: it has changed since".into(),
        [] => none.to_string(),
        [one] => format!("{word}: {one}"),
        all => format!("{word} {} changes", all.len()),
    };
    if !done.labels.is_empty() && done.outcome.kept > 0 {
        text += "\nWhat somebody else changed since stays as it is";
    }
    Ok(text + "\n")
}

/// Every space with its tasks, or only one of them.
fn lists(store: &Store, only: Option<&Id>) -> Result<Vec<Value>> {
    let book = store.book()?;
    Ok((store.spaces()?.iter())
        .filter(|s| only.is_none_or(|id| *id == s.id))
        .map(|s| {
            json!({ "id": s.id, "name": s.name, "parent": s.parent, "herdr": s.herdr,
                    "tasks": tree(&book, &Slot::Space(s.id.clone())) })
        })
        .collect())
}

fn tree(book: &Book, slot: &Slot) -> Vec<Value> {
    (book.children(slot).iter())
        .filter_map(|id| {
            let mut task = serde_json::to_value(book.get(id)?).ok()?;
            task["kids"] = tree(book, &Slot::Task(id.clone())).into();
            Some(task)
        })
        .collect()
}

fn line(book: &Book, id: &str) -> String {
    let Some(task) = book.get(id) else {
        return String::new();
    };
    let mark = match task.status {
        Status::Todo => ' ',
        Status::Doing => '/',
        Status::Done => 'x',
    };
    let who = task
        .assignee
        .as_ref()
        .map_or(String::new(), |a| format!("  @{a}"));
    let how = match task.importance {
        Importance::High => "  !high",
        Importance::Normal => "",
        Importance::Low => "  !low",
    };
    let more = if task.body.is_some() { "  …" } else { "" };
    let plan = (task.plan.as_ref()).map_or(String::new(), |row| format!("  plan:{row}"));
    format!("- [{mark}] {}{more}{who}{how}{plan}  ^{id}", task.title)
}

fn print(out: &mut String, book: &Book, slot: &Slot, depth: usize) -> Result<()> {
    for id in book.children(slot) {
        writeln!(out, "{}{}", "  ".repeat(depth), line(book, id))?;
        print(out, book, &Slot::Task(id.clone()), depth + 1)?;
    }
    Ok(())
}

fn ago(ms: i64) -> String {
    let minutes = ms / 60_000;
    match minutes {
        ..1 => "now".into(),
        1..60 => format!("{minutes}m"),
        60..1440 => format!("{}h", minutes / 60),
        _ => format!("{}d", minutes / 1440),
    }
}
