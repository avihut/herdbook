//! Finding out where we are. Herdr puts the terminal's id in the environment,
//! and `herdr-app ls` says which space and which agent that terminal is.

use crate::ops::one_line;
use serde::Deserialize;
use std::process::Command;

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

pub fn here() -> Option<Here> {
    let terminal = std::env::var("HC_TERMINAL_ID").ok()?;
    let out = Command::new("herdr-app").arg("ls").output().ok()?;
    find(&out.stdout, &terminal)
}

fn find(json: &[u8], terminal: &str) -> Option<Here> {
    let listing: Listing = serde_json::from_slice(json).ok()?;
    listing.spaces.into_iter().find_map(|space| {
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
    })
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
        let agent = |t| find(LS, t).expect("listed").agent;
        assert_eq!(find(LS, "t1").expect("listed").space, "auth");
        assert_eq!(agent("t1"), None);
        assert_eq!(agent("t2").as_deref(), Some("auth/codex"));
        assert_eq!(agent("t3").as_deref(), Some("auth/builder"));
        assert_eq!(find(LS, "t9"), None);
        assert_eq!(find(b"not running", "t1"), None);
    }
}
