//! What the panel needs of this computer when its window is on another one. It
//! runs every command here, as it does at home, but it can't watch, read or
//! write the files beside the list by itself. And its window has other spaces,
//! so it may never say which ones there are: see `far` in main.rs.

use crate::edit;
use crate::files;
use crate::herdr;
use crate::pictures::{LARGEST_FILE, Shelf, TOO_LARGE_FILE};
use crate::store::{Result, Store};
use clap::Subcommand;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// How long a wait for a change lasts. Herdr gives a command half a minute, and
/// what nobody waits for any more shouldn't stay much longer.
const PATIENCE: Duration = Duration::from_secs(20);
const LOOK: Duration = Duration::from_millis(100);

/// As much of a file as fits in what Herdr passes on at once, which is 8 MiB.
/// Base64 makes it a third longer.
const PART: u64 = 4 * 1024 * 1024;

/// A file that stopped coming is given up after this long.
const STRANDED: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Subcommand)]
pub enum Far {
    /// Wait for a change, but not for long. It says where the list is now, to go
    /// on from
    Changed {
        #[arg(long, value_name = "WHERE")]
        since: Option<String>,
    },
    /// Print a part of a copied file, or of one that is written for somebody to
    /// open, in Base64
    Read {
        file: String,
        #[arg(long, default_value_t = 0)]
        from: u64,
    },
    /// Take parts of a file that is to be attached, in Base64
    Send {
        key: String,
        #[arg(long, default_value_t = 0)]
        at: u64,
        parts: Vec<String>,
    },
    /// Attach what was sent
    Attach { key: String, name: String },
    /// Print the unsaved text of a space, or put another one in its place
    Draft {
        space: String,
        #[arg(long, allow_hyphen_values = true)]
        text: Option<String>,
    },
}

pub fn run(what: Far, dir: &Path, shelf: &Shelf) -> Result<String> {
    let said = match what {
        Far::Changed { since } => changed(&dir.join("herdbook.db"), shelf, since.as_deref()),
        Far::Read { file, from } => read(shelf, &file, from)?,
        Far::Send { key, at, parts } => send(shelf, &key, at, &parts)?,
        Far::Attach { key, name } => attach(shelf, &key, &name)?,
        Far::Draft { space, text } => {
            let spaces = Store::open(&dir.join("herdbook.db"))?.spaces()?;
            let space = (spaces.iter().find(|s| s.id == space)).ok_or("this space has gone")?;
            edit::far_draft(shelf, &space.id, text.as_deref())?
        }
    };
    Ok(format!("{said}\n"))
}

/// What an agent points at meanwhile comes with it. The first time that isn't
/// asked for: whatever is there has been shown.
fn changed(list: &Path, shelf: &Shelf, since: Option<&str>) -> Value {
    let began = Instant::now();
    loop {
        let wish = herdr::wish(shelf);
        let at = format!("{}.{}", changes(list), wish["at"]);
        let new = since.is_some_and(|since| since != at);
        if new || since.is_none() || began.elapsed() >= PATIENCE {
            let pointed = new && since.is_some_and(|s| last(s) != last(&at));
            return json!({ "at": at, "wish": if pointed { wish } else { Value::Null } });
        }
        std::thread::sleep(LOOK);
    }
}

/// When the agent did that, at the end of where the list is.
fn last(at: &str) -> Option<&str> {
    Some(at.split_once('.')?.1)
}

/// How often the list was changed, as SQLite counts it in the list itself. Read
/// like any file: to open the list would take longer than all the rest.
fn changes(list: &Path) -> u32 {
    let count = || -> std::io::Result<u32> {
        let mut four = [0; 4];
        let mut file = File::open(list)?;
        file.seek(SeekFrom::Start(24))?;
        file.read_exact(&mut four)?;
        Ok(u32::from_be_bytes(four))
    };
    count().unwrap_or(0) // no list yet
}

/// What `play` and `refer` write.
fn is_written(name: &str) -> bool {
    let file = (name.strip_prefix("play/")).or(name.strip_prefix("tasks/"));
    file.is_some_and(|file| !file.starts_with('.') && !file.contains(['/', '\\']))
}

fn read(shelf: &Shelf, name: &str, from: u64) -> Result<Value> {
    if !shelf.has(name) && !is_written(name) {
        return Err(format!("there is no copy called {name}").into());
    }
    let mut file = File::open(shelf.folder().join(name))?;
    let size = file.metadata()?.len();
    let mut bytes = Vec::new();
    file.seek(SeekFrom::Start(from))?;
    file.take(PART).read_to_end(&mut bytes)?;
    Ok(json!({ "size": size, "data": encode(&bytes) }))
}

/// Where a file is while it is coming. The window makes the key up.
fn coming(shelf: &Shelf, key: &str) -> Result<PathBuf> {
    let plain = (1..=40).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric());
    if !plain {
        return Err("a key has only letters and digits".into());
    }
    Ok(shelf.folder().join("coming").join(key))
}

/// A text that was sent ahead. It is used once.
pub fn sent(shelf: &Shelf, key: &str) -> Result<String> {
    let came = coming(shelf, key)?;
    let text = fs::read_to_string(&came).map_err(|e| format!("a long text didn't arrive: {e}"))?;
    let _ = fs::remove_file(&came);
    Ok(text)
}

/// It says where each part belongs, so one that is sent twice does no harm. The
/// first one begins the file, and the others may come in any order: the window
/// doesn't go on before all of them are here.
fn send(shelf: &Shelf, key: &str, at: u64, parts: &[String]) -> Result<Value> {
    let to = coming(shelf, key)?;
    let bytes: Option<Vec<_>> = parts.iter().map(|part| decode(part)).collect();
    let bytes = bytes.ok_or("what was sent isn't Base64")?.concat();
    let end = at.saturating_add(bytes.len() as u64);
    if end > LARGEST_FILE {
        let _ = fs::remove_file(&to);
        return Err(TOO_LARGE_FILE.into());
    }
    if at == 0 {
        give_up(to.parent().unwrap_or(&to));
        fs::create_dir_all(to.parent().unwrap_or(&to))?;
        File::create(&to)?;
    }
    let mut file = File::options().write(true).open(&to)?;
    file.seek(SeekFrom::Start(at))?;
    file.write_all(&bytes)?;
    Ok(json!({ "at": end }))
}

fn give_up(folder: &Path) {
    let old = |file: &Path| {
        let changed = fs::metadata(file).and_then(|about| about.modified());
        changed.is_ok_and(|at| {
            (SystemTime::now().duration_since(at)).is_ok_and(|since| since > STRANDED)
        })
    };
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        if old(&file.path()) {
            let _ = fs::remove_file(file.path());
        }
    }
}

fn attach(shelf: &Shelf, key: &str, name: &str) -> Result<Value> {
    let came = coming(shelf, key)?;
    // What kind of file it is also shows in the name.
    let kind = Path::new(name).extension().and_then(|kind| kind.to_str());
    let kind = kind.filter(|kind| kind.bytes().all(|b| b.is_ascii_alphanumeric()));
    let named = came.with_extension(kind.unwrap_or("file"));
    fs::rename(&came, &named)?;
    let text = files::attach_as(shelf, &named, name);
    let _ = fs::remove_file(&named);
    Ok(json!({ "text": text? }))
}

const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let all = (three.iter().enumerate()).fold(0, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            let sign = SIGNS[(all >> (18 - 6 * i) & 63) as usize];
            out.push(if i <= three.len() { sign.into() } else { '=' });
        }
    }
    out
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let text = text.as_bytes();
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let signs = text.strip_suffix(b"==").or(text.strip_suffix(b"="));
    let signs = signs.unwrap_or(text);
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    for four in signs.chunks(4) {
        let mut all = 0;
        for (i, sign) in four.iter().enumerate() {
            let n = match sign {
                b'A'..=b'Z' => sign - b'A',
                b'a'..=b'z' => sign - b'a' + 26,
                b'0'..=b'9' => sign - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            all |= u32::from(n) << (18 - 6 * i);
        }
        out.extend_from_slice(&all.to_be_bytes()[1..four.len()]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_come_back_as_they_were() {
        for (plain, coded) in [
            ("", ""),
            ("M", "TQ=="),
            ("Ma", "TWE="),
            ("Man", "TWFu"),
            ("Many", "TWFueQ=="),
        ] {
            assert_eq!(encode(plain.as_bytes()), coded);
            assert_eq!(decode(coded).unwrap(), plain.as_bytes());
        }
        let all: Vec<u8> = (0..=255).cycle().take(1000).collect();
        assert_eq!(decode(&encode(&all)).unwrap(), all);
        for wrong in ["TQ", "TQ=", "T*==", "T=Q=", "====", "TWFu\n"] {
            assert_eq!(decode(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_wait_ends_with_the_next_change() {
        let dir = tempfile::tempdir().unwrap();
        let (list, shelf) = (dir.path().join("herdbook.db"), Shelf::beside(dir.path()));
        let none = changed(&list, &shelf, None);
        let mut store = Store::open(&list).unwrap();
        let first = changed(&list, &shelf, none["at"].as_str());
        assert_ne!(first["at"], none["at"]);
        store.add_space("auth", None).unwrap();
        let second = changed(&list, &shelf, first["at"].as_str());
        assert_ne!(second["at"], first["at"]);
        assert_eq!(second["wish"], Value::Null);

        let later = std::thread::spawn({
            let list = list.clone();
            move || {
                std::thread::sleep(Duration::from_millis(300));
                let mut store = Store::open(&list).unwrap();
                store.add_space("docs", None).unwrap();
            }
        });
        let began = Instant::now();
        let third = changed(&list, &shelf, second["at"].as_str());
        assert_ne!(third["at"], second["at"]);
        assert!(began.elapsed() >= Duration::from_millis(200), "it waited");
        later.join().unwrap();
    }

    #[test]
    fn what_an_agent_points_at_comes_once() {
        let dir = tempfile::tempdir().unwrap();
        let (list, shelf) = (dir.path().join("herdbook.db"), Shelf::beside(dir.path()));
        let mut store = Store::open(&list).unwrap();
        let wish = json!({ "id": "k3f", "terminal": "t7", "by": "auth/builder", "at": 5 });
        let before = changed(&list, &shelf, None);
        shelf.write("focus.json", &wish.to_string()).unwrap();
        let now = changed(&list, &shelf, before["at"].as_str());
        assert_eq!(now["wish"]["id"], "k3f");
        assert!(now["wish"]["age"].as_i64().unwrap() > 0);
        store.add_space("auth", None).unwrap();
        let then = changed(&list, &shelf, now["at"].as_str());
        assert_eq!(then["wish"], Value::Null, "only the list has changed");
        let first = changed(&list, &shelf, None);
        assert_eq!(first["wish"], Value::Null, "it was there before");
    }

    #[test]
    fn a_file_comes_in_parts() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Shelf::beside(dir.path());
        let part = |text: &str| vec![encode(text.as_bytes())];
        send(&shelf, "a1", 0, &part("one, ")).unwrap();
        send(&shelf, "a1", 5, &part("two, ")).unwrap();
        send(&shelf, "a1", 5, &part("two, ")).unwrap(); // once more, as it got no answer
        send(&shelf, "a1", 10, &[part("th"), part("ree")].concat()).unwrap();
        assert!(send(&shelf, "b2", 99, &part("late")).is_err()); // without a first one
        let done = attach(&shelf, "a1", "All of it.txt").unwrap();
        let text = done["text"].as_str().unwrap();
        let name = text
            .strip_prefix("[All of it.txt](")
            .unwrap()
            .trim_end_matches(')');
        let back = read(&shelf, name, 0).unwrap();
        assert_eq!(
            decode(back["data"].as_str().unwrap()).unwrap(),
            b"one, two, three"
        );
        assert_eq!(back["size"], 15);
        assert_eq!(read(&shelf, name, 15).unwrap()["data"], "");
        let left = fs::read_dir(shelf.folder().join("coming")).unwrap();
        assert_eq!(left.count(), 0);
    }

    #[test]
    fn only_what_the_list_has_can_be_read_and_nothing_goes_elsewhere() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Shelf::beside(dir.path());
        shelf.write("focus.json", "{}").unwrap();
        shelf.write("tasks/k3f-rotate.md", "Rotate").unwrap();
        assert_eq!(read(&shelf, "tasks/k3f-rotate.md", 0).unwrap()["size"], 6);
        for name in [
            "focus.json",
            "../herdbook.db",
            "/etc/hosts",
            "",
            "tasks/",
            "tasks/..",
            "tasks/../focus.json",
            "play/../../herdbook.db",
        ] {
            assert!(read(&shelf, name, 0).is_err(), "{name}");
        }
        for key in ["", "../a", "a/b", "a.b", &"a".repeat(41)] {
            assert!(send(&shelf, key, 0, &[]).is_err(), "{key}");
            assert!(attach(&shelf, key, "a.txt").is_err(), "{key}");
        }
    }
}
