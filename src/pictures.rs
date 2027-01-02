//! Pictures in a text. The app draws only files from its own folder, and an
//! agent's screenshot is often gone by the time somebody looks. So each picture
//! that a text names is copied to a folder beside the list, and the text then
//! names the copy. Nothing else is ever drawn.
//!
//! A movie is copied too, see `movies`. The app can't play one, so it comes with
//! a picture of it: `![caption](steps.mp4){still=last.png}`. So does an HTML page,
//! see `pages`. And a link can lead to the copy of any other file, see `files`.

use crate::store::Result;
use crate::{files, movies, pages};
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

const LARGEST: u64 = 10 * 1024 * 1024;
/// Of a movie, or a file that is only linked to.
pub const LARGEST_FILE: u64 = 100 * 1024 * 1024;
/// Drawn, every pixel takes four bytes of the app's memory.
const MOST_PIXELS: u64 = 40_000_000;

const TOO_LARGE: &str = "it can have 10 MB at most";
pub const TOO_LARGE_FILE: &str = "it can have 100 MB at most";

/// The names of copies.
pub struct Kept {
    /// The picture, or what a movie or a page is shown by.
    pub picture: String,
    /// What plays: the movie or the page.
    pub movie: Option<String>,
}

pub struct Shelf(PathBuf);

impl Shelf {
    pub fn beside(list: &Path) -> Self {
        Self(list.join("herdbook"))
    }

    /// Copies one picture, and says what the copy is called. The name is made
    /// from what is in it, so the same picture is there only once, and from its
    /// size, so the place for it is known before it is read.
    pub fn keep(&self, from: &Path) -> Result<String> {
        self.keep_bytes(&read(from)?)
            .map_err(|e| format!("{}: {e}", from.display()).into())
    }

    /// Copies what an option shows or a text names. A movie needs a picture to
    /// be shown by. Without one it is its last, which is how a movie leaves off.
    /// A page needs one too, and only who made it can take that.
    pub fn keep_either(&self, from: &Path, still: Option<&Path>) -> Result<Kept> {
        let no = |why: &str| format!("{}: {why}", from.display());
        let head = start(from).map_err(|e| no(&e.to_string()))?;
        if pages::is_page(from) {
            let bytes = read(from)?;
            let text = std::str::from_utf8(&bytes).map_err(|_| no("a page has to be UTF-8"))?;
            if let Some(url) = pages::outside(text) {
                let why = format!("it can load nothing, so “{url}” has to be in it");
                return Err(no(&why).into());
            }
            let still = still.ok_or_else(|| {
                no("a page is shown by a picture. Give it one: {still=shot.png}, or --still for an option")
            })?;
            let picture = self.keep(still)?;
            let page = format!("{:016x}{}", sum(&bytes), pages::KEPT);
            self.put(&page, &bytes)?;
            return Ok(Kept {
                picture,
                movie: Some(page),
            });
        }
        if !movies::is_movie(&head) {
            let bytes = read(from)?;
            if still.is_some() {
                return Err(no("only a movie or a page needs a still").into());
            }
            let picture = self.keep_bytes(&bytes).map_err(|e| no(&e.to_string()))?;
            return Ok(Kept {
                picture,
                movie: None,
            });
        }
        let picture = match still {
            Some(still) => self.keep(still)?,
            None => {
                let last = movies::last_picture(from).map_err(|e| no(&e.to_string()))?;
                self.keep_bytes(&last).map_err(|e| no(&e.to_string()))?
            }
        };
        let movie =
            (self.copy(from, |sum| format!("{sum:016x}.mp4"))).map_err(|e| no(&e.to_string()))?;
        Ok(Kept {
            picture,
            movie: Some(movie),
        })
    }

    pub fn keep_bytes(&self, bytes: &[u8]) -> Result<String> {
        if bytes.len() as u64 > LARGEST {
            return Err(TOO_LARGE.into());
        }
        let (kind, width, height) = measure(bytes).ok_or(
            "only PNG and JPEG pictures can be shown, and MP4 movies and HTML pages be played",
        )?;
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MOST_PIXELS {
            return Err(format!("{width} × {height} is no size to show").into());
        }
        let name = format!("{:016x}-{width}x{height}.{kind}", sum(bytes));
        self.put(&name, bytes)?;
        Ok(name)
    }

    /// Copies any other file. `called` is what its name ends with.
    pub fn keep_file(&self, from: &Path, called: &str) -> Result<String> {
        self.copy(from, |sum| format!("{sum:016x}_{called}"))
    }

    /// Copies a file that may be too large to be read at once.
    fn copy(&self, from: &Path, name: impl Fn(u64) -> String) -> Result<String> {
        if std::fs::metadata(from)?.len() > LARGEST_FILE {
            return Err(TOO_LARGE_FILE.into());
        }
        std::fs::create_dir_all(&self.0)?;
        let part = self.part("copy");
        let copy = || {
            // On a Mac this takes no room, and keeps the note that a file came
            // from the web.
            std::fs::copy(from, &part)?;
            let mut all = SEED;
            let mut bytes = BufReader::with_capacity(1 << 16, File::open(&part)?);
            while let read @ 1.. = bytes.fill_buf()?.len() {
                all = more(all, bytes.buffer());
                bytes.consume(read);
            }
            let name = name(all);
            let to = self.0.join(&name);
            if !to.exists() {
                std::fs::rename(&part, &to)?;
            } else if same(&part, &to)? {
                touch(&to);
            } else {
                return Err("another file has its name".into());
            }
            Ok(name)
        };
        let done = copy();
        let _ = std::fs::remove_file(&part);
        done
    }

    /// Where a file is until all of it is there.
    fn part(&self, name: &str) -> PathBuf {
        let me = (std::process::id(), std::thread::current().id());
        self.0.join(format!(".{name}.{}.{:?}", me.0, me.1))
    }

    fn put(&self, name: &str, bytes: &[u8]) -> Result<()> {
        let to = self.0.join(name);
        match std::fs::read(&to) {
            Ok(there) if there == bytes => {
                touch(&to);
                return Ok(());
            }
            Ok(_) => return Err("another file has its name".into()),
            Err(_) => std::fs::create_dir_all(&self.0)?,
        }
        // Whoever looks finds all of it or nothing.
        let part = self.part(name);
        std::fs::write(&part, bytes)?;
        std::fs::rename(&part, &to)?;
        Ok(())
    }

    /// Keeps every picture and movie a text names. `base` is where its paths
    /// start.
    pub fn keep_all(&self, text: &str, base: &Path) -> Result<String> {
        let find = |target: &str| {
            let path = target.strip_prefix("file://").unwrap_or(target);
            let path = match (path.strip_prefix("~/"), std::env::home_dir()) {
                (Some(rest), Some(home)) => home.join(rest),
                _ => base.join(path),
            };
            let plain = PathBuf::from(path.to_string_lossy().replace("%20", " "));
            if path.exists() { path } else { plain }
        };
        each(text, |named| {
            let Named { target, still, .. } = *named;
            if named.link {
                let own = self.own(target).filter(|own| *own != target);
                return Ok(own.map(|own| (own.into(), None)));
            }
            if target.contains("://") && !target.starts_with("file://")
                || target.starts_with("data:")
            {
                return Ok(None);
            }
            if let Some(own) = self.own(target) {
                let shown = still.map(|s| self.own(s));
                let done = match shown {
                    None if !plays(own) => Some(None),
                    Some(Some(still)) => Some(Some(still.to_string())),
                    _ => None,
                };
                if let Some(still) = done {
                    return Ok(Some((own.into(), still)));
                }
            }
            let path = |name: &str| (self.own(name)).map_or_else(|| find(name), |n| self.0.join(n));
            let kept = self.keep_either(&path(target), still.map(path).as_deref())?;
            Ok(Some(match kept.movie {
                Some(movie) => (movie, Some(kept.picture)),
                None => (kept.picture, None),
            }))
        })
    }

    /// The text with the whole path of every copy, for whoever wants to open it.
    pub fn spelled(&self, text: &str) -> String {
        let path = |name: &str| self.has(name).then(|| self.path(name));
        each(text, |named| {
            Ok(path(named.target).map(|p| (p, named.still.map(|s| path(s).unwrap_or(s.into())))))
        })
        .unwrap_or_else(|_| text.to_string())
    }

    /// The name of a copy, given that or its whole path.
    fn own<'a>(&self, target: &'a str) -> Option<&'a str> {
        let path = Path::new(target.strip_prefix("file://").unwrap_or(target));
        let name = path.strip_prefix(&self.0).unwrap_or(path).to_str()?;
        self.has(name).then_some(name)
    }

    /// The movies a text names, as they are kept: caption, name and still.
    pub fn movies(&self, text: &str) -> Vec<(String, String, Option<String>)> {
        let mut out = Vec::new();
        let _ = each(text, |named| {
            if plays(named.target) && self.has(named.target) {
                let still = named.still.filter(|s| self.has(s));
                out.push((
                    named.caption.trim().into(),
                    named.target.into(),
                    still.map(Into::into),
                ));
            }
            Ok(None)
        });
        out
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

    pub fn has(&self, name: &str) -> bool {
        (is_name(name) || plays(name) || files::is_file(name)) && self.0.join(name).is_file()
    }
}

/// A copy that is kept once more counts as new again, or it could be taken for
/// one that nothing has used in a long time: see `unused`.
fn touch(copy: &Path) {
    // Its owner may, though the file may be read only.
    let _ = File::open(copy).and_then(|f| f.set_modified(std::time::SystemTime::now()));
}

/// The first bytes, which tell what kind of file it is.
pub fn start(from: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(from)?.take(16).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn same(a: &Path, b: &Path) -> Result<bool> {
    let mut a = BufReader::with_capacity(1 << 16, File::open(a)?);
    let mut b = BufReader::with_capacity(1 << 16, File::open(b)?);
    loop {
        let (x, y) = (a.fill_buf()?, b.fill_buf()?);
        let both = x.len().min(y.len());
        if both == 0 || x[..both] != y[..both] {
            return Ok(x.len() == y.len() && both == 0);
        }
        a.consume(both);
        b.consume(both);
    }
}

pub fn read(from: &Path) -> Result<Vec<u8>> {
    let no = |why: &str| format!("{}: {why}", from.display());
    let file = File::open(from).map_err(|e| no(&e.to_string()))?;
    if !file.metadata()?.is_file() {
        return Err(no("not a file").into());
    }
    let mut bytes = Vec::new();
    file.take(LARGEST + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LARGEST {
        return Err(no(TOO_LARGE).into());
    }
    Ok(bytes)
}

/// The same for a movie or a page.
pub fn plays(name: &str) -> bool {
    (name.strip_suffix(".mp4").or(name.strip_suffix(pages::KEPT)))
        .is_some_and(|sum| sum.len() == 16 && sum.bytes().all(|b| b.is_ascii_hexdigit()))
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
    more(SEED, bytes)
}

const SEED: u64 = 0xcbf2_9ce4_8422_2325;

/// Goes on with it.
fn more(sum: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(sum, |sum, b| {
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

/// One picture or movie in a text: `![caption](target)`, and after a movie
/// perhaps `{still=picture}`. Or a link to the copy of another file.
struct Named<'a> {
    link: bool,
    caption: &'a str,
    target: &'a str,
    still: Option<&'a str>,
}

/// What comes in the place of the target and of the still.
type Instead = Option<(String, Option<String>)>;

/// Goes through the pictures and movies of a text and the links to copies, and puts
/// what `f` says in the place of their files. Code stays as it is.
fn each(text: &str, mut f: impl FnMut(&Named) -> Result<Instead>) -> Result<String> {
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
    f: &mut impl FnMut(&Named) -> Result<Instead>,
) -> Result<()> {
    let mut rest = line;
    while let Some(at) = rest.find(['`', '\\', '!', '[']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let taken = if rest.starts_with('`') {
            let ticks = rest.len() - rest.trim_start_matches('`').len();
            let close = rest[ticks..].find(&rest[..ticks]);
            ticks + close.map_or(0, |i| i + ticks)
        } else if let Some(next) = rest.strip_prefix('\\') {
            1 + next.chars().next().map_or(0, char::len_utf8)
        } else if let Some((named, all)) = picture(rest).or_else(|| link(rest)) {
            match f(&named)? {
                Some((new, still)) => {
                    let mark = if named.link { "" } else { "!" };
                    out.push_str(&format!("{mark}[{}]({new})", named.caption));
                    out.push_str(&still.map_or(String::new(), |s| format!("{{still={s}}}")));
                }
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

/// The link to a copy that `text` starts with. Any other is left alone.
fn link(text: &str) -> Option<(Named<'_>, usize)> {
    let (caption, rest) = text.strip_prefix('[')?.split_once("](")?;
    let target = &rest[..rest.find(')')?];
    let name = target.rsplit('/').next()?;
    let named = Named {
        link: true,
        caption,
        target,
        still: None,
    };
    let all = caption.len() + target.len() + "[]()".len();
    (files::is_file(name) && !caption.contains(['[', ']'])).then_some((named, all))
}

/// The picture `text` starts with, and how long all of it is. Forgiving about
/// spaces: screenshots have them in their names.
fn picture(text: &str) -> Option<(Named<'_>, usize)> {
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
    let end = start + end + 1;
    let still = (text[end..].strip_prefix("{still="))
        .and_then(|rest| Some(&rest[..rest.find('}')?]))
        .filter(|still| !still.trim().is_empty());
    let all = end + still.map_or(0, |s| "{still=}".len() + s.len());
    let still = still.map(str::trim);
    let named = Named {
        link: false,
        caption,
        target,
        still,
    };
    (!target.is_empty()).then_some((named, all))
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
            seen.push(t.target.to_string());
            Ok((t.target != "a.png").then(|| ("new".into(), None)))
        })
        .unwrap();
        assert_eq!(seen, ["a.png", "b c.png", "d (1).png", "e.png"]);
        let want = "A ![one](a.png) and ![two](new)![](new), not `![x](x.png)`,\n\
                    ``![`x](x.png)`` or \\![x](x.png)!\n~~~\n![x](x.png)\n```\n~~~\n- ![é ](new)\n![open](f.png\n";
        assert_eq!(out, want);
    }

    #[test]
    fn stills() {
        let mut seen = Vec::new();
        let text = "![a](a.mp4){still=b c.png} ![b](b.mp4){height=7} ![c](c.mp4){still=} ![d](d.mp4){still=x";
        let out = each(text, |t| {
            seen.push(t.still.map(str::to_string));
            Ok(Some(("m".into(), t.still.map(|_| "s".into()))))
        });
        assert_eq!(seen, [Some("b c.png".into()), None, None, None]);
        assert_eq!(
            out.unwrap(),
            "![a](m){still=s} ![b](m){height=7} ![c](m){still=} ![d](m){still=x"
        );
    }

    #[test]
    fn keeping_a_movie() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Shelf::beside(&dir.path().join("memory"));
        let file = |name: &str, bytes: &[u8]| std::fs::write(dir.path().join(name), bytes).unwrap();
        file("last.png", &png(8, 4));
        file("steps.mp4", b"\0\0\0\x18ftypisom and the rest");
        let kept = |text: &str| shelf.keep_all(text, dir.path());
        let text = kept("![Steps](steps.mp4){still=last.png}").unwrap();
        let [(caption, movie, Some(still))] = &shelf.movies(&text)[..] else {
            panic!("{text}");
        };
        assert_eq!(caption, "Steps");
        assert!(plays(movie) && still.ends_with("-8x4.png"), "{text}");
        assert_eq!(text, format!("![Steps]({movie}){{still={still}}}"));
        assert_eq!(kept(&text).unwrap(), text, "a copy isn't copied again");
        assert_eq!(kept(&shelf.spelled(&text)).unwrap(), text, "there and back");
        file("other.png", &png(6, 6));
        let other = kept(&format!("![Steps]({movie}){{still=other.png}}")).unwrap();
        assert!(
            other.contains(movie.as_str()) && other.contains("-6x6.png"),
            "{other}"
        );
        file("photo.mp4", b"\0\0\0\x18ftypheic and the rest");
        for (no, why) in [
            ("![x](last.png){still=other.png}", "only a movie or a page"),
            ("![x](photo.mp4)", "only PNG and JPEG"),
            // Its copy alone can't be shown, so a still is needed again. These
            // few bytes have none to take.
            (&format!("![x]({movie})"), "picture"),
            ("![x](steps.mp4){still=gone.png}", "gone.png"),
            ("![x](steps.mp4){still=steps.mp4}", "PNG"),
        ] {
            assert!(kept(no).unwrap_err().to_string().contains(why), "{no}");
        }
        // Large ones are fine, up to a point.
        let long = |len: u64| {
            file("large.mp4", b"\0\0\0\x18ftypisom");
            let movie = File::options()
                .write(true)
                .open(dir.path().join("large.mp4"));
            movie.unwrap().set_len(len).unwrap();
            kept("![x](large.mp4){still=last.png}")
        };
        let text = long(LARGEST + 1).unwrap();
        assert_eq!(kept(&shelf.spelled(&text)).unwrap(), text, "there and back");
        let err = long(LARGEST_FILE + 1).unwrap_err();
        assert!(err.to_string().contains("100 MB"), "{err}");
    }

    #[test]
    fn links_to_copies() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Shelf::beside(&dir.path().join("memory"));
        let from = dir.path().join("a.mp4");
        std::fs::write(&from, "not a movie").unwrap();
        let name = shelf.keep_file(&from, "a.mp4").unwrap();
        assert_eq!(shelf.keep_file(&from, "a.mp4").unwrap(), name, "only once");
        assert!(!plays(&name) && !is_name(&name), "{name}");
        let text = format!("See [a.mp4]({name}), not `[a.mp4]({name})` or [b]({name}x) [c]");
        let kept = |text: &str| shelf.keep_all(text, dir.path()).unwrap();
        assert_eq!(kept(&text), text);
        let long = shelf.spelled(&text);
        assert_eq!(long.matches(&*shelf.path(&name)).count(), 1, "{long}");
        assert_eq!(kept(&long), text, "there and back");
        assert!(shelf.movies(&text).is_empty());
        // A text by itself makes no copies of what it links to.
        for other in ["[a](a.mp4)", "[a](/etc/hosts)", "[x](https://example.com)"] {
            assert_eq!(kept(other), other);
        }
        // There is one, and nothing half done.
        let files = std::fs::read_dir(shelf.folder()).unwrap().count();
        assert_eq!(files, 1);
        std::fs::write(shelf.folder().join(&name), "something else").unwrap();
        assert!(shelf.keep_file(&from, "a.mp4").is_err());
        assert_eq!(std::fs::read_dir(shelf.folder()).unwrap().count(), 1);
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
