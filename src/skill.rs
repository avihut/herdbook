//! The skill that teaches agents to use the list. It is part of the command, so
//! it always describes the version that is installed.

use crate::store::Result;
use std::fs;
use std::path::{Path, PathBuf};

const NAME: &str = "herdbook";
const FILES: [(&str, &str); 2] = [
    ("SKILL.md", include_str!("../skills/herdbook/SKILL.md")),
    (
        "composing.md",
        include_str!("../skills/herdbook/composing.md"),
    ),
];
/// Where most agents look. These two have a folder of their own.
const SHARED: &str = ".agents";
const OTHERS: [&str; 2] = [".claude", ".gemini/config"];

pub fn show() -> String {
    FILES
        .map(|(name, text)| format!("<!-- {name} -->\n{text}"))
        .join("\n")
}

/// Also how it is brought up to date. Says what it did.
pub fn install(dir: Option<PathBuf>) -> Result<String> {
    let (root, home) = places(dir)?;
    let folder = root.join(NAME);
    fs::create_dir_all(&folder)?;
    for (name, text) in FILES {
        fs::write(folder.join(name), text)?;
    }
    let mut out = format!("Installed in {}\n", folder.display());
    for link in links(home.as_deref()) {
        match fs::symlink_metadata(&link) {
            Err(_) => {
                if let Some(parent) = link.parent() {
                    fs::create_dir_all(parent)?;
                }
                point(&link, &folder)?;
                out += &format!("Linked from {}\n", link.display());
            }
            Ok(_) if leads_to(&link, &folder) => {}
            Ok(_) => out += &format!("Left alone, it is something else: {}\n", link.display()),
        }
    }
    Ok(out + "Agents see it from their next session on\n")
}

/// Takes away what `install` wrote, and nothing else.
pub fn uninstall(dir: Option<PathBuf>) -> Result<String> {
    let (root, home) = places(dir)?;
    let folder = root.join(NAME);
    if !folder.join(FILES[0].0).is_file() {
        return Err(format!("it isn't installed in {}", root.display()).into());
    }
    for link in links(home.as_deref()) {
        let ours = fs::symlink_metadata(&link).is_ok_and(|m| m.is_symlink());
        if ours && leads_to(&link, &folder) {
            fs::remove_file(&link)?;
        }
    }
    for (name, _) in FILES {
        let _ = fs::remove_file(folder.join(name));
    }
    let _ = fs::remove_dir(&folder); // stays if there is anything else in it
    Ok(format!("Removed from {}\n", root.display()))
}

/// The folder for skills, and the home folder if others get a link to it.
fn places(dir: Option<PathBuf>) -> Result<(PathBuf, Option<PathBuf>)> {
    if let Some(dir) = dir {
        return Ok((dir, None));
    }
    let home = std::env::home_dir().ok_or("there is no home folder. Say where with --dir")?;
    Ok((home.join(SHARED).join("skills"), Some(home)))
}

/// Only for agents that are there.
fn links(home: Option<&Path>) -> Vec<PathBuf> {
    let found = OTHERS.iter().filter_map(|agent| {
        let folder = home?.join(agent);
        folder.is_dir().then(|| folder.join("skills").join(NAME))
    });
    found.collect()
}

fn leads_to(link: &Path, folder: &Path) -> bool {
    matches!((link.canonicalize(), folder.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

#[cfg(unix)]
fn point(link: &Path, folder: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(folder, link)
}

#[cfg(windows)]
fn point(link: &Path, folder: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(folder, link)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use std::process::Command;

    /// The commands in the examples and in the running text, as a shell would
    /// read them.
    fn examples() -> Vec<Vec<String>> {
        let mut lines = Vec::new();
        for (_, text) in FILES {
            lines.extend(text.lines().filter(|l| l.starts_with("herdbook ")));
            let quoted = text.split('`').skip(1).step_by(2);
            lines.extend(quoted.filter(|q| q.starts_with("herdbook ") && !q.contains('…')));
        }
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("notes.md"), "").unwrap();
        let read = |line: &str| {
            let script = format!("herdbook() {{ printf '%s\\n' herdbook \"$@\"; }}\n{line}");
            let mut sh = Command::new("sh");
            let out = sh.args(["-c", &script]).current_dir(&dir).output().unwrap();
            assert!(out.status.success(), "{line}");
            let words = String::from_utf8(out.stdout).unwrap();
            words.lines().map(String::from).collect()
        };
        lines.into_iter().map(read).collect()
    }

    #[test]
    fn every_example_is_a_command() {
        let all = examples();
        assert!(all.len() > 20, "{all:?}");
        for words in all {
            // "`herdbook ask` with …" names a command, and leaves out the rest.
            if words.len() == 2 {
                let help = [words, vec!["--help".into()]].concat();
                let shown = crate::Cli::try_parse_from(&help).err().unwrap();
                assert_eq!(
                    shown.kind(),
                    clap::error::ErrorKind::DisplayHelp,
                    "{help:?}"
                );
            } else if let Err(e) = crate::Cli::try_parse_from(&words) {
                assert_eq!(
                    e.kind(),
                    clap::error::ErrorKind::DisplayHelp,
                    "{words:?}: {e}"
                );
            }
        }
    }

    /// Agents choose a skill by its description, which may have 1024 letters.
    #[test]
    fn the_skill_is_one() {
        let (_, text) = FILES[0];
        let head = text
            .strip_prefix("---\nname: herdbook\ndescription: ")
            .unwrap();
        let (description, body) = head.split_once("\n---\n").unwrap();
        assert!(description.len() <= 1024 && !description.contains(['\n', '<']));
        assert!(!description.contains(": "), "it would end the YAML value");
        assert!(body.lines().count() < 100, "it is read in full every time");
    }
}
