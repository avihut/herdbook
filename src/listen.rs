//! Agents that listen for their tasks: `herdbook listen`.
//!
//! Assigning a task only labels it. An agent that listens is also sent a message
//! when a task is assigned to it or taken from it, and when one of its own that
//! waited for others can start.
//!
//! What each of them was last told is kept beside the list, as for answers, see
//! [`crate::tell`]. So after every change the two are compared, and neither undo
//! nor going back to a backup can make them disagree.
//!
//! Who listens is the program that asked, not its terminal or its name. A
//! message is typed only while that very program is in front there and no other
//! agent goes by its name. What isn't certain gets nothing. When its tab or pane
//! is renamed, it listens under the new name, and under the old one until
//! somebody else has that.

use crate::book::{Book, Id, Status};
use crate::herdr;
use crate::ops;
use crate::store::{Result, Store};
use crate::tell::{self, Sent};
use crate::waits;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::process::Command;

/// A message waits this long after the first change it is about, so that what
/// follows within a moment is in it too.
pub const MOMENT: i64 = 1_000;

/// How a task stands, as far as whoever has it is told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stands {
    /// It waits for others.
    Held,
    /// To do, or in progress.
    Ready,
    /// Finished, or put aside.
    Still,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Knows {
    /// That the task is its own.
    Its,
    /// And that it can't start yet.
    Waits,
    /// And then that it can.
    Starts,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub knows: Knows,
    /// What to call it once it has been deleted.
    pub title: String,
}

/// A process: its number, and when it started. A number alone is given out
/// again.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub pid: u32,
    pub born: String,
}

#[derive(Clone, Debug)]
pub struct Listener {
    pub terminal: String,
    /// What tasks are assigned to.
    pub name: String,
    /// What it was called before, as long as nobody else is called that.
    pub also: Vec<String>,
    /// It chose the name itself, with --as, so Herdr's doesn't matter.
    pub own: bool,
    pub program: Program,
    pub since: i64,
    pub knows: BTreeMap<Id, Known>,
    /// Who made the latest change to each task that it hasn't heard of.
    pub news: BTreeMap<Id, String>,
}

/// The tasks of this one, and how they stand.
fn tasks(book: &Book, one: &Listener) -> BTreeMap<Id, Stands> {
    (book.walk().into_iter())
        .filter_map(|id| {
            let task = book.get(&id)?;
            if !task.assignee.as_ref().is_some_and(|name| one.is(name)) {
                return None;
            }
            let stands = match task.status {
                _ if !waits::blocked_by(book, &id).is_empty() => Stands::Held,
                Status::Todo | Status::Doing => Stands::Ready,
                _ => Stands::Still,
            };
            Some((id, stands))
        })
        .collect()
}

/// What somebody knows of a task of theirs once they have heard how it stands.
fn learned(knew: Option<Knows>, now: Stands) -> Knows {
    match (knew, now) {
        (_, Stands::Held) => Knows::Waits,
        (Some(Knows::Waits), Stands::Ready) => Knows::Starts,
        (Some(knew), _) => knew,
        (None, _) => Knows::Its,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Say {
    Yours,
    Taken,
    Start,
    Wait,
}

fn to_say(knew: Option<Knows>, now: Option<Stands>) -> Option<Say> {
    match (knew, now) {
        (None, Some(_)) => Some(Say::Yours),
        (Some(_), None) => Some(Say::Taken),
        (Some(Knows::Waits), Some(Stands::Ready)) => Some(Say::Start),
        (Some(Knows::Starts), Some(Stands::Held)) => Some(Say::Wait),
        _ => None,
    }
}

impl Listener {
    /// Whether a task that is assigned to this name is its own.
    pub fn is(&self, name: &str) -> bool {
        self.name == name || self.also.iter().any(|was| was == name)
    }

    /// Takes the names it goes by now. A task that is the new name's by then is
    /// news only if somebody has assigned it since it listens, and one that goes
    /// to whoever has an old name now isn't taken from it.
    pub fn rename(&mut self, book: &Book, names: Names) {
        let had = std::mem::replace(&mut self.name, names.name);
        let had: Vec<_> = (std::mem::replace(&mut self.also, names.also).into_iter())
            .chain([had])
            .filter(|name| !self.is(name))
            .collect();
        let lost = |id: &Id| {
            let who = book.get(id).and_then(|task| task.assignee.as_ref());
            who.is_some_and(|who| had.contains(who))
        };
        self.knows.retain(|id, _| !lost(id));
        self.news.retain(|id, _| !lost(id));
        for (id, stands) in tasks(book, self) {
            if !self.knows.contains_key(&id) && !self.news.contains_key(&id) {
                self.learn(book, &id, Some(stands));
            }
        }
    }

    /// Takes note of what one change did to its tasks. What it did itself it
    /// knows. Says whether it did anything to them.
    pub fn note(&mut self, before: &Book, after: &Book, by: &str, itself: bool) -> bool {
        let (was, is) = (tasks(before, self), tasks(after, self));
        let ids: BTreeSet<&Id> = was.keys().chain(is.keys()).collect();
        let mut any = false;
        for id in ids {
            let (had, now) = (was.get(id).copied(), is.get(id).copied());
            if had == now {
                continue;
            }
            any = true;
            // Given to it or taken from it, and not only standing otherwise.
            let handed = had.is_none() || now.is_none();
            if itself {
                // Finishing what another task waits for doesn't tell it that
                // the other one is its, if it has yet to hear that.
                if handed || self.knows.contains_key(id) {
                    self.learn(after, id, now);
                }
                continue;
            }
            if handed {
                self.news.insert(id.clone(), by.into());
            }
            // Who isn't told that it has to wait still hears when it can start.
            if now == Some(Stands::Held)
                && let Some(known) = self.knows.get_mut(id)
                && known.knows == Knows::Its
            {
                known.knows = Knows::Waits;
            }
        }
        any
    }

    /// What it knows of a task once it has heard how it stands.
    fn after(&self, book: &Book, id: &str, now: Option<Stands>) -> Option<Known> {
        let knows = learned(self.knows.get(id).map(|k| k.knows), now?);
        let title = book.get(id).map_or_else(String::new, |t| t.title.clone());
        Some(Known { knows, title })
    }

    fn learn(&mut self, book: &Book, id: &str, now: Option<Stands>) {
        self.news.remove(id);
        match self.after(book, id, now) {
            Some(known) => self.knows.insert(id.into(), known),
            None => self.knows.remove(id),
        };
    }

    /// Where it starts: it is told what is its, so only what changes from
    /// now on is news.
    pub fn knows_all(&mut self, book: &Book) {
        for (id, stands) in tasks(book, self) {
            self.learn(book, &id, Some(stands));
        }
    }

    /// What it hasn't heard: for each task what there is to say, and what it
    /// knows of it once that is said.
    pub fn unsaid(&self, book: &Book) -> Vec<(Id, String, Option<Known>)> {
        let is = tasks(book, self);
        // As they are listed, and then those that have been deleted.
        let gone = self.knows.keys().filter(|id| book.get(id).is_none());
        (book.walk().into_iter().chain(gone.cloned()))
            .filter_map(|id| {
                let now = is.get(&id).copied();
                let say = to_say(self.knows.get(&id).map(|k| k.knows), now)?;
                let words = self.words(book, &id, say);
                let then = self.after(book, &id, now);
                Some((id, words, then))
            })
            .collect()
    }

    fn words(&self, book: &Book, id: &str, say: Say) -> String {
        let task = book.get(id);
        let title = task.map_or_else(|| self.knows.get(id).map_or("", |k| &k.title), |t| &t.title);
        let num = (task.and_then(|t| t.ask.as_ref()))
            .map_or_else(String::new, |a| format!("#{} ", a.num));
        let it = format!("{num}“{title}”");
        // An agent must be able to tell its owner's word from another agent's.
        let by = (self.news.get(id).filter(|by| *by != "you"))
            .map_or_else(String::new, |by| format!(" by the agent {by}"));
        let held: Vec<_> = (waits::blocked_by(book, id).iter())
            .map(|other| format!("{} ^{other}", ops::name(book, other)))
            .collect();
        let held = match held[..] {
            [] => String::new(),
            _ => format!("\nIt waits for {}.", held.join(", ")),
        };
        match say {
            Say::Yours => {
                let how = (task.and_then(|t| how(t.status)))
                    .map_or_else(String::new, |how| format!(" ({how})"));
                format!("Assigned to you{by}: {it}{how}{held}")
            }
            Say::Taken if task.is_some() => format!("Taken from you{by}: {it}"),
            Say::Taken => format!("Deleted{by}, so no longer yours: {it}"),
            Say::Start => format!("Can start now: {it}"),
            Say::Wait => format!("Has to wait again: {it}{held}"),
        }
    }
}

/// What a status is called, if it is worth saying.
fn how(status: Status) -> Option<&'static str> {
    Some(match status {
        Status::Todo => return None,
        Status::Doing => "in progress",
        Status::Waiting => "waiting on the person",
        Status::Landed => "landed",
        Status::Parked => "parked",
        Status::Done => "done",
        Status::Dropped => "dropped",
    })
}

// ---- whether a message would get there

/// When a process started. None once it has ended.
fn born(pid: u32) -> Option<String> {
    let mut ps = Command::new("ps");
    // The same words whoever asks, wherever they think they are.
    ps.env("LC_ALL", "C").env("TZ", "UTC0");
    let out = ps.args(["-o", "lstart=", "-p", &pid.to_string()]).output();
    let out = out.ok().filter(|o| o.status.success())?;
    let born = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!born.is_empty()).then_some(born)
}

fn alive(program: &Program) -> bool {
    born(program.pid).as_ref() == Some(&program.born)
}

/// The program in front in this terminal, or None when the terminal is gone or
/// has ended. An error means that Herdr doesn't say.
fn front(terminal: &str) -> Result<Option<Program>> {
    #[derive(Deserialize)]
    struct Terminal {
        state: String,
        foreground: Option<Front>,
    }
    #[derive(Deserialize)]
    struct Front {
        pid: u32,
    }
    let no = "Herdr doesn't say what runs in this terminal";
    let out = Command::new("hc")
        .args(["get", "--json", "--", terminal])
        .output()?;
    match out.status.code() {
        Some(0) => {}
        Some(3) => return Ok(None), // not found
        _ => return Err(no.into()),
    }
    let found: Terminal = serde_json::from_slice(&out.stdout)?;
    if found.state != "live" {
        return Ok(None);
    }
    let pid = found.foreground.ok_or(no)?.pid;
    let born = born(pid).ok_or(no)?;
    Ok(Some(Program { pid, born }))
}

/// What one that listens goes by.
#[derive(Clone, Debug, PartialEq)]
pub struct Names {
    pub name: String,
    pub also: Vec<String>,
}

/// The tasks that a change gave to a name nobody listens under. It may be the
/// new name of one that does: only Herdr knows.
pub fn strangers(before: &Book, after: &Book, all: &[Listener]) -> Vec<Id> {
    (after.walk().into_iter())
        .filter(|id| {
            let who = |book: &Book| book.get(id).and_then(|task| task.assignee.clone());
            let now = who(after);
            now != who(before)
                && now.is_some_and(|now| now != "you" && !all.iter().any(|one| one.is(&now)))
        })
        .collect()
}

/// The names of one whose tab or pane is called otherwise than when it was last
/// looked at, or whose old name somebody else has by now. None if all is as it
/// was.
fn renamed(one: &Listener, all: &[Listener], agents: &[(String, String)]) -> Option<Names> {
    if one.own {
        return None;
    }
    let (_, name) = agents.iter().find(|(t, _)| *t == one.terminal)?;
    let taken = |was: &String| {
        (agents.iter()).any(|(t, n)| *t != one.terminal && n == was)
            || (all.iter()).any(|o| o.terminal != one.terminal && o.own && o.name == *was)
    };
    let mut also: Vec<_> = one.also.iter().chain([&one.name]).cloned().collect();
    also.retain(|was| was != name && !taken(was));
    let same = one.name == *name && also == one.also;
    (!same).then(|| Names {
        name: name.clone(),
        also,
    })
}

#[derive(Debug, PartialEq)]
pub enum Reach {
    Yes,
    /// The program that listened has ended.
    Gone,
    /// Nobody can tell that it would be that one. Says why.
    Unsure(String),
    /// Not right now.
    Later,
}

/// Whether a message would get to this one, and to nobody else. `all` is
/// everybody who listens, `agents` who Herdr sees, by terminal.
fn reach(one: &Listener, all: &[Listener], agents: &[(String, String)]) -> Reach {
    match front(&one.terminal) {
        Err(_) => return Reach::Later,
        Ok(None) => return Reach::Gone,
        // Another program in front, such as an editor the agent opened, or a
        // shell while the agent is put aside.
        Ok(Some(front)) if front != one.program => {
            return match alive(&one.program) {
                true => Reach::Later,
                false => Reach::Gone,
            };
        }
        Ok(Some(_)) => {}
    }
    let Some((_, name)) = agents.iter().find(|(t, _)| *t == one.terminal) else {
        return Reach::Later;
    };
    if !one.own && *name != one.name {
        return Reach::Later; // renamed just now
    }
    let others = |terminal: &str, name: &str| terminal != one.terminal && name == one.name;
    // One that has been renamed, and hasn't been looked at since, stands in
    // nobody's way: whoever goes by its old name now is the only one.
    let renamed =
        |o: &Listener| !o.own && agents.iter().any(|(t, n)| *t == o.terminal && *n != o.name);
    let another = agents.iter().any(|(t, n)| others(t, n))
        || (all.iter()).any(|o| others(&o.terminal, &o.name) && !renamed(o) && alive(&o.program));
    match another {
        true => Reach::Unsure(format!(
            "another agent is called {} too. It takes a pane name of its own, and then `herdbook listen` again",
            one.name
        )),
        false => Reach::Yes,
    }
}

// ---- sending

/// What one that listens is about to be told.
pub struct Claim {
    pub one: Listener,
    /// Everybody who listens.
    pub all: Vec<Listener>,
    pub said: Vec<(Id, String, Option<Known>)>,
}

/// How telling it went.
#[derive(Debug, PartialEq)]
pub enum End {
    Told,
    /// It goes by these names now, which may change what there is to say.
    Renamed(Names),
    /// Nothing was said, and nothing will be until its tasks change again.
    Nothing,
    Later,
    /// Nobody listens there any more.
    Gone,
}

/// Sends what is due to one that listens. False when nothing is due.
pub fn deliver(store: &mut Store, now: i64) -> Result<bool> {
    let Some(claim) = store.claim_listener(now)? else {
        return Ok(false);
    };
    let end = send(&claim);
    store.listener_done(&claim, &end, tell::now()?)?;
    Ok(true)
}

fn send(claim: &Claim) -> End {
    let agents = herdr::agents();
    if let Ok(agents) = &agents
        && let Some(names) = renamed(&claim.one, &claim.all, agents)
    {
        return End::Renamed(names);
    }
    // Something was given to a name that may be its, and only Herdr can say.
    let listed = |agents: &Vec<_>| agents.iter().any(|(t, _)| *t == claim.one.terminal);
    let sure = claim.one.news.is_empty() || agents.as_ref().is_ok_and(listed);
    if claim.said.is_empty() && sure {
        return End::Nothing;
    }
    let Ok(agents) = agents else {
        return End::Later;
    };
    match reach(&claim.one, &claim.all, &agents) {
        Reach::Yes => {}
        Reach::Gone => return End::Gone,
        Reach::Unsure(_) => return End::Nothing,
        Reach::Later => return End::Later,
    }
    if claim.said.is_empty() {
        return End::Nothing;
    }
    // One message, with each task in a tag of its own.
    let text: Vec<_> = (claim.said.iter())
        .map(|(id, words, _)| tell::tagged(id, words))
        .collect();
    match tell::paste(&claim.one.terminal, &text.join("\n")) {
        Sent::Yes => End::Told,
        Sent::Missed => End::Gone,
        Sent::Later => End::Later,
    }
}

// ---- the command

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum What {
    /// Hear nothing more
    Off,
    /// Say who listens
    Who,
}

const ELSEWHERE: &str =
    "`herdbook listen` is for an agent in a Herdr terminal. Nothing can be sent anywhere else";

/// Forgets those whose program has ended, and gives the others.
fn living(store: &mut Store) -> Result<Vec<Listener>> {
    let (all, gone): (Vec<_>, Vec<_>) =
        (store.listeners()?.into_iter()).partition(|one| alive(&one.program));
    for one in gone {
        store.unlisten(&one.terminal, Some(one.since))?;
    }
    Ok(all)
}

pub fn run(
    at: &crate::Context,
    store: &mut Store,
    what: Option<What>,
    json: bool,
    now: i64,
) -> Result<String> {
    match what {
        None => start(at, store, json, now),
        Some(What::Off) => {
            let terminal = herdr::terminal().ok_or(ELSEWHERE)?;
            let was = store.unlisten(&terminal, None)?;
            Ok(match (json, was) {
                (true, _) => format!("{}\n", json!({ "listening": false })),
                (false, true) => "You don't listen any more\n".into(),
                (false, false) => "You weren't listening\n".into(),
            })
        }
        Some(What::Who) => who(store, json, now),
    }
}

fn start(at: &crate::Context, store: &mut Store, json: bool, now: i64) -> Result<String> {
    let terminal = herdr::terminal().ok_or(ELSEWHERE)?;
    let agent = (herdr::find(&terminal)?.and_then(|here| here.agent))
        .ok_or("Herdr sees no agent in this terminal, so there is nobody to send a message to")?;
    let name = at.by();
    if name == "you" {
        return Err("messages are for agents. The person sees the list".into());
    }
    let program = front(&terminal)?.ok_or("this terminal has ended")?;
    living(store)?;
    store.listen(Listener {
        terminal: terminal.clone(),
        own: name != ops::one_line(&agent),
        name: name.clone(),
        also: Vec::new(),
        program,
        since: now,
        knows: BTreeMap::new(),
        news: BTreeMap::new(),
    })?;
    let all = store.listeners()?;
    let one = all.iter().find(|one| one.terminal == terminal);
    let why = match (one, herdr::agents()) {
        (Some(one), Ok(agents)) => match reach(one, &all, &agents) {
            Reach::Unsure(why) => Some(why),
            _ => None,
        },
        _ => None,
    };
    let book = store.book()?;
    let yours: Vec<_> = (one.map(|one| tasks(&book, one)).unwrap_or_default())
        .into_keys()
        .filter_map(|id| book.get(&id))
        .filter(|task| !task.status.finished())
        .collect();
    if json {
        let mut out = json!({ "listening": true, "as": name, "tasks": yours });
        if let Some(why) = why {
            out["note"] = why.into();
        }
        return Ok(format!("{out}\n"));
    }
    let mut out = format!(
        "You are listening as {name}: you hear when a task is assigned to you or taken from you, and when one that waited for others can start. `herdbook listen off` ends it.\n"
    );
    if let Some(why) = why {
        writeln!(out, "But nothing can be sent for now: {why}.")?;
    }
    if yours.is_empty() {
        out += "No open task is yours yet.\n";
    } else {
        out += "Yours now:\n";
        for task in yours {
            writeln!(out, "{}", crate::line(&book, &task.id))?;
        }
    }
    Ok(out)
}

fn who(store: &mut Store, json: bool, now: i64) -> Result<String> {
    let mut all = living(store)?;
    let agents = if all.is_empty() {
        Vec::new()
    } else {
        herdr::agents().unwrap_or_default()
    };
    // The panel asks as it offers their names, so they have to be today's.
    let other: Vec<_> = (all.iter())
        .filter_map(|one| Some((one, renamed(one, &all, &agents)?)))
        .collect();
    if !other.is_empty() {
        for (one, names) in other {
            store.rename_listener(one, names, now)?;
        }
        all = store.listeners()?;
    }
    let mut list: Vec<(&Listener, Option<String>)> = Vec::new();
    for one in &all {
        match reach(one, &all, &agents) {
            Reach::Yes | Reach::Later => list.push((one, None)),
            Reach::Unsure(why) => list.push((one, Some(why))),
            Reach::Gone => {
                store.unlisten(&one.terminal, Some(one.since))?;
            }
        }
    }
    if json {
        let list: Vec<Value> = (list.iter())
            .map(|(one, why)| {
                let mut out = json!({ "name": one.name, "terminal": one.terminal, "since": one.since, "reachable": why.is_none() });
                if let Some(why) = why {
                    out["why"] = why.clone().into();
                }
                out
            })
            .collect();
        return Ok(format!("{}\n", json!({ "listeners": list })));
    }
    if list.is_empty() {
        return Ok("Nobody is listening\n".into());
    }
    let mut out = String::new();
    for (one, why) in list {
        let name = &one.name;
        let more = why.map_or_else(String::new, |why| format!(": nothing can be sent, {why}"));
        writeln!(out, "{name}  in {}{more}", one.terminal)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_there_is_to_say_follows_from_what_it_knows() {
        use Knows::{Its, Starts, Waits};
        use Stands::{Held, Ready, Still};
        let say = |knew, now| to_say(knew, now);
        for now in [Held, Ready, Still] {
            assert_eq!(say(None, Some(now)), Some(Say::Yours));
        }
        for knew in [Its, Waits, Starts] {
            assert_eq!(say(Some(knew), None), Some(Say::Taken));
        }
        assert_eq!(say(None, None), None);
        assert_eq!(say(Some(Waits), Some(Ready)), Some(Say::Start));
        assert_eq!(say(Some(Starts), Some(Held)), Some(Say::Wait));
        // Parked or finished while it waited isn't a start, and one that was
        // never held up has nothing to start.
        assert_eq!(say(Some(Waits), Some(Still)), None);
        assert_eq!(say(Some(Its), Some(Ready)), None);
        // Once told, it isn't told again.
        for knew in [None, Some(Its), Some(Waits), Some(Starts)] {
            for now in [Held, Ready, Still] {
                let then = learned(knew, now);
                assert_eq!(say(Some(then), Some(now)), None, "{knew:?} {now:?}");
            }
        }
    }
}
