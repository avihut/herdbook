mod backup;
mod book;
mod checklist;
mod checks;
mod diff;
mod edit;
mod far;
mod files;
mod herdr;
mod labels;
mod links;
mod listen;
mod markdown;
mod movies;
mod ops;
mod pages;
mod past;
mod pictures;
mod plan;
mod skill;
mod store;
mod tell;
mod turn;
mod unused;
mod wait;
mod waits;

use book::{Book, Id, Importance, Slot, Status, Terminal};
use clap::{Parser, Subcommand};
use movies::Movie;
use pictures::Shelf;
use serde_json::{Value, json};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::{IsTerminal, Read, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use store::{HerdrSpace, Mark, Result, Space, Stepped, Store};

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

    /// For a window on another computer. Its spaces are others, and what is
    /// opened or copied here is nothing to the person in front of it
    #[arg(long, global = true, hide = true)]
    far: bool,

    /// With --far: this word stands for a text that was sent ahead under it,
    /// since Windows starts nothing with more than 32,767 characters
    #[arg(long, global = true, requires = "far", hide = true, value_name = "KEY")]
    long: Vec<String>,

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
        /// Only tasks with this label, under what they are part of
        #[arg(long, value_name = "NAME")]
        label: Option<String>,
    },
    /// Show one task with its text
    Show { id: Id },
    /// Open a task in front of the person, when they ask which one you mean
    ///
    /// It opens beside the terminal this runs in, and waits while they type in
    /// the list. Their keyboard stays where it is, and nothing is changed.
    Focus { id: Id },
    /// Highlight tasks in the list, when you want the person to look at them
    ///
    /// Their rows light up in the list beside the terminal this runs in, until
    /// you or the person take that away. It takes the place of what this
    /// terminal highlighted before. Their selection and their keyboard stay
    /// where they are, and nothing is changed.
    Highlight {
        #[arg(required_unless_present = "off")]
        ids: Vec<Id>,
        /// Take it away again
        #[arg(long, conflicts_with = "ids")]
        off: bool,
    },
    /// Add a task
    ///
    /// A task is something that can be finished. For how far or how urgent it
    /// is there is a status and an importance, so don't add tasks as headings
    /// such as "Waiting" or "Later": finishing one finishes all that is under it.
    Add {
        #[arg(required_unless_present = "plan")]
        title: Vec<String>,
        /// Link it to this row of the plan, and take the row's title if you give none
        #[arg(long, value_name = "ROW")]
        plan: Option<String>,
        /// The plan's repository, as in `herdbook plan`
        #[arg(long, value_name = "FOLDER", requires = "plan")]
        repo: Vec<PathBuf>,
        /// What there is to know about it, in Markdown
        #[arg(long, value_name = "TEXT")]
        text: Option<String>,
        /// How important it is [default: normal]
        #[arg(long, value_name = "LEVEL")]
        importance: Option<Importance>,
        /// A topic it is about, such as docs. Give it once for each
        #[arg(long = "label", value_name = "NAME")]
        labels: Vec<String>,
        /// Put it under this task, as a part of it
        #[arg(long, value_name = "ID", conflicts_with_all = ["before", "after"])]
        under: Option<Id>,
        #[arg(long, value_name = "ID", conflicts_with = "after")]
        before: Option<Id>,
        #[arg(long, value_name = "ID")]
        after: Option<Id>,
    },
    /// Ask for a decision. It waits in the list, and you hear the answer
    Ask {
        #[arg(required_unless_present = "task")]
        title: Vec<String>,
        /// Something to choose, as "Title: why". Give it once for each
        #[arg(long = "option", short = 'o', value_name = "OPTION")]
        options: Vec<String>,
        /// Any number of the options can be picked, such as the things to do next
        /// out of several. The answer says which
        #[arg(long)]
        many: bool,
        /// Which option you would take: 1 for the first. With --many, all of
        /// them, as 1,3
        #[arg(long, value_name = "N", value_delimiter = ',', value_parser = clap::value_parser!(u16).range(1..))]
        recommend: Vec<u16>,
        /// Go on with this option for now. Whoever answers can still change it
        #[arg(long, value_name = "N", conflicts_with = "many", value_parser = clap::value_parser!(u16).range(1..))]
        assume: Option<u16>,
        /// What an option looks like, as 1=shot.png, how it moves, as 1=steps.mp4,
        /// or how it behaves, as 1=page.html. Give it once for each. 10 MB at most, movies 100
        #[arg(long, value_name = "N=FILE", value_parser = numbered)]
        picture: Vec<(usize, PathBuf)>,
        /// The picture that an option's movie or page is shown by, as 1=last.png
        /// [default: the movie's last one, taken with ffmpeg]
        #[arg(long, value_name = "N=FILE", value_parser = numbered)]
        still: Vec<(usize, PathBuf)>,
        /// What there is to know, in Markdown. - reads what is piped in.
        /// Pictures, movies and pages in it, ![caption](shot.png), are copied and shown
        #[arg(long, value_name = "FILE")]
        file: Option<PathBuf>,
        /// Ask about this task, or ask a question anew
        #[arg(long, value_name = "ID", conflicts_with_all = ["under", "before", "after"])]
        task: Option<Id>,
        /// The number it already has elsewhere [default: the project's next one]
        #[arg(long, value_name = "N")]
        number: Option<i64>,
        /// How important it is: the important ones are asked first [default: normal]
        #[arg(long, value_name = "LEVEL")]
        importance: Option<Importance>,
        /// Put it under this task, as a part of it
        #[arg(long, value_name = "ID", conflicts_with_all = ["before", "after"])]
        under: Option<Id>,
        #[arg(long, value_name = "ID", conflicts_with = "after")]
        before: Option<Id>,
        #[arg(long, value_name = "ID")]
        after: Option<Id>,
    },
    /// Answer a question: with an option, in your own words, or both
    Answer {
        id: Id,
        #[arg(required_unless_present_any = ["option", "none"])]
        text: Vec<String>,
        /// The option to take: 1 for the first. If many can be picked, all of
        /// them, as 1,3
        #[arg(long, short = 'o', value_name = "N", value_delimiter = ',', value_parser = clap::value_parser!(u16).range(1..))]
        option: Vec<u16>,
        /// None of the options, if many can be picked
        #[arg(long, conflicts_with = "option")]
        none: bool,
    },
    /// Show what waits on the person: questions and tasks, in this space's project
    Waiting {
        /// In every project
        #[arg(long)]
        all: bool,
    },
    /// Wait until a question is answered, and print the answer
    ///
    /// With several, it ends as soon as one of them is answered or closed. It
    /// prints every one that is, then names those still open with the command
    /// that waits for them.
    Wait {
        #[arg(required = true)]
        ids: Vec<Id>,
        /// Give up after this long, with exit code 2 [default: never]
        #[arg(long, value_name = "SECONDS")]
        timeout: Option<u64>,
    },
    /// Hear about your tasks: a message when one is assigned to you or taken away
    ///
    /// From then on the agent in this terminal gets a message, as it gets an
    /// answer, when a task is assigned to it or taken from it, and when one of
    /// its own that waited for others can start. Not of what it does itself.
    /// It ends with the agent, or with `listen off`. `listen who` says who
    /// listens.
    Listen { what: Option<listen::What> },
    /// Send what is due to the agents that asked or listen
    #[command(hide = true)]
    Deliver,
    /// Copy files, and print what to write in a text to show them or link to them
    Attach {
        #[arg(required_unless_present = "pasted")]
        files: Vec<PathBuf>,
        /// What was copied, if that is no text. The panel asks for it when
        /// somebody pastes
        #[arg(long, hide = true, conflicts_with = "files")]
        pasted: bool,
    },
    /// Show the copy of a file in its folder. The panel runs this
    #[command(hide = true)]
    Reveal { file: String },
    /// Show what is known about the pages behind these links
    #[command(hide = true)]
    Links { urls: Vec<String> },
    /// Ask these pages what they say about themselves
    #[command(hide = true)]
    Fetch { urls: Vec<String> },
    /// What only a window on another computer needs
    #[command(hide = true, subcommand)]
    Far(far::Far),
    /// Write a file about a task, which the panel lets you drop into a chat
    #[command(hide = true)]
    Refer { id: Id },
    /// Show a movie or a page of a task in the browser. The panel runs this
    #[command(hide = true)]
    Play { id: Id, movie: String },
    /// Note that you have looked at what is new. The panel runs this
    #[command(hide = true)]
    Seen {
        ids: Vec<Id>,
        /// Everything that is new
        #[arg(long, conflicts_with_all = ["ids", "back"])]
        all: bool,
        /// Make these new again
        #[arg(long)]
        back: bool,
    },
    /// Mark a task as in progress
    Start { id: Id },
    /// Finish a task, and everything under it
    Done { id: Id },
    /// Mark a task as to do again
    Reopen { id: Id },
    /// Set any status, such as waiting on the person, parked or dropped
    Status { id: Id, status: Status },
    /// Change a task's title, its text, or both. Without a task: the whole list
    /// of this space as a checklist, in $VISUAL or $EDITOR
    ///
    /// The checklist has one task to a line, as `- [ ] Title  ^id`, with the
    /// marks of `list`, and two spaces in for each level. Change titles and
    /// marks, move lines, add and take out. Only what you changed is saved, as
    /// one change for undo, so what others did meanwhile stays.
    ///
    /// The editor opens only where stdin and stdout are a terminal. Elsewhere,
    /// as in an agent's shell, this fails at once. There, --print gives the
    /// text, --preview says what saving a changed one would do, and --apply
    /// saves it.
    Edit {
        /// A task, to change its title or text. None: the whole list
        #[arg(conflicts_with_all = ["print", "preview", "apply", "base", "open", "discard"])]
        id: Option<Id>,
        /// The task's new title
        title: Vec<String>,
        /// What it says, in Markdown, in place of what it said. Empty clears it.
        /// For a long one there is `herdbook body`
        #[arg(long, value_name = "TEXT", requires = "id")]
        text: Option<String>,
        /// With --text: leave every check in it as the new text has it. Otherwise
        /// ticks and the person's notes stay at those that say the same as before
        #[arg(long, requires = "text")]
        untick: bool,
        /// Print the list of this space as a checklist, to change and save
        #[arg(long, conflicts_with_all = ["preview", "apply"])]
        print: bool,
        /// Say what saving a changed checklist would do. - reads what is piped in
        #[arg(long, value_name = "FILE", requires = "base", conflicts_with = "apply")]
        preview: Option<PathBuf>,
        /// Save a changed checklist. - reads what is piped in
        #[arg(long, value_name = "FILE", requires = "base")]
        apply: Option<PathBuf>,
        /// The checklist as --print gave it, before it was changed
        #[arg(long, value_name = "FILE")]
        base: Option<PathBuf>,
        /// With --apply: only if it still does what --preview said, by its stamp
        #[arg(long, value_name = "STAMP", requires = "apply")]
        expect: Option<String>,
        /// Start or go on with the unsaved text of the panel
        #[arg(long, hide = true)]
        open: bool,
        /// With --print or --open: leave finished tasks out
        #[arg(long, hide = true)]
        hide_done: bool,
        /// Throw the unsaved text of the panel away
        #[arg(long, hide = true, conflicts_with_all = ["open", "print"])]
        discard: bool,
    },
    /// Replace a task's text with what is piped in, in Markdown. Nothing piped
    /// in clears it. Pictures in it, ![caption](shot.png), are copied and shown.
    /// Checks in it, - [ ] what to try, can be ticked one by one
    Body {
        id: Id,
        /// Leave every check as the new text has it. Otherwise ticks and the
        /// person's notes stay at those that say the same as before
        #[arg(long)]
        untick: bool,
    },
    /// Tick a check in a task's text: a line of it that starts with - [ ]
    Tick {
        id: Id,
        /// Which one, counted from the top of the text
        #[arg(value_name = "NUMBER")]
        n: usize,
        /// Open it again instead
        #[arg(long)]
        off: bool,
        /// What it says, without its box. If the text has changed since, this one
        /// is ticked wherever it is now, or none
        #[arg(long, value_name = "WORDS", allow_hyphen_values = true)]
        says: Option<String>,
    },
    /// Write a note at a check in a task's text, such as what went differently.
    /// It replaces your note there. Without words, that is removed
    Note {
        id: Id,
        /// Which check, counted from the top of the text
        #[arg(value_name = "NUMBER")]
        n: usize,
        /// The note, in Markdown
        words: Vec<String>,
        /// What the check says, as for `tick`
        #[arg(long, value_name = "WORDS", allow_hyphen_values = true)]
        says: Option<String>,
    },
    /// Give a task to someone. Without a name, to nobody
    Assign {
        id: Id,
        /// you, or an agent as the panel calls it: its space, "/", and the name
        /// of its pane, else of its tab, else its app. In quotes if it has
        /// blanks, as "auth/fix login"
        name: Option<String>,
    },
    /// Set how important a task is
    Importance { id: Id, level: Importance },
    /// Put topics on a task, such as docs, and take them off
    ///
    /// Labels are for topics, in any words. How far or how urgent a task is, is
    /// its status and importance. One command is one change for undo.
    Label {
        id: Id,
        #[arg(required_unless_present = "remove", value_name = "NAME")]
        add: Vec<String>,
        /// Take these off
        #[arg(long, value_name = "NAME", num_args = 1..)]
        remove: Vec<String>,
    },
    /// Say that a task can't start before others are done
    ///
    /// It holds as long as one of them is open. Not for a task and what is part
    /// of it, and never in a circle.
    WaitFor {
        id: Id,
        #[arg(required_unless_present = "remove", value_name = "OTHER")]
        add: Vec<Id>,
        /// No longer wait for these
        #[arg(long, value_name = "OTHER", num_args = 1..)]
        remove: Vec<Id>,
    },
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
        /// Every change you made without a pause of 10 seconds. What was new and
        /// got looked at during them is new again
        #[arg(long)]
        run: bool,
        /// Only these changes, by their numbers in the history
        #[arg(long, value_name = "N", conflicts_with = "run", value_delimiter = ',')]
        only: Vec<i64>,
        /// Every change you made from this one on, the latest first
        #[arg(long, value_name = "N", conflicts_with_all = ["run", "only"])]
        from: Option<i64>,
    },
    /// Bring back what you undid last
    Redo {
        /// Everything you undid that was made without a pause
        #[arg(long)]
        run: bool,
        /// Only these changes, by their numbers in the history
        #[arg(long, value_name = "N", conflicts_with = "run", value_delimiter = ',')]
        only: Vec<i64>,
        /// Everything you undid, up to and including this change
        #[arg(long, value_name = "N", conflicts_with_all = ["run", "only"])]
        to: Option<i64>,
    },
    /// Show every change, newest first
    History {
        #[arg(long, short = 'n', default_value_t = 20)]
        limit: usize,
        /// Only the ones before this change
        #[arg(long, value_name = "N")]
        before: Option<i64>,
    },
    /// Write the copy of the lists as Markdown anew
    ///
    /// Each project's list is kept as <project>/tasks.md beside the database, as
    /// `list` prints it, with what a task says in <project>/notes/. Every change
    /// writes what it touched. This writes all of it, for the first time and to
    /// repair it. Edits to the copy are not picked up.
    Markdown,
    /// Show the files that were dropped into texts, and which no text uses
    ///
    /// What you drop into a text is copied beside the list and stays there.
    /// This says how much that is, and which files could go: those that came
    /// more than a week ago and that nothing names. Not the list or its history,
    /// no backup, and no unsaved text, also none that the panel has kept. Only
    /// --clean removes them.
    Files {
        /// Remove what nothing uses
        #[arg(long)]
        clean: bool,
    },
    /// Show the daily backups of the list
    ///
    /// The first change of a day keeps a copy of the whole list as it was before
    /// it. The last 14 are kept.
    Backups,
    /// Go back to the list as it was in a backup
    ///
    /// Says what that would change, and with --yes does it, as one change that
    /// `herdbook undo` takes back. What agents were told stays as it is.
    Restore {
        /// The day of the backup, as `herdbook backups` names it
        day: String,
        /// Do it
        #[arg(long)]
        yes: bool,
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
    /// Teach your agents to use the list
    #[command(subcommand)]
    Skill(Skill),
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

#[derive(Subcommand)]
enum Skill {
    /// Install the skill for your agents, or bring it up to date
    Install {
        /// Another folder for skills: a project's, or that of an agent with one of its own [default: ~/.agents/skills, with links from Claude and Antigravity]
        #[arg(long = "in", value_name = "FOLDER")]
        folder: Option<PathBuf>,
    },
    /// Show what it says
    Show,
    /// Take it away again
    Uninstall {
        /// The folder it was installed in
        #[arg(long = "in", value_name = "FOLDER")]
        folder: Option<PathBuf>,
    },
}

impl Cmd {
    /// Every task it names.
    fn ids(&mut self) -> Vec<&mut Id> {
        match self {
            Self::Show { id }
            | Self::Focus { id }
            | Self::Refer { id }
            | Self::Play { id, .. }
            | Self::Start { id }
            | Self::Done { id }
            | Self::Reopen { id }
            | Self::Status { id, .. }
            | Self::Remove { id }
            | Self::Body { id, .. }
            | Self::Tick { id, .. }
            | Self::Note { id, .. }
            | Self::Assign { id, .. }
            | Self::Importance { id, .. }
            | Self::Label { id, .. }
            | Self::Answer { id, .. } => vec![id],
            Self::Edit { id, .. } => id.iter_mut().collect(),
            Self::WaitFor { id, add, remove } => std::iter::once(id)
                .chain(add.iter_mut())
                .chain(remove.iter_mut())
                .collect(),
            Self::Highlight { ids, .. } | Self::Wait { ids, .. } => ids.iter_mut().collect(),
            Self::Add {
                under,
                before,
                after,
                ..
            } => [under, before, after].into_iter().flatten().collect(),
            Self::Ask {
                task,
                under,
                before,
                after,
                ..
            } => [task, under, before, after].into_iter().flatten().collect(),
            Self::Move {
                id,
                under,
                before,
                after,
            } => (std::iter::once(id))
                .chain([under, before, after].into_iter().flatten())
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// When the person sees what an agent points at.
enum Shown {
    Now,
    AfterTyping,
    InTab,
}

/// What the panel said became of it. An agent never hears that something shows
/// when it doesn't, or may not.
fn shown(became: Option<&str>) -> Result<Shown> {
    match became {
        Some("shown") => Ok(Shown::Now),
        Some("typing") => Ok(Shown::AfterTyping),
        Some("tab") => Ok(Shown::InTab),
        Some("zoomed") => Err("this terminal fills its tab, so nothing can open beside it. Name them in the chat instead".into()),
        Some("nowhere") => Err("this terminal isn't in any tab, so nothing can open beside it. Name them in the chat instead".into()),
        _ => Err("the panel was asked to show it, but doesn't say that it did. Name them in the chat too".into()),
    }
}

/// `herdbook wait` gave up. Not a failure, and not an answer either.
const NOT_YET: u8 = 2;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let json = cli.json;
    let waits = matches!(cli.command, Cmd::Wait { .. });
    let done = match in_full(cli).and_then(run) {
        Ok(text) if waits && text.is_empty() => return ExitCode::from(NOT_YET),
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

    /// Where an answer can reach the agent that asks.
    fn terminal(&self) -> Option<Terminal> {
        let here = self.here()?;
        here.agent.as_ref()?;
        Some(Terminal {
            id: herdr::terminal()?,
            space: here.id.clone(),
        })
    }

    /// A question can also be named by its number, as 12 or #12. That counts in
    /// the project we are in, if we are in one.
    fn task(&self, store: &Store, id: &str, space: Option<&str>) -> Result<Id> {
        let Ok(num) = id.trim_start_matches('#').parse::<i64>() else {
            return Ok(id.into());
        };
        let (book, spaces) = (store.book()?, store.spaces()?);
        let here = match space {
            Some(wanted) => Some(pick(&spaces, wanted)?),
            None => {
                (self.here()).and_then(|h| spaces.iter().find(|s| s.herdr.as_ref() == Some(&h.id)))
            }
        };
        let root = here.map(|s| ops::top(&spaces, &s.id));
        match &ops::numbered(&book, &spaces, root, num)[..] {
            [one] => Ok(one.clone()),
            [] if root.is_some() => Err(format!("no question #{num} in this project").into()),
            [] => Err(format!("no question #{num}").into()),
            more => Err(format!("#{num} can be ^{}", more.join(" or ^")).into()),
        }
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

/// What to print. What others have to hear of it is sent by a program of its
/// own.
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
    if let Cmd::Skill(what) = cli.command {
        let text = match what {
            Skill::Install { folder } => skill::install(folder)?,
            Skill::Show => skill::show(),
            Skill::Uninstall { folder } => skill::uninstall(folder)?,
        };
        return Ok(if cli.json {
            format!("{}\n", json!({ "text": text }))
        } else {
            text
        });
    }
    let mut cli = cli;
    let dir = dir(cli.dir.take())?;
    let shelf = Shelf::beside(&dir);
    if cli.far {
        only_here(&cli.command)?;
    }
    match cli.command {
        Cmd::Far(what) => return far::run(what, &dir, &shelf),
        Cmd::Links { urls } => {
            let known: Vec<_> = urls
                .iter()
                .filter_map(|u| links::known(&shelf, u))
                .collect();
            return Ok(format!("{}\n", json!({ "links": known })));
        }
        Cmd::Fetch { urls } => {
            links::fetch_all(&shelf, &urls, tell::now()?);
            return Ok(String::new());
        }
        Cmd::Reveal { file } => {
            if !shelf.has(&file) {
                return Err(format!("there is no copy called {file}").into());
            }
            files::reveal(&shelf.folder().join(&file))?;
            return Ok(format!("{}\n", json!({ "file": file })));
        }
        Cmd::Backups => return backup::shown(&backup::all(&dir), cli.json),
        _ => {}
    }
    if let Cmd::Attach { files, pasted } = &cli.command {
        let texts = match pasted {
            true => files::pasted(&shelf)?,
            false => (files.iter().map(|f| files::attach(&shelf, f))).collect::<Result<_>>()?,
        };
        return Ok(match cli.json {
            true => format!("{}\n", json!({ "texts": texts })),
            false => texts.join("\n") + "\n",
        });
    }
    let mut store = Store::open(&dir.join("herdbook.db"))?;
    if matches!(cli.command, Cmd::Deliver) {
        tell::deliver(&mut store, &shelf)?;
        return Ok(String::new());
    }
    let now = tell::now()?;
    let json = cli.json;
    let done = act(cli, &mut store, &shelf, now);
    // With --json it is part of what is printed.
    if let Some(why) = store.warning.as_ref().filter(|_| !json) {
        eprintln!("herdbook: {}", safe(why, false));
    }
    // Long due: whoever was to send it didn't get to it.
    let late = |store: &Store| {
        Ok::<_, Box<dyn std::error::Error>>(store.due()?.is_some_and(|due| due < now - 10_000))
    };
    if store.owes || late(&store)? {
        tell::courier(&dir)?;
    }
    done
}

/// The command as it was meant, with the long texts that were sent ahead.
fn in_full(cli: Cli) -> Result<Cli> {
    if cli.long.is_empty() {
        return Ok(cli);
    }
    let shelf = Shelf::beside(&dir(cli.dir)?);
    let mut args: Vec<_> = std::env::args_os().collect();
    for key in &cli.long {
        let text = far::sent(&shelf, key)?;
        for arg in &mut args {
            let whole = arg.to_str().and_then(|arg| arg.strip_suffix(key.as_str()));
            if let Some(before) = whole.filter(|before| before.ends_with('=')) {
                *arg = format!("{before}{text}").into();
            } else if whole == Some("") {
                *arg = text.clone().into();
            }
        }
    }
    // The words after --long are texts by now, and nobody asks for them again.
    Ok(Cli::try_parse_from(args)?)
}

/// What a window on another computer may not do. Above all it may not say which
/// spaces there are: this list would get them a second time, by the names that
/// they have there, and those it has would be renamed and moved.
fn only_here(what: &Cmd) -> Result<()> {
    Err(match what {
        Cmd::Spaces { .. } => "only the computer that has the list says which spaces there are",
        Cmd::Reveal { .. } | Cmd::Attach { .. } => "this works only on the computer with the list",
        _ => return Ok(()),
    }
    .into())
}

fn act(mut cli: Cli, store: &mut Store, shelf: &Shelf, now: i64) -> Result<String> {
    let at = Context {
        space: cli.space,
        by: cli.by,
        here: OnceCell::new(),
    };
    // When moving, the space is where it goes and not where it is.
    let moves = matches!(cli.command, Cmd::Move { .. });
    let among = at.space.as_deref().filter(|_| !moves);
    for id in cli.command.ids() {
        *id = at.task(store, id, among)?;
    }
    let mut out = String::new();

    // Every command below this match changes the list.
    let mut new = None;
    let mut kept = checks::Kept::default();
    let entry = match cli.command {
        Cmd::List { all, label } => {
            let only = if all { None } else { Some(at.space(store)?) };
            let label = label.as_deref().map(labels::name).transpose()?;
            let label = label.as_deref();
            if cli.json {
                let mut read = json!({ "spaces": lists(store, only.as_ref(), label)? });
                // Also of one that an agent's change brought about.
                if let Some(why) = store.trouble() {
                    read["warning"] = why.into();
                }
                writeln!(out, "{read}")?;
            } else {
                let (book, spaces) = (store.book()?, store.spaces()?);
                let mut gap = "";
                for space in spaces {
                    if only.as_ref().is_none_or(|id| *id == space.id) {
                        let mut tasks = String::new();
                        print(&mut tasks, &book, &Slot::Space(space.id), 0, label)?;
                        // In all of them, a space that has none isn't news.
                        if only.is_none() && label.is_some() && tasks.is_empty() {
                            continue;
                        }
                        write!(out, "{gap}# {}\n{tasks}", space.name)?;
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
                writeln!(out, "{}", with_checks(task)?)?;
            } else {
                let held = waits::blocked_by(&book, &id);
                out = about(&book, shelf, task, &held, &waits::holds_up(&book, &id));
            }
            return Ok(out);
        }
        Cmd::Refer { id } => {
            let book = store.book()?;
            let task = book.get(&id).ok_or_else(|| ops::missing(&id))?;
            let space = book.space(&id).cloned();
            let mut places: Vec<_> = (store.spaces()?.into_iter())
                .filter(|s| Some(&s.id) == space.as_ref())
                .map(|s| s.name)
                .collect();
            let above = book.ancestors(&id);
            places.extend((above.iter().rev()).filter_map(|up| Some(book.get(up)?.title.clone())));
            writeln!(out, "{}", line(&book, &id))?;
            writeln!(
                out,
                "\nA task from Herdbook, in {}. `herdbook show {id}` prints it as it is now.",
                places.join(" / ")
            )?;
            out += &text(task, shelf);
            let mut kids = String::new();
            print(&mut kids, &book, &Slot::Task(id.clone()), 0, None)?;
            if !kids.is_empty() {
                write!(out, "\nUnder it:\n{kids}")?;
            }
            let file = format!("tasks/{}", file_name(task));
            shelf.write(&file, &out)?;
            let name = file;
            let file = shelf.folder().join(&name).display().to_string();
            return Ok(if cli.json {
                format!("{}\n", json!({ "file": file, "name": name }))
            } else {
                file + "\n"
            });
        }
        Cmd::Play { id, movie } => {
            let book = store.book()?;
            let task = book.get(&id).ok_or_else(|| ops::missing(&id))?;
            let all = playing(task, shelf, &movie)?;
            let page = match is_page(&movie) {
                true => pages::page(shelf, &id, &task.title, &all)?,
                false => movies::page(shelf, &id, &task.title, &all)?,
            };
            if cli.far {
                // It opens there, and then it needs what it shows.
                let whole = is_page(&movie); // those are in it
                let page = page.strip_prefix(shelf.folder())?;
                let files = all.into_iter().filter(|_| !whole);
                let files: Vec<_> = files
                    .flat_map(|m| [Some(m.file), m.still])
                    .flatten()
                    .collect();
                return Ok(format!("{}\n", json!({ "page": page, "files": files })));
            }
            movies::open(&page)?;
            if cli.json {
                writeln!(out, "{}", json!({ "id": id, "page": page }))?;
            }
            return Ok(out);
        }
        Cmd::Listen { what } => return listen::run(&at, store, what, cli.json, now),
        Cmd::Focus { id } => {
            let book = store.book()?;
            let title = &book.get(&id).ok_or_else(|| ops::missing(&id))?.title;
            let Some(terminal) = herdr::terminal() else {
                return Err("only a terminal in Herdr has a place beside it to show a task".into());
            };
            let became = herdr::show(shelf, json!({ "id": id }), &terminal, &at.by())?;
            let how = match shown(became.as_deref())? {
                Shown::Now => "is open beside this terminal",
                Shown::AfterTyping => {
                    "opens beside this terminal once they stop typing in the list"
                }
                Shown::InTab => "opens beside this terminal when they come back to this tab",
            };
            if cli.json {
                writeln!(out, "{}", json!({ "id": id, "became": became }))?;
            } else {
                writeln!(out, "“{title}” {how}")?;
            }
            return Ok(out);
        }
        Cmd::Highlight { mut ids, off } => {
            let book = store.book()?;
            let mut seen = HashSet::new();
            ids.retain(|id| seen.insert(id.to_string()));
            if let Some(id) = ids.iter().find(|id| book.get(id).is_none()) {
                return Err(ops::missing(id).into());
            }
            let Some(terminal) = herdr::terminal() else {
                return Err(
                    "only a terminal in Herdr has a list beside it to highlight tasks in".into(),
                );
            };
            let became = herdr::show(shelf, json!({ "ids": ids }), &terminal, &at.by())?;
            let what = match &ids[..] {
                [id] => format!("“{}” is", book.get(id).map_or("", |t| &t.title)),
                _ => format!("{} tasks are", ids.len()),
            };
            let text = match became.as_deref() {
                Some("off") => "Took your highlight away".into(),
                Some("none") if off => "This terminal had nothing highlighted".into(),
                said => match shown(said)? {
                    Shown::Now => format!("{what} highlighted in the list beside this terminal"),
                    Shown::AfterTyping => {
                        format!("{what} highlighted once they stop typing in the list")
                    }
                    Shown::InTab => format!("{what} highlighted when they come back to this tab"),
                },
            };
            if cli.json {
                writeln!(out, "{}", json!({ "ids": ids, "became": became }))?;
            } else {
                writeln!(out, "{text}")?;
            }
            return Ok(out);
        }
        Cmd::Seen { ids, all, back } => {
            if at.by() != "you" {
                return Err("only the person says what they have seen".into());
            }
            let mut ids = if back {
                store.unsee(&ids)?
            } else {
                store.see((!all).then_some(&ids[..]), now)?
            };
            let book = store.book()?;
            ids.retain(|id| book.get(id).is_some());
            if cli.json {
                let mut done = json!({ "ids": ids });
                if cli.with_list {
                    done["spaces"] = lists(store, None, None)?.into();
                }
                writeln!(out, "{done}")?;
            } else {
                writeln!(out, "{}", ids.len())?;
            }
            return Ok(out);
        }
        Cmd::Waiting { all } => {
            let spaces = store.spaces()?;
            let root = match all {
                true => None,
                false => Some(ops::top(&spaces, &at.space(store)?).to_string()),
            };
            let book = store.book()?;
            let ids = ops::waiting(&book, &spaces, root.as_deref());
            let mut found = Vec::new();
            for space in &spaces {
                let mut here = (ids.iter())
                    .filter(|id| book.space(id) == Some(&space.id))
                    .peekable();
                if here.peek().is_some() && !cli.json {
                    let gap = if out.is_empty() { "" } else { "\n" };
                    writeln!(out, "{gap}# {}", space.name)?;
                }
                for id in here {
                    let Some(task) = book.get(id) else { continue };
                    if cli.json {
                        let ask = task.ask.as_ref();
                        found.push(json!({
                            "id": id, "title": task.title, "space": space.id, "herdr": space.herdr,
                            "num": ask.map(|a| a.num), "by": ask.map(|a| &a.by),
                        }));
                    } else {
                        writeln!(out, "{}", line(&book, id))?;
                    }
                }
            }
            if cli.json {
                writeln!(out, "{}", json!({ "waiting": found }))?;
            } else if out.is_empty() {
                writeln!(out, "Nothing is waiting on the person")?;
            }
            return Ok(out);
        }
        Cmd::Wait { ids, timeout } => {
            return wait::run(store, shelf, &ids, &at.by(), timeout, cli.json);
        }
        Cmd::History { limit, before } => {
            if cli.json {
                // What a program shows of it, with what can still be done.
                let lines = past::page(store, &at.by(), limit, before)?;
                writeln!(out, "{}", serde_json::to_string(&lines)?)?;
            } else {
                let mut entries = store.history()?;
                entries.retain(|e| before.is_none_or(|before| e.n < before));
                let shown = &entries[..limit.min(entries.len())];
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
        Cmd::Markdown => {
            let report = store.markdown()?;
            if !report.failed.is_empty() {
                return Err(report.said().unwrap_or_default().into());
            }
            if cli.json {
                writeln!(out, "{}", serde_json::to_string(&report)?)?;
            } else {
                for copy in &report.copies {
                    writeln!(out, "{}", copy.file.display())?;
                }
                for left in &report.left {
                    writeln!(out, "{left}")?;
                }
                if out.is_empty() {
                    writeln!(out, "No project has a task, so there is nothing to copy")?;
                }
            }
            return Ok(out);
        }
        Cmd::Files { clean } => {
            let list = shelf.folder().parent().ok_or("this list has no folder")?;
            let now = now + unused::later();
            let panel = unused::panel(list, app().ok());
            let found = match clean {
                true => unused::clean(list, &panel, store, now)?,
                false => unused::look(list, &panel, now)?,
            };
            if clean && !found.doubts.is_empty() {
                let why = found.doubts.join("; ");
                return Err(
                    format!("nothing is removed, since this could name any file: {why}").into(),
                );
            }
            if cli.json {
                writeln!(out, "{}", serde_json::to_string(&found)?)?;
            } else {
                out = found.shown(clean, now);
            }
            return Ok(out);
        }
        Cmd::Restore { day, yes } => {
            let then = store.backup(&day)?;
            if !yes {
                let is = store.book()?;
                let preview = backup::preview(&is, &backup::back(&is, &then));
                return preview.shown(&day, cli.json);
            }
            store.change(&at.by(), now, |book, _| {
                *book = backup::back(book, &then);
                Ok(format!("Go back to the backup of {day}"))
            })?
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
        Cmd::Undo { run, only, from } => {
            let done = match (from, &only[..]) {
                (Some(n), _) => store.step_to(&at.by(), now, true, n)?,
                (None, []) => store.undo(&at.by(), now, run)?,
                (None, &[n]) => store.pluck(&at.by(), now, n, false)?,
                (None, ns) => store.pluck_all(&at.by(), now, ns, false)?,
            };
            return stepped(
                store,
                cli.json,
                cli.with_list,
                "Undid",
                "Nothing to undo",
                &done,
            );
        }
        Cmd::Redo { run, only, to } => {
            let done = match (to, &only[..]) {
                (Some(n), _) => store.step_to(&at.by(), now, false, n)?,
                (None, []) => store.redo(&at.by(), now, run)?,
                (None, &[n]) => store.pluck(&at.by(), now, n, true)?,
                (None, ns) => store.pluck_all(&at.by(), now, ns, true)?,
            };
            return stepped(
                store,
                cli.json,
                cli.with_list,
                "Redid",
                "Nothing to redo",
                &done,
            );
        }

        Cmd::Plan { .. }
        | Cmd::Skill(_)
        | Cmd::Attach { .. }
        | Cmd::Reveal { .. }
        | Cmd::Links { .. }
        | Cmd::Fetch { .. }
        | Cmd::Deliver
        | Cmd::Far(_)
        | Cmd::Backups => unreachable!("handled above"),
        Cmd::Ask {
            title,
            options,
            many,
            recommend,
            assume,
            picture,
            still,
            file,
            task,
            number,
            importance,
            under,
            before,
            after,
        } => {
            let top = match (&task, &under, &before, &after) {
                (None, None, None, None) => Some(at.space(store)?),
                _ => None,
            };
            let by = at.by();
            let body = file.map(|f| read(f, shelf)).transpose()?;
            let title = title.join(" ");
            let assumed = assume.map(place);
            let mut recommended: Vec<_> = recommend.into_iter().map(place).collect();
            if recommended.is_empty() {
                recommended.extend(assumed);
            }
            let options = options.iter().map(|o| ops::choice(o));
            let mut options = options.collect::<Result<Vec<_>>>()?;
            for (n, file) in &picture {
                let option = (options.get_mut(n - 1))
                    .ok_or_else(|| format!("--picture {n}: there is no option {n}"))?;
                let still = still.iter().find(|(of, _)| of == n);
                let kept = shelf.keep_either(file, still.map(|(_, still)| still.as_path()))?;
                (option.picture, option.movie) = (Some(kept.picture), kept.movie);
            }
            if let Some((n, _)) =
                (still.iter()).find(|(n, _)| !picture.iter().any(|(of, _)| of == n))
            {
                return Err(
                    format!("--still {n}: option {n} has no movie or page, see --picture").into(),
                );
            }
            let question = ops::Question {
                from: at.terminal(),
                by: by.clone(),
                options,
                many,
                recommended,
                assumed,
                num: number,
            };
            let spaces = store.spaces()?;
            store.change(&by, now, |book, fresh| {
                let id = match task {
                    Some(id) => {
                        if !title.trim().is_empty() {
                            ops::task(book, &id)?.title = ops::title(&title)?;
                        }
                        id
                    }
                    None => {
                        let id = fresh.id()?;
                        let (slot, index) = spot(book, &id, top, under, before, after)?;
                        ops::add(book, id.clone(), slot, index, &title, &by, now)?;
                        id
                    }
                };
                new = Some(id.clone());
                if let Some(body) = body {
                    ops::task(book, &id)?.body = body;
                }
                if let Some(level) = importance {
                    ops::task(book, &id)?.importance = level;
                }
                ops::ask(book, &spaces, fresh, &id, question)
            })?
        }
        Cmd::Answer {
            id,
            text,
            option,
            none,
        } => {
            let by = at.by();
            let text = Some(text.join(" ").trim().to_string()).filter(|t| !t.is_empty());
            let options: Vec<_> = option.into_iter().map(place).collect();
            let options = (none || !options.is_empty()).then_some(options);
            store.change(&by, now, |book, _| {
                ops::answer(book, &id, options, text, &by)
            })?
        }
        Cmd::Add {
            title,
            plan,
            repo,
            text,
            importance,
            labels,
            under,
            before,
            after,
        } => {
            let top = match (&under, &before, &after) {
                (None, None, None) => Some(at.space(store)?),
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
            let text = text.map(|text| keep(&text, Path::new(""), shelf));
            let text = text.transpose()?.flatten();
            store.change(&by, now, |book, fresh| {
                let id = fresh.id()?;
                new = Some(id.clone());
                let (slot, index) = spot(book, &id, top, under, before, after)?;
                let label = ops::add(book, id.clone(), slot, index, &title, &by, now)?;
                let task = ops::task(book, &id)?;
                task.importance = importance.unwrap_or_default();
                task.body = text;
                if !labels.is_empty() {
                    labels::change(book, &spaces, &id, &labels, &[])?;
                }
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
        Cmd::Status { id, status } => {
            store.change(&at.by(), now, |b, _| ops::set_status(b, &id, status))?
        }
        Cmd::Edit {
            id: None,
            print,
            preview,
            apply,
            base,
            expect,
            open,
            hide_done,
            discard,
            ..
        } => {
            let whole = edit::Whole {
                print,
                preview,
                apply,
                base,
                expect,
                open,
                hide_done,
                discard,
            };
            let as_asked = edit::Output {
                json: cli.json,
                with_list: cli.with_list,
            };
            return edit::run(&at, store, shelf, whole, now, as_asked);
        }
        Cmd::Edit {
            id: Some(id),
            title,
            text,
            untick,
            ..
        } => {
            if title.is_empty() && text.is_none() {
                return Err("say what it is to be: a new title, or --text".into());
            }
            let text = text.map(|text| keep(&text, Path::new(""), shelf));
            let text = text.transpose()?;
            store.change(&at.by(), now, |book, _| {
                let what = if title.is_empty() { "the text of " } else { "" };
                let label = format!("Edit {what}{}", ops::name(book, &id));
                let task = ops::task(book, &id)?;
                if !title.is_empty() {
                    task.title = ops::title(&title.join(" "))?;
                }
                if let Some(mut text) = text {
                    if at.by() != "you" && !untick {
                        kept = keep_ticks(task, &mut text);
                    }
                    task.body = text;
                }
                Ok(label)
            })?
        }
        Cmd::Body { id, untick } => {
            let mut text = read("-".into(), shelf)?;
            store.change(&at.by(), now, |book, _| {
                let word = if text.is_none() { "Clear" } else { "Edit" };
                let task = ops::task(book, &id)?;
                if at.by() != "you" && !untick {
                    kept = keep_ticks(task, &mut text);
                }
                task.body = text;
                Ok(format!("{word} the text of {}", ops::name(book, &id)))
            })?
        }
        Cmd::Tick { id, n, off, says } => store.change(&at.by(), now, |book, _| {
            let task = ops::task(book, &id)?;
            let text = task.body.as_deref().unwrap_or("");
            let (text, check) = checks::tick(text, n, says.as_deref(), !off)?;
            task.body = Some(text);
            let word = if off { "Untick" } else { "Tick" };
            let what = ops::quoted(&ops::one_line(&check.text));
            Ok(format!("{word} {what} in {}", ops::name(book, &id)))
        })?,
        Cmd::Note { id, n, words, says } => {
            let words = keep(&words.join(" "), Path::new(""), shelf)?.unwrap_or_default();
            store.change(&at.by(), now, |book, _| {
                let by = at.by();
                let task = ops::task(book, &id)?;
                let text = task.body.as_deref().unwrap_or("");
                let (text, check) = checks::note(text, n, says.as_deref(), &by, &words)?;
                let had = check.notes.iter().any(|note| note.by == by);
                task.body = Some(text);
                let word = match (had, words.is_empty()) {
                    (_, true) => "Remove the",
                    (true, _) => "Change the",
                    _ => "Add a",
                };
                let what = ops::quoted(&ops::one_line(&check.text));
                Ok(format!("{word} note at {what} in {}", ops::name(book, &id)))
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
        Cmd::Label { id, add, remove } => {
            let spaces = store.spaces()?;
            store.change(&at.by(), now, |book, _| {
                labels::change(book, &spaces, &id, &add, &remove)
            })?
        }
        Cmd::WaitFor { id, add, remove } => store.change(&at.by(), now, |book, _| {
            waits::change(book, &id, &add, &remove)
        })?,
        Cmd::Move {
            id,
            under,
            before,
            after,
        } => {
            let top = match (&under, &before, &after) {
                (None, None, None) => Some(at.space(store)?),
                _ => None,
            };
            let spaces = store.spaces()?;
            store.change(&at.by(), now, |book, fresh| {
                let was = book.space(&id).cloned().unwrap_or_default();
                let (slot, index) = spot(book, &id, top, under, before, after)?;
                let label = ops::place(book, &id, slot, index)?;
                let nums = ops::renumber(book, &spaces, fresh, &id, &was)?;
                Ok(match &nums[..] {
                    [] => label,
                    [one] => format!("{label}, now #{one}"),
                    more => format!("{label} with {} questions, renumbered", more.len()),
                })
            })?
        }
        Cmd::Remove { id } => store.change(&at.by(), now, |book, _| ops::remove(book, &id))?,
    };

    if cli.json {
        let (change, label) = entry.unzip();
        let mut done = json!({ "change": change, "label": label, "id": new });
        if cli.with_list {
            done["spaces"] = lists(store, None, None)?.into();
        }
        if let Some(why) = &store.warning {
            done["warning"] = why.clone().into();
        }
        for (what, n) in [("kept_ticks", kept.ticks), ("kept_notes", kept.notes)] {
            if n > 0 {
                done[what] = n.into();
            }
        }
        writeln!(out, "{done}")?;
    } else if let Some(id) = new {
        let book = store.book()?;
        writeln!(out, "{}", line(&book, &id))?;
        if let Some(task) = book.get(&id) {
            out += &hint(task);
        }
    } else {
        let label = entry.map_or("Nothing to change".into(), |(_, label)| label);
        writeln!(out, "{label}")?;
        let some = |n: usize, what: &str| match n {
            0 => None,
            1 => Some(format!("1 {what}")),
            _ => Some(format!("{n} {what}s")),
        };
        let all = [some(kept.ticks, "tick"), some(kept.notes, "note")];
        let all: Vec<_> = all.into_iter().flatten().collect();
        if !all.is_empty() {
            writeln!(
                out,
                "Kept {}, at checks that say the same as before. With --untick they start anew",
                all.join(" and ")
            )?;
        }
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

/// A text from a file, or what is piped in. None when there is nothing in it.
fn read(from: PathBuf, shelf: &Shelf) -> Result<Option<String>> {
    let text = if from.as_os_str() == "-" {
        let mut stdin = std::io::stdin();
        if stdin.is_terminal() {
            return Err("pipe the text in, for example with < notes.md".into());
        }
        let mut text = String::new();
        stdin.read_to_string(&mut text)?;
        text
    } else {
        std::fs::read_to_string(&from).map_err(|e| format!("{}: {e}", from.display()))?
    };
    keep(&text, from.parent().unwrap_or(Path::new("")), shelf)
}

/// A text as it is stored. Keeps the pictures it names, which are looked for from
/// `base` on, and has previews of its links fetched.
fn keep(text: &str, base: &Path, shelf: &Shelf) -> Result<Option<String>> {
    let text = shelf.keep_all(text.trim_end(), base)?;
    links::send_for(shelf, &text)?;
    Ok((!text.is_empty()).then_some(text))
}

/// Where the option with this number is.
fn place(n: u16) -> usize {
    usize::from(n) - 1
}

/// "2=shot.png"
fn numbered(text: &str) -> std::result::Result<(usize, PathBuf), String> {
    let found = text.split_once('=').and_then(|(n, file)| {
        let n = n.trim().parse().ok().filter(|n| *n > 0)?;
        (!file.is_empty()).then(|| (n, file.into()))
    });
    found.ok_or_else(|| "say which option it shows, as 1=shot.png".into())
}

/// What the file about a task is called. Its id comes first, and the rest says
/// to people which one it is.
fn file_name(task: &book::Task) -> String {
    format!("{}-{}.md", task.id, plan::slug(&task.title))
}

/// Puts the ticks and notes at a task's checks into a new text for it: an agent
/// that corrects a word takes away nothing that a person ticked or wrote.
fn keep_ticks(task: &book::Task, text: &mut Option<String>) -> checks::Kept {
    let (Some(was), Some(new)) = (&task.body, text) else {
        return checks::Kept::default();
    };
    let (ticked, kept) = checks::carry(was, new);
    *new = ticked;
    kept
}

/// The checks in a task's text, for who draws them.
fn with_checks(task: &book::Task) -> serde_json::Result<Value> {
    let mut out = serde_json::to_value(task)?;
    let all = task.body.as_deref().map_or(Vec::new(), checks::of);
    if !all.is_empty() {
        out["checks"] = serde_json::to_value(all)?;
    }
    Ok(out)
}

/// What `show` prints: a task's line, what it says, and what it waits for and
/// holds up.
fn about(book: &Book, shelf: &Shelf, task: &book::Task, waits: &[Id], holds: &[Id]) -> String {
    let mut out = line(book, &task.id) + "\n";
    out += &text(task, shelf);
    for (what, others) in [("Waits for", waits), ("Holds up", holds)] {
        if !others.is_empty() {
            out += &format!("\n{what}:\n");
            for other in others {
                out += &(line(book, other) + "\n");
            }
        }
    }
    out
}

/// What there is to read about a task, below its title.
fn text(task: &book::Task, shelf: &Shelf) -> String {
    let body = (task.body.as_ref()).map_or(String::new(), |body| {
        format!("\n{}\n", shelf.spelled(body.trim_end()))
    });
    body + &question(task, shelf)
}

/// The options and the answer, below a question's text.
fn question(task: &book::Task, shelf: &Shelf) -> String {
    let mut out = String::new();
    let many = task.ask.as_ref().is_some_and(|a| a.many.is_some());
    let picked = task.answer.iter().flat_map(|a| &a.picked).flatten();
    let picked: Vec<_> = picked.map(|p| p.option).collect();
    for (i, option) in task.ask.iter().flat_map(|a| &a.options).enumerate() {
        let more = match task.ask.as_ref().is_some_and(|a| a.recommends(i)) {
            _ if task.assumed == Some(i) => " (went on with this)",
            true => " (recommended)",
            false => "",
        };
        out += match (i, many) {
            (0, true) => "\nAny number can be picked:\n\n",
            (0, false) => "\n",
            _ => "",
        };
        let tick = match picked.contains(&i) {
            _ if !many => "",
            true => "[x] ",
            false => "[ ] ",
        };
        out += &format!("{}. {tick}{}{more}\n", i + 1, option.title);
        if let Some(text) = &option.text {
            out += &format!("   {}\n", text.replace('\n', "\n   "));
        }
        if let Some(picture) = &option.picture {
            out += &format!("   Picture: {}\n", shelf.path(picture));
        }
        if let Some(movie) = &option.movie {
            let what = if is_page(movie) { "Page" } else { "Movie" };
            out += &format!("   {what}: {}\n", shelf.path(movie));
        }
    }
    if let Some(answer) = &task.answer {
        let gist = shelf.spelled(answer.gist());
        out += &format!("\nAnswer from {}: {gist}\n", answer.by);
        if let (Some(_), Some(text)) = (&answer.choice, &answer.text) {
            out += &format!("Note: {}\n", shelf.spelled(text));
        }
    }
    out
}

fn is_page(name: &str) -> bool {
    pages::is_page(Path::new(name))
}

/// The movies that go on one page: the one asked for, and if it is an option's,
/// those of the other options beside it. The same for the pages of agents, which
/// never share one with a movie. Nothing plays that the task doesn't name.
fn playing(task: &book::Task, shelf: &Shelf, movie: &str) -> Result<Vec<Movie>> {
    let ask = task.ask.as_ref();
    let options: Vec<_> = (ask.iter().flat_map(|a| &a.options).enumerate())
        .filter_map(|(i, o)| {
            Some(Movie {
                title: format!("{}. {}", i + 1, o.title),
                note: match ask.is_some_and(|a| a.recommends(i)) {
                    true => "Recommended",
                    false => "",
                },
                file: o.movie.clone()?,
                still: o.picture.clone(),
            })
        })
        .collect();
    if options.iter().any(|m| m.file == movie) {
        let alike = |m: &Movie| is_page(&m.file) == is_page(movie);
        return Ok(options.into_iter().filter(alike).collect());
    }
    let written = [
        task.body.as_ref(),
        task.answer.as_ref().and_then(|a| a.text.as_ref()),
    ];
    let mut named = written.into_iter().flatten().flat_map(|t| shelf.movies(t));
    let found = named.find(|(_, file, _)| file == movie);
    let (title, file, still) = found.ok_or("this task has no such movie or page")?;
    Ok(vec![Movie {
        title,
        note: "",
        file,
        still,
    }])
}

/// What an agent should do after asking, and what becomes of its movies and pages.
fn hint(task: &book::Task) -> String {
    let Some(ask) = &task.ask else {
        return String::new();
    };
    let mut shown = String::new();
    for (of_page, one, does) in [(false, "movie", "play"), (true, "page", "open")] {
        let all = ask.options.iter().filter_map(|o| o.movie.as_deref());
        shown += &match all.filter(|m| is_page(m) == of_page).count() {
            0 => continue,
            1 => format!(
                "The {one} is shown by a picture, and {does}s in the browser with a click.\n"
            ),
            _ => format!(
                "The {one}s are shown by pictures, and {does} side by side in the browser with a click.\n"
            ),
        };
    }
    shown + &next(task, ask)
}

fn next(task: &book::Task, ask: &book::Ask) -> String {
    let wait = format!("`herdbook wait {}`", ask.num);
    match (task.option(task.assumed), &ask.from) {
        (Some(on), Some(_)) => format!(
            "Go on with “{}”. You will hear in this terminal what becomes of it.\n",
            on.title
        ),
        (Some(on), None) => format!(
            "Go on with “{}”. {wait} prints what becomes of it.\n",
            on.title
        ),
        (None, Some(_)) => {
            format!(
                "Run {wait} in the background to get the answer at once. Otherwise it is typed \
                 into this terminal, as soon as nobody is typing there.\n"
            )
        }
        (None, None) => format!("{wait} waits for the answer and prints it.\n"),
    }
}

/// The app's folder, where the list is unless told otherwise.
fn app() -> Result<PathBuf> {
    Ok(match std::env::var_os("HERDR_APP_HOME") {
        Some(dir) => PathBuf::from(dir),
        None => std::env::home_dir()
            .ok_or("no home folder to keep the list in")?
            .join(".config/herdr-app"),
    })
}

fn dir(given: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(dir) = given {
        return Ok(dir);
    }
    Ok(app()?.join("memory"))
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
            done["spaces"] = lists(store, None, None)?.into();
        }
        if let Some(why) = &store.warning {
            done["warning"] = why.clone().into();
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
fn lists(store: &Store, only: Option<&Id>, label: Option<&str>) -> Result<Vec<Value>> {
    let book = store.book()?;
    let news = store.news()?;
    let marks = store.marks()?;
    let drafts = store.folder().map(Shelf::beside);
    let drafts = drafts.map_or_else(HashSet::new, |shelf| edit::unsaved(&shelf));
    Ok((store.spaces()?.iter())
        .filter(|s| only.is_none_or(|id| *id == s.id))
        .map(|s| {
            let mut space = json!({ "id": s.id, "name": s.name, "parent": s.parent, "herdr": s.herdr,
                    "tasks": tree(&book, &news, &marks, &Slot::Space(s.id.clone()), label) });
            if drafts.contains(&s.id) {
                space["draft"] = true.into();
            }
            space
        })
        .collect())
}

fn tree(
    book: &Book,
    news: &HashMap<Id, String>,
    marks: &HashMap<Id, Mark>,
    slot: &Slot,
    label: Option<&str>,
) -> Vec<Value> {
    (book.children(slot).iter())
        .filter(|id| label.is_none_or(|l| labels::leads_to(book, id, l)))
        .filter_map(|id| {
            let found = book.get(id)?;
            let mut task = with_checks(found).ok()?;
            task["file"] = file_name(found).into();
            if let Some(word) = news.get(id) {
                task["told"] = word.clone().into();
            }
            if let Some(mark) = marks.get(id).filter(|m| m.shows(found)) {
                task["new"] = json!({ "by": mark.by, "at": mark.at });
            }
            let held = waits::blocked_by(book, id);
            if !held.is_empty() {
                task["blocked_by"] = held.into();
            }
            task["kids"] = tree(book, news, marks, &Slot::Task(id.clone()), label).into();
            Some(task)
        })
        .collect()
}

fn line(book: &Book, id: &str) -> String {
    let Some(task) = book.get(id) else {
        return String::new();
    };
    let mark = checklist::mark(task);
    let num = (task.ask.as_ref()).map_or(String::new(), |a| format!("#{} ", a.num));
    let answer = (task.answer.as_ref()).map_or(String::new(), |a| {
        format!("  → {}", ops::one_line(a.gist()))
    });
    let who = task
        .assignee
        .as_ref()
        .map_or(String::new(), |a| format!("  @{a}"));
    let how = match task.importance {
        Importance::High => "  !high",
        Importance::Normal => "",
        Importance::Low => "  !low",
    };
    let more = task.body.as_deref().map_or(String::new(), |text| {
        let count = checks::count(text).map(|n| format!(" {n}"));
        format!("  …{}", count.unwrap_or_default())
    });
    let tags: String = task.labels.iter().map(|l| format!("  #{l}")).collect();
    let held = match &waits::blocked_by(book, id)[..] {
        [] => String::new(),
        others => format!("  waits:{}", others.join(",")),
    };
    let plan = (task.plan.as_ref()).map_or(String::new(), |row| format!("  plan:{row}"));
    format!(
        "- [{mark}] {num}{}{answer}{more}{who}{how}{tags}{held}{plan}  ^{id}",
        task.title
    )
}

fn print(
    out: &mut String,
    book: &Book,
    slot: &Slot,
    depth: usize,
    label: Option<&str>,
) -> Result<()> {
    for id in book.children(slot) {
        if label.is_some_and(|l| !labels::leads_to(book, id, l)) {
            continue;
        }
        writeln!(out, "{}{}", "  ".repeat(depth), line(book, id))?;
        print(out, book, &Slot::Task(id.clone()), depth + 1, label)?;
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
