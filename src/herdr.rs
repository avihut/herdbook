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
    name: Option<String>,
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
    parse(&listing()?, terminal)
}

/// Every agent Herdr sees: its terminal, and the name it goes by.
pub fn agents() -> Result<Vec<(String, String)>> {
    Ok((everyone(&listing()?)?.into_iter())
        .filter_map(|(terminal, here)| Some((terminal, here.agent?)))
        .collect())
}

fn listing() -> Result<Vec<u8>> {
    let out = Command::new("herdr-app").arg("ls").output()?;
    if !out.status.success() {
        return Err("Herdr isn't running".into());
    }
    Ok(out.stdout)
}

/// What an agent goes by in its space: the name of its pane, else of its tab,
/// else its app. The panel must agree: `agentName` in mods/herdbook/lib.js.
fn agent_name(pane: Option<&str>, tab: Option<&str>, app: &str) -> String {
    let pane = pane.map(one_line).filter(|name| !name.is_empty());
    // A tab that nobody named is called by its place, and `herdr-app ls` says no
    // more about it than that: a number is no name.
    let tab = || (tab.map(one_line)).filter(|name| name.bytes().any(|b| !b.is_ascii_digit()));
    pane.or_else(tab).unwrap_or_else(|| one_line(app))
}

/// Every terminal, with who is in it.
fn everyone(json: &[u8]) -> Result<Vec<(String, Here)>> {
    let listing: Listing = serde_json::from_slice(json)?;
    Ok((listing.spaces.into_iter())
        .flat_map(|space| {
            let space_name = one_line(&space.name);
            let terminals = space.tabs.into_iter().flat_map(|tab| {
                (tab.terminals.into_iter()).map(move |found| (tab.name.clone(), found))
            });
            terminals.map(move |(tab, found)| {
                let here = Here {
                    agent: found.app.map(|app| {
                        let name = agent_name(found.name.as_deref(), tab.as_deref(), &app);
                        format!("{space_name}/{name}")
                    }),
                    id: space.id.clone(),
                    space: space_name.clone(),
                };
                (found.terminal, here)
            })
        })
        .collect())
}

fn parse(json: &[u8], terminal: &str) -> Result<Option<Here>> {
    let mut all = everyone(json)?.into_iter();
    Ok(all.find(|(id, _)| id == terminal).map(|(_, here)| here))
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

/// What an agent pointed at last, and how long ago: the clock of whoever asks
/// may be another one.
pub fn wish(shelf: &Shelf) -> Value {
    let said = std::fs::read_to_string(shelf.folder().join(WISH)).unwrap_or_default();
    let mut wish: Value = serde_json::from_str(&said).unwrap_or_default();
    if let (Some(at), Ok(now)) = (wish["at"].as_i64(), now()) {
        wish["age"] = json!(now - at);
    }
    wish
}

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

    /// The panel goes by the same cases, see tests/panel.test.js.
    #[test]
    fn an_agent_is_called_by_its_pane_its_tab_or_its_app() {
        let cases: Vec<Value> =
            serde_json::from_str(include_str!("../tests/names.json")).expect("readable");
        for case in cases {
            let ls = json!({ "spaces": [{ "id": "sp", "name": case["space"], "tabs": [{
                "name": case["tab"],
                "terminals": [{ "terminal": "t1", "app": case["app"], "name": case["pane"] }],
            }] }] });
            let here = parse(ls.to_string().as_bytes(), "t1").expect("readable");
            let agent = here.expect("listed").agent;
            assert_eq!(agent.as_deref(), case["name"].as_str(), "{}", case["why"]);
        }
    }
}
