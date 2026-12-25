//! Pictures in a text. The app draws only files from its own folder, and an
//! agent's screenshot is often gone by the time somebody looks. So each picture
//! that a text names is copied to a folder beside the list, and the text then
//! names the copy. Nothing else is ever drawn.

use crate::store::Result;
use std::io::Read;
use std::path::{Path, PathBuf};

const LARGEST: u64 = 10 * 1024 * 1024;
/// Drawn, every pixel takes four bytes of the app's memory.
const MOST_PIXELS: u64 = 40_000_000;

pub struct Shelf(PathBuf);

impl Shelf {
    pub fn beside(list: &Path) -> Self {
        Self(list.join("herdbook"))
    }

    /// Copies one picture, and says what the copy is called. The name is made
    /// from what is in it, so the same picture is there only once, and from its
    /// size, so the place for it is known before it is read.
    pub fn keep(&self, from: &Path) -> Result<String> {
        let no = |why: &str| format!("{}: {why}", from.display());
        let file = std::fs::File::open(from).map_err(|e| no(&e.to_string()))?;
        if !file.metadata()?.is_file() {
            return Err(no("not a file").into());
        }
        let mut bytes = Vec::new();
        file.take(LARGEST + 1).read_to_end(&mut bytes)?;
        self.keep_bytes(&bytes)
            .map_err(|e| no(&e.to_string()).into())
    }

    pub fn keep_bytes(&self, bytes: &[u8]) -> Result<String> {
        if bytes.len() as u64 > LARGEST {
            return Err("a picture can have 10 MB at most".into());
        }
        let (kind, width, height) =
            measure(bytes).ok_or("only PNG and JPEG pictures can be shown")?;
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MOST_PIXELS {
            return Err(format!("{width} × {height} is no size to show").into());
        }
        let name = format!("{:016x}-{width}x{height}.{kind}", sum(bytes));
        let to = self.0.join(&name);
        match std::fs::read(&to) {
            Ok(there) if there == bytes => return Ok(name),
            Ok(_) => return Err("another picture has its name".into()),
            Err(_) => std::fs::create_dir_all(&self.0)?,
        }
        // Whoever looks finds all of it or nothing.
        let me = (std::process::id(), std::thread::current().id());
        let part = self.0.join(format!(".{name}.{}.{:?}", me.0, me.1));
        std::fs::write(&part, bytes)?;
        std::fs::rename(&part, &to)?;
        Ok(name)
    }

    /// Keeps every picture a text names. `base` is where its paths start.
    pub fn keep_all(&self, text: &str, base: &Path) -> Result<String> {
        each(text, |target| {
            if target.contains("://") && !target.starts_with("file://")
                || target.starts_with("data:")
                || self.has(target)
            {
                return Ok(None);
            }
            let path = target.strip_prefix("file://").unwrap_or(target);
            let path = match (path.strip_prefix("~/"), std::env::home_dir()) {
                (Some(rest), Some(home)) => home.join(rest),
                _ => base.join(path),
            };
            let plain = PathBuf::from(path.to_string_lossy().replace("%20", " "));
            self.keep(if path.exists() { &path } else { &plain })
                .map(Some)
        })
    }

    /// The text with every picture's whole path, for whoever wants to open it.
    pub fn spelled(&self, text: &str) -> String {
        let path = |name: &str| Ok(self.has(name).then(|| self.path(name)));
        each(text, path).unwrap_or_else(|_| text.to_string())
    }

    /// Writes a file beside them. Whoever reads it finds all of it.
    pub fn write(&self, name: &str, text: &str) -> Result<()> {
        let to = self.0.join(name);
        std::fs::create_dir_all(to.parent().unwrap_or(&self.0))?;
        let part = to.with_extension(std::process::id().to_string());
        std::fs::write(&part, text)?;
        std::fs::rename(&part, &to)?;
        Ok(())
    }

    pub fn folder(&self) -> &Path {
        &self.0
    }

    pub fn path(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }

    fn has(&self, name: &str) -> bool {
        is_name(name) && self.0.join(name).is_file()
    }
}

/// Whether it can only be the name of a copy, and leads nowhere else.
fn is_name(name: &str) -> bool {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    (name.split_once('-')).is_some_and(|(sum, rest)| {
        sum.len() == 16
            && sum.bytes().all(|b| b.is_ascii_hexdigit())
            && (rest.split_once('.')).is_some_and(|(size, kind)| {
                matches!(kind, "png" | "jpg")
                    && size
                        .split_once('x')
                        .is_some_and(|(w, h)| number(w) && number(h))
            })
    })
}

/// FNV-1a. It only has to tell pictures apart, and to stay the same for good.
pub fn sum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |sum, b| {
        (sum ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// What kind of picture it is, its width and its height.
fn measure(bytes: &[u8]) -> Option<(&'static str, u32, u32)> {
    let long = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let short = |at: usize| Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16)? == b"IHDR" {
        return Some(("png", long(16)?, long(20)?));
    }
    if !bytes.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xff {
            return None;
        }
        match *bytes.get(at + 1)? {
            0xff => at += 1,
            0x01 | 0xd0..=0xd8 => at += 2,
            0xc4 | 0xc8 | 0xcc | 0x00..=0xbf | 0xd9..=0xfe => at += 2 + usize::from(short(at + 2)?),
            _ => return Some(("jpg", short(at + 7)?.into(), short(at + 5)?.into())),
        }
    }
}

/// Goes through the pictures of a text, `![caption](target)`, and puts what
/// `f` says in the target's place. Code stays as it is.
fn each(text: &str, mut f: impl FnMut(&str) -> Result<Option<String>>) -> Result<String> {
    let mut out = String::with_capacity(text.len());
    let mut fence: Option<&str> = None;
    for line in text.split_inclusive('\n') {
        let start = line.trim_start();
        let mark = ["```", "~~~"].into_iter().find(|m| start.starts_with(m));
        match (fence, mark) {
            (None, Some(m)) => fence = Some(m),
            (Some(open), Some(m)) if open == m => fence = None,
            (None, None) => {
                in_line(line, &mut out, &mut f)?;
                continue;
            }
            _ => {}
        }
        out += line;
    }
    Ok(out)
}

fn in_line(
    line: &str,
    out: &mut String,
    f: &mut impl FnMut(&str) -> Result<Option<String>>,
) -> Result<()> {
    let mut rest = line;
    while let Some(at) = rest.find(['`', '\\', '!']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let taken = if rest.starts_with('`') {
            let ticks = rest.len() - rest.trim_start_matches('`').len();
            let close = rest[ticks..].find(&rest[..ticks]);
            ticks + close.map_or(0, |i| i + ticks)
        } else if let Some(next) = rest.strip_prefix('\\') {
            1 + next.chars().next().map_or(0, char::len_utf8)
        } else if let Some((caption, target, all)) = picture(rest) {
            match f(target)? {
                Some(new) => out.push_str(&format!("![{caption}]({new})")),
                None => out.push_str(&rest[..all]),
            }
            rest = &rest[all..];
            continue;
        } else {
            1
        };
        out.push_str(&rest[..taken]);
        rest = &rest[taken..];
    }
    out.push_str(rest);
    Ok(())
}

/// The caption and the target of the picture `text` starts with, and how long
/// all of it is. Forgiving about spaces: screenshots have them in their names.
fn picture(text: &str) -> Option<(&str, &str, usize)> {
    let caption = text.strip_prefix("![")?;
    let caption = &caption[..caption.find("](")?];
    let start = caption.len() + 4;
    let inside = &text[start..];
    let mut depth = 0;
    let end = inside.char_indices().find_map(|(i, c)| {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(i),
            ')' => depth -= 1,
            _ => {}
        }
        None
    })?;
    let target = inside[..end].trim();
    let target = match target.find(" \"") {
        Some(i) if target.ends_with('"') => target[..i].trim_end(),
        _ => target,
    };
    let target = (target.strip_prefix('<'))
        .and_then(|t| t.strip_suffix('>'))
        .unwrap_or(target);
    (!target.is_empty()).then_some((caption, target, start + end + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        bytes.extend(width.to_be_bytes());
        bytes.extend(height.to_be_bytes());
        bytes
    }

    #[test]
    fn sizes() {
        assert_eq!(measure(&png(800, 288)), Some(("png", 800, 288)));
        let mut jpg = vec![
            0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2, 0xff, 0xff, 0xc2, 0, 11, 8,
        ];
        jpg.extend([0x01, 0x20, 0x03, 0x20]);
        assert_eq!(measure(&jpg), Some(("jpg", 800, 288)));
        for end in 0..jpg.len() {
            assert_eq!(measure(&jpg[..end]), None, "{end}");
        }
        assert_eq!(measure(b"<svg/>"), None);
        assert_eq!(measure(&png(1, 1)[..20]), None);
    }

    #[test]
    fn which_names_are_copies() {
        assert!(is_name("0123456789abcdef-800x288.png"));
        for no in [
            "../0123456789abcdef-8x8.png",
            "0123456789abcdef-8x8.svg",
            "0123456789abcdef-8x.png",
            "0123456789abcdef-8x8.png/../../x",
            "0123456789abcde-8x8.png",
            "notes.png",
        ] {
            assert!(!is_name(no), "{no}");
        }
    }

    #[test]
    fn finding_them() {
        let mut seen = Vec::new();
        let text = "A ![one](a.png) and ![two](<b c.png> \"T\")![](d (1).png), not `![x](x.png)`,\n\
                    ``![`x](x.png)`` or \\![x](x.png)!\n~~~\n![x](x.png)\n```\n~~~\n- ![é ](e.png \"x\")\n![open](f.png\n";
        let out = each(text, |t| {
            seen.push(t.to_string());
            Ok((t != "a.png").then(|| "new".into()))
        })
        .unwrap();
        assert_eq!(seen, ["a.png", "b c.png", "d (1).png", "e.png"]);
        let want = "A ![one](a.png) and ![two](new)![](new), not `![x](x.png)`,\n\
                    ``![`x](x.png)`` or \\![x](x.png)!\n~~~\n![x](x.png)\n```\n~~~\n- ![é ](new)\n![open](f.png\n";
        assert_eq!(out, want);
    }

    #[test]
    fn keeping() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Shelf::beside(&dir.path().join("memory"));
        std::fs::write(dir.path().join("a shot.png"), png(8, 4)).unwrap();
        std::fs::write(dir.path().join("notes.txt"), "no").unwrap();
        let kept = |text: &str| shelf.keep_all(text, dir.path());
        let text = kept("![It](a shot.png)\n![](a%20shot.png)").unwrap();
        let name = text.split(['(', ')']).nth(1).unwrap().to_string();
        assert!(is_name(&name) && name.ends_with("-8x4.png"), "{text}");
        assert_eq!(text, format!("![It]({name})\n![]({name})"));
        assert_eq!(kept(&text).unwrap(), text, "a copy isn't copied again");
        assert_eq!(kept(&shelf.spelled(&text)).unwrap(), text, "there and back");
        let web = "![x](https://example.com/a.png)";
        assert_eq!(kept(web).unwrap(), web);
        for (no, why) in [("![x](gone.png)", "gone.png"), ("![x](notes.txt)", "PNG")] {
            assert!(kept(no).unwrap_err().to_string().contains(why), "{no}");
        }
        std::fs::write(dir.path().join("big.png"), png(40_000, 40_000)).unwrap();
        assert!(kept("![x](big.png)").is_err());
        assert!(kept("![x](.)").is_err());
    }
}
