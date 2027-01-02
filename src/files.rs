//! Files that somebody drops into a text. Pictures, movies and HTML pages are
//! shown in it. Everything else becomes a link to a copy, which the panel shows in
//! its folder and never opens: a link can have been written by an agent too.

use crate::pictures::{Kept, Shelf, read, start};
use crate::store::Result;
use crate::{movies, pages};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Copies a file, and says what to write in the text it was dropped into. Any
/// file will do: what can't be shown is linked to.
pub fn attach(shelf: &Shelf, from: &Path) -> Result<String> {
    attach_as(shelf, from, &title(from))
}

/// The same for what a paste holds that isn't text: files, or a picture.
pub fn pasted(shelf: &Shelf) -> Result<Vec<String>> {
    let to = Aside::new("png");
    let mut c = Command::new("osascript");
    c.args(["-l", "JavaScript", "-e", include_str!("paste.js")])
        .arg(&to.0);
    // Tests have one of their own, and leave the person's alone.
    c.args(std::env::var_os("HERDBOOK_PASTEBOARD"));
    let out = c.stdin(Stdio::null()).output();
    let out = out.map_err(|_| "only macOS can say what was copied")?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        return Err(format!("what was copied can't be read: {}", why.trim()).into());
    }
    let paths = String::from_utf8(out.stdout)?;
    let paths = paths.strip_suffix('\n').unwrap_or(&paths);
    if paths.is_empty() {
        return Err("there is nothing to attach in what was copied".into());
    }
    (paths.split('\0').map(Path::new))
        .map(|from| match from == to.0 {
            true => attach_as(shelf, from, "Pasted picture.png"),
            false => attach(shelf, from),
        })
        .collect()
}

pub fn attach_as(shelf: &Shelf, from: &Path, name: &str) -> Result<String> {
    let from = &std::path::absolute(from)?;
    let no = |why: &str| format!("{name}: {why}");
    let about = std::fs::metadata(from).map_err(|e| no(&e.to_string()))?;
    if about.is_dir() {
        return Err(no("a folder can't be attached, only files").into());
    }
    if !about.is_file() {
        return Err(no("not a file").into());
    }
    let link = || {
        let copy = (shelf.keep_file(from, &called(name))).map_err(|e| no(&e.to_string()))?;
        Ok::<_, Box<dyn std::error::Error>>(format!("[{}]({copy})", label(name)))
    };
    let Some((kept, whole)) = shown(shelf, from) else {
        return link();
    };
    let caption = Path::new(name).file_stem().unwrap_or_default();
    let caption = label(&caption.to_string_lossy());
    let picture = match kept.movie {
        Some(movie) => format!("![{caption}]({movie}){{still={}}}", kept.picture),
        None => format!("![{caption}]({})", kept.picture),
    };
    // A picture of it isn't all that there is.
    Ok(if whole {
        picture
    } else {
        format!("{picture}\n{}", link()?)
    })
}

/// Whether it can only be the name of such a copy, and leads nowhere else.
pub fn is_file(name: &str) -> bool {
    (name.split_once('_')).is_some_and(|(sum, called)| {
        sum.len() == 16
            && sum.bytes().all(|b| b.is_ascii_hexdigit())
            && !called.is_empty()
            && called.chars().all(plain)
    })
}

/// Shows a copy in its folder.
pub fn reveal(file: &Path) -> Result<()> {
    let mut c = if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg("-R").arg(file);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(file.parent().unwrap_or(file));
        c
    };
    match c.stdin(Stdio::null()).output() {
        Ok(out) if out.status.success() => Ok(()),
        _ => Err(format!("its folder can't be shown. The file is {}", file.display()).into()),
    }
}

fn plain(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')
}

/// What it was called before it was copied, should it be a copy already.
fn title(from: &Path) -> String {
    let name = from.file_name().unwrap_or_default().to_string_lossy();
    match name.split_once('_') {
        Some((_, before)) if is_file(&name) => before.into(),
        _ => name.into(),
    }
}

/// The end of the copy's name. Whoever reads a text takes it apart at spaces,
/// brackets and quotes, so it has none.
fn called(name: &str) -> String {
    let words = |text: &str, most: usize| {
        let parts = text.split(|c| !plain(c)).filter(|part| !part.is_empty());
        let all = parts.collect::<Vec<_>>().join("-");
        let all = all.trim_matches(['.', '-']);
        all[..all.len().min(most)].to_string()
    };
    let name = Path::new(name);
    let stem = words(&name.file_stem().unwrap_or_default().to_string_lossy(), 60);
    let kind = words(&name.extension().unwrap_or_default().to_string_lossy(), 12);
    let stem = if stem.is_empty() { "file" } else { &stem };
    if kind.is_empty() {
        stem.into()
    } else {
        format!("{stem}.{kind}")
    }
}

/// A file's name as the words of a link. What means something in Markdown is
/// replaced and not escaped, so that it reads well while somebody writes.
fn label(name: &str) -> String {
    let name: String = (name.chars())
        .map(|c| match c {
            '[' | '{' => '(',
            ']' | '}' => ')',
            '`' | '*' | '\\' | '<' | '>' | '|' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The copies that show a file, and whether they are all of it. None when it can't
/// be shown, for whatever reason.
fn shown(shelf: &Shelf, from: &Path) -> Option<(Kept, bool)> {
    if pages::is_page(from) {
        let page = String::from_utf8(read(from).ok()?).ok()?;
        if pages::outside(&page).is_some() {
            return None;
        }
        let still = Aside::new("still");
        look(from, &still.0)?;
        let kept = shelf.keep_either(from, Some(&still.0));
        return Some((kept.ok()?, true));
    }
    if movies::is_movie(&start(from).ok()?) {
        let kept = shelf.keep_either(from, None).or_else(|_| {
            let still = Aside::new("still");
            look(from, &still.0).ok_or("no picture")?;
            shelf.keep_either(from, Some(&still.0))
        });
        return Some((kept.ok()?, true));
    }
    let whole = |picture| Kept {
        picture,
        movie: None,
    };
    let on_its_side = read(from).is_ok_and(|bytes| sideways(&bytes).is_some());
    if !on_its_side && let Ok(picture) = shelf.keep(from) {
        return Some((whole(picture), true));
    }
    let kind = from.extension()?.to_string_lossy().to_ascii_lowercase();
    let photo = match &*kind {
        "jpg" | "jpeg" | "heic" | "heif" | "avif" | "webp" | "bmp" => true,
        "png" | "gif" | "svg" | "tif" | "tiff" => false,
        _ => return None,
    };
    // Lines and letters stay sharp in a PNG, if it doesn't get too large.
    let ways = [("png", 4000), ("jpeg", 4000), ("jpeg", 2400)];
    let picture = (ways.iter().filter(|(to, _)| !photo || *to == "jpeg"))
        .find_map(|(to, most)| converted(shelf, from, to, *most))
        .or_else(|| shelf.keep(from).ok())?;
    Some((whole(picture), photo))
}

/// A picture of another kind, or one that is too large or lies on its side, as one
/// that can be shown. macOS brings what it takes. Elsewhere there is none.
fn converted(shelf: &Shelf, from: &Path, to: &str, most: u32) -> Option<String> {
    let new = Aside::new(to);
    let most = most.to_string();
    let mut how = vec!["-s", "format", to];
    if to == "jpeg" {
        how.extend(["-s", "formatOptions", "85"]);
    }
    // It would make a small one larger.
    if longest(from)? > most.parse().ok()? {
        how.extend(["-Z", &most]);
    }
    let mut bytes = sips(from, &how, &new)?;
    if let Some((_, _, degrees)) = sideways(&bytes) {
        bytes = sips(&new.0, &["-r", degrees], &Aside::new("turned"))?;
        // It turns the picture, and leaves the mark that says to turn it.
        if let Some((at, upright, _)) = sideways(&bytes) {
            bytes[at..at + 2].copy_from_slice(&upright);
        }
    }
    shelf.keep_bytes(&bytes).ok()
}

fn sips(from: &Path, how: &[&str], to: &Aside) -> Option<Vec<u8>> {
    let mut c = Command::new("sips");
    c.args(how).arg(from).arg("--out").arg(&to.0);
    c.stdin(Stdio::null()).output().ok()?;
    // It also says that all went well when nothing did.
    std::fs::read(&to.0).ok()
}

/// Cameras save what they see and note how they were held. Not everything that
/// shows a photo reads that. Where the note is, what it says for an upright one,
/// and by how much to turn this one.
fn sideways(jpeg: &[u8]) -> Option<(usize, [u8; 2], &'static str)> {
    let start = jpeg.get(..jpeg.len().min(1 << 16))?;
    let start = start.starts_with(&[0xff, 0xd8]).then_some(start)?;
    let at = start.windows(6).position(|w| w == b"Exif\0\0")? + 6;
    let notes = &jpeg[at..];
    let big = match notes.get(..2)? {
        b"MM" => true,
        b"II" => false,
        _ => return None,
    };
    let number = |at: usize, len: usize| {
        let bytes = notes.get(at..at.checked_add(len)?)?;
        let add = |n: usize, b: &u8| n << 8 | usize::from(*b);
        Some(match big {
            true => bytes.iter().fold(0, add),
            false => bytes.iter().rev().fold(0, add),
        })
    };
    let first = number(4, 4)?;
    let entry = (0..number(first, 2)?)
        .map(|i| first + 2 + 12 * i)
        .find(|entry| number(*entry, 2) == Some(0x0112))?;
    let degrees = match number(entry + 8, 2)? {
        3 => "180",
        6 => "90",
        8 => "270",
        _ => return None,
    };
    Some((at + entry + 8, if big { [0, 1] } else { [1, 0] }, degrees))
}

fn longest(picture: &Path) -> Option<u32> {
    let mut c = Command::new("sips");
    c.args(["-g", "pixelWidth", "-g", "pixelHeight"])
        .arg(picture);
    let out = c.stdin(Stdio::null()).output().ok()?;
    let out = String::from_utf8_lossy(&out.stdout).into_owned();
    (out.lines().skip(1))
        .filter_map(|line| line.split_once(": ")?.1.split('.').next()?.parse().ok())
        .max()
}

/// What macOS shows of a file when one looks at it in its folder.
fn look(from: &Path, to: &Path) -> Option<()> {
    let folder = Aside::new("look");
    std::fs::create_dir(&folder.0).ok()?;
    let mut c = Command::new("qlmanage");
    c.args(["-t", "-s", "1400", "-o"]).arg(&folder.0).arg(from);
    c.stdin(Stdio::null()).output().ok()?;
    let made = std::fs::read_dir(&folder.0).ok()?.next()?.ok()?.path();
    std::fs::rename(made, to).ok()
}

/// A file or a folder that is gone when it is no longer needed.
struct Aside(PathBuf);

impl Aside {
    fn new(kind: &str) -> Self {
        let me = (std::process::id(), std::thread::current().id());
        let name = format!("herdbook-{}-{:?}.{kind}", me.0, me.1);
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_names_are_files() {
        assert!(is_file("0123456789abcdef_notes.pdf"));
        for no in [
            "../0123456789abcdef_a.pdf",
            "0123456789abcdef_a/../../b",
            "0123456789abcdef_",
            "0123456789abcdef_a b.pdf",
            "0123456789abcde_a.pdf",
            "0123456789abcdef-8x4.png",
            "0123456789abcdef.mp4",
            "notes.pdf",
        ] {
            assert!(!is_file(no), "{no}");
        }
    }

    #[test]
    fn what_a_copy_is_called() {
        let long = format!("{}.markdown-and-more", "a".repeat(200));
        for (name, end, words) in [
            ("notes.pdf", "notes.pdf", "notes.pdf"),
            (
                "Q3 [final]  (2)*.tar.gz",
                "Q3-final-2-.tar.gz",
                "Q3 (final) (2)-.tar.gz",
            ),
            (
                "\u{5de}\u{5e1}\u{5de}\u{5da}.pdf",
                "file.pdf",
                "\u{5de}\u{5e1}\u{5de}\u{5da}.pdf",
            ),
            (".env", "env", ".env"),
            ("a\nb`c", "a-b-c", "a b-c"),
            ("0123456789abcdef_notes.pdf", "notes.pdf", "notes.pdf"),
            (&long, &format!("{}.markdown-and", "a".repeat(60)), &long),
        ] {
            let title = title(Path::new(name));
            assert_eq!(called(&title), end, "{name}");
            assert_eq!(label(&title), words, "{name}");
            assert!(is_file(&format!("0123456789abcdef_{end}")), "{name}");
        }
    }

    /// The start of a photo with a note about how the camera was held.
    pub fn held(big: bool, how: u8) -> Vec<u8> {
        let number = |n: u32, len: usize| match big {
            true => n.to_be_bytes()[4 - len..].to_vec(),
            false => n.to_le_bytes()[..len].to_vec(),
        };
        let mut notes = if big { b"MM".to_vec() } else { b"II".to_vec() };
        for (n, len) in [(42, 2), (8, 4), (2, 2)] {
            notes.extend(number(n, len));
        }
        for (tag, n) in [(0x010f, 7), (0x0112, u32::from(how))] {
            for (n, len) in [(tag, 2), (3, 2), (1, 4), (n, 2), (0, 2)] {
                notes.extend(number(n, len));
            }
        }
        notes.extend([0; 4]);
        let mut all = b"\xff\xd8\xff\xe1".to_vec();
        all.extend(u16::try_from(notes.len() + 8).unwrap().to_be_bytes());
        [all, b"Exif\0\0".to_vec(), notes].concat()
    }

    #[test]
    fn photos_that_lie_on_their_side() {
        for big in [true, false] {
            for (how, turn) in [
                (1, None),
                (3, Some("180")),
                (6, Some("90")),
                (8, Some("270")),
            ] {
                let photo = held(big, how);
                let found = sideways(&photo);
                assert_eq!(found.map(|(_, _, degrees)| degrees), turn, "{big} {how}");
                if let Some((at, upright, _)) = found {
                    let mut photo = photo.clone();
                    photo[at..at + 2].copy_from_slice(&upright);
                    assert_eq!(photo, held(big, 1));
                }
                for end in 0..photo.len() - 8 {
                    assert_eq!(sideways(&photo[..end]), None, "{end}");
                }
            }
        }
        // It leads to nowhere, and says there is a lot.
        let mut wrong = held(true, 6);
        wrong[16..20].copy_from_slice(&[0xff; 4]);
        assert_eq!(sideways(&wrong), None);
    }
}
