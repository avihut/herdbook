//! Finding out where we are. Herdr puts the terminal's id in the environment,
//! and `herdr-app ls` says which space and which agent that terminal is.

use crate::ops::one_line;
use crate::pictures::Shelf;
use crate::store::Result;
use crate::tell::now;
use serde::Deserialize;
use serde_json::{Value, json};
use std::fs::File;
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Deserialize)]
struct Listing {
    spaces: Vec<Space>,
}

#[derive(Deserialize)]
struct Space {
    id: String,
    name: String,
    #[serde(default)]
    tabs: Vec<Tab>,
}

#[derive(Deserialize)]
struct Tab {
    #[serde(default)]
    terminals: Vec<Terminal>,
}

#[derive(Deserialize)]
struct Terminal {
    terminal: String,
    app: Option<String>,
    name: Option<String>,
}

#[derive(Debug, PartialEq)]
pub struct Here {
    pub id: String,
    pub space: String,
    /// The agent in this terminal, or None when it is a person's shell.
    pub agent: Option<String>,
}

/// This terminal's id, when it is one of Herdr's.
pub fn terminal() -> Option<String> {
    std::env::var("HC_TERMINAL_ID")
        .ok()
        .filter(|t| !t.is_empty())
}

pub fn here() -> Option<Here> {
    find(&terminal()?).ok()?
}

/// Who is in a terminal. An error means that Herdr doesn't say, and None that
/// there is no such terminal.
pub fn find(terminal: &str) -> Result<Option<Here>> {
    let out = Command::new("herdr-app").arg("ls").output()?;
    if !out.status.success() {
        return Err("Herdr isn't running".into());
    }
    parse(&out.stdout, terminal)
}

fn parse(json: &[u8], terminal: &str) -> Result<Option<Here>> {
    let listing: Listing = serde_json::from_slice(json)?;
    Ok(listing.spaces.into_iter().find_map(|space| {
        let space_name = one_line(&space.name);
        let found =
            (space.tabs.into_iter().flat_map(|t| t.terminals)).find(|t| t.terminal == terminal)?;
        Some(Here {
            agent: found.app.map(|app| {
                let name = found.name.unwrap_or(app);
                format!("{space_name}/{name}")
            }),
            id: space.id,
            space: space_name,
        })
    }))
}

/// How long the panel gets to open and read the list. On a busy computer that
/// takes seconds, and asking again meanwhile would close what is opening.
const SHOWN: Duration = Duration::from_secs(10);

/// Has the panel show something beside a terminal, see mods/herdbook-focus: only
/// a mod can leave the keyboard where it is. `what` is the `id` of a task to
/// open, or the `ids` of some to highlight. Returns what the panel says became
/// of it, or nothing if it doesn't say.
pub fn show(shelf: &Shelf, what: Value, terminal: &str, by: &str) -> Result<Option<String>> {
    // One at a time: asked for twice at once, Herdr would close the mod again.
    std::fs::create_dir_all(shelf.folder())?;
    let turn = File::create(shelf.folder().join("focus.lock"))?;
    turn.lock()?;
    let mut wish = what;
    wish["terminal"] = json!(terminal);
    wish["by"] = json!(by);
    wish["at"] = json!(now()?);
    shelf.write(WISH, &wish.to_string())?;
    open()?;
    let since = Instant::now();
    while since.elapsed() < SHOWN {
        let said = std::fs::read_to_string(shelf.folder().join(WISH)).unwrap_or_default();
        let said: Value = serde_json::from_str(&said).unwrap_or_default();
        if let Some(answer) = said["answer"].as_str() {
            return Ok(Some(answer.into()));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(None)
}

const WISH: &str = "focus.json";

fn open() -> Result<()> {
    // Another one is a development copy, see scripts/panel.sh.
    let panel = std::env::var("HERDBOOK_PANEL").unwrap_or_else(|_| "herdbook".into());
    let which = json!({ "name": format!("{panel}-focus") }).to_string();
    let run = Command::new("herdr-app")
        .args(["do", "mod.open", &which])
        .output()
        .map_err(|e| format!("herdr-app: {e}"))?;
    if run.status.success() {
        return Ok(());
    }
    let said: Value = serde_json::from_slice(&run.stdout).unwrap_or_default();
    let why = said["error"].as_str().unwrap_or("Herdr isn't running");
    Err(format!("the panel can't show it: {}", one_line(why)).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LS: &[u8] = br#"{"spaces":[
        {"id":"sp1","name":"tidewater","folder":"/x","machine":null,"active":false,"tabs":[]},
        {"id":"sp2","name":"auth","tabs":[{"id":"tb1","terminals":[
            {"terminal":"t1","pane":"p1","status":null,"app":null,"name":null,"sub_agents":[]},
            {"terminal":"t2","status":"idle","app":"codex","name":null},
            {"terminal":"t3","status":"idle","app":"codex","name":"builder"}]}]}]}"#;

    #[test]
    fn finds_the_space_and_tells_agents_from_people() {
        let find = |t| parse(LS, t).expect("readable");
        let agent = |t| find(t).expect("listed").agent;
        assert_eq!(find("t1").expect("listed").space, "auth");
        assert_eq!(agent("t1"), None);
        assert_eq!(agent("t2").as_deref(), Some("auth/codex"));
        assert_eq!(agent("t3").as_deref(), Some("auth/builder"));
        assert_eq!(find("t9"), None);
        assert!(parse(b"not running", "t1").is_err());
    }
}
