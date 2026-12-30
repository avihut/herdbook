//! Movies in a text and on options. The app's panels can't play any, so a task
//! shows a picture of each, and `herdbook play` opens a page with it in the
//! browser. That page is a file beside the list and asks no site for anything.

use crate::pictures::{Shelf, sum};
use crate::store::Result;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// MP4, the one kind that every browser plays. Photos of a phone and sound come
/// in the same wrapping.
pub fn is_movie(bytes: &[u8]) -> bool {
    let others: [&[u8]; 8] = [
        b"heic", b"heix", b"mif1", b"msf1", b"avif", b"avis", b"crx ", b"M4A ",
    ];
    bytes.get(4..8) == Some(b"ftyp") && bytes.get(8..12).is_some_and(|kind| !others.contains(&kind))
}

/// Its last picture, as a JPEG.
pub fn last_picture(movie: &Path) -> Result<Vec<u8>> {
    let to = std::env::temp_dir().join(format!(
        "herdbook-{}-{:?}.jpg",
        std::process::id(),
        std::thread::current().id()
    ));
    // The panel saves texts too, and an app may not know where Homebrew is.
    let places = [
        "ffmpeg",
        "/opt/homebrew/bin/ffmpeg",
        "/usr/local/bin/ffmpeg",
    ];
    let run = places.into_iter().find_map(|ffmpeg| {
        let mut c = Command::new(ffmpeg);
        // It goes through the last second and keeps the last picture of it.
        c.args(["-nostdin", "-v", "error", "-y", "-sseof", "-1", "-i"])
            .arg(movie)
            .args(["-update", "1", "-q:v", "2"])
            .arg(&to);
        c.stdin(Stdio::null()).output().ok()
    });
    let picture = std::fs::read(&to);
    let _ = std::fs::remove_file(&to);
    match (run, picture) {
        (None, _) => Err(
            "a movie is shown by a picture, and without ffmpeg none can be taken. \
                          Give it one: {still=last.png}, or --still for an option"
                .into(),
        ),
        (Some(run), Ok(picture)) if run.status.success() => Ok(picture),
        _ => Err("no picture can be taken from this movie".into()),
    }
}

/// One movie on a page, or a page in a box: see `pages`.
pub struct Movie {
    pub title: String,
    /// "Recommended", or nothing.
    pub note: &'static str,
    pub file: String,
    pub still: Option<String>,
}

/// Writes the page, and says where it is.
pub fn page(shelf: &Shelf, id: &str, title: &str, movies: &[Movie]) -> Result<PathBuf> {
    // Agents wrote the titles. They can't end up as code, and if they did, it
    // wouldn't run: only what has this number does.
    let once = format!(
        "{:016x}",
        sum(format!("{:?}", std::time::SystemTime::now()).as_bytes())
    );
    let mut figures = String::new();
    for m in movies {
        let still = (m.still.iter()).map(|s| format!(" poster=\"../{}\"", escaped(s)));
        figures += &format!(
            "<figure><figcaption><b>{}</b> <span>{}</span></figcaption>\
             <video src=\"../{}\"{} muted playsinline preload=\"auto\"></video></figure>\n",
            escaped(&m.title),
            m.note,
            escaped(&m.file),
            still.collect::<String>(),
        );
    }
    let page = include_str!("movies.html")
        .replace("{once}", &once)
        .replace("{figures}", &figures)
        .replace("{title}", &escaped(title));
    let name = format!("play/{id}.html");
    shelf.write(&name, &page)?;
    Ok(shelf.folder().join(name))
}

/// Opens a page in the browser.
pub fn open(page: &Path) -> Result<()> {
    let with = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let run = Command::new(with).arg(page).stdin(Stdio::null()).output();
    match run {
        Ok(out) if out.status.success() => Ok(()),
        _ => Err(format!("no browser opened. The page is {}", page.display()).into()),
    }
}

pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out += "&amp;",
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '"' => out += "&quot;",
            '\'' => out += "&#39;",
            // Else a title could put more of the page in its place.
            '{' => out += "&#123;",
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_says_what_it_shows_and_runs_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Shelf::beside(dir.path());
        let title = "<script>alert(1)</script> \"{figures}\" & 'more'";
        let movie = |title: &str, note| Movie {
            title: title.into(),
            note,
            file: "0123456789abcdef.mp4".into(),
            still: Some("0123456789abcdef-8x4.png".into()),
        };
        let movies = [movie(title, "Recommended"), movie("B", "")];
        let at = page(&shelf, "k3f", title, &movies).unwrap();
        assert!(at.ends_with("herdbook/play/k3f.html"));
        let text = std::fs::read_to_string(at).unwrap();
        assert_eq!(text.matches("<script").count(), 1, "{text}");
        assert_eq!(text.matches("<video").count(), 2);
        assert!(!text.contains("{once}") && !text.contains("{title}"));
        assert!(text.contains("&lt;script&gt;alert(1)&lt;/script&gt; &quot;&#123;figures}"));
        assert!(text.contains("src=\"../0123456789abcdef.mp4\""));
    }
}
