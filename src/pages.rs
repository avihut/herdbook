//! HTML pages that agents made, to show how something behaves. An agent may have
//! read something it shouldn't trust, so such a page is never opened by itself:
//! `herdbook play` puts it in a box on a page of ours. It runs its scripts there,
//! has no address and no storage, and can load nothing.

use crate::links::attributes;
use crate::movies::{Movie, escaped};
use crate::pictures::Shelf;
use crate::store::Result;
use std::path::{Path, PathBuf};

/// Chrome doesn't keep a box from making calls yet, whatever the rules in
/// `pages.html` say, so this takes them away. A page that is made to get around
/// it still can: see docs/design.md.
const NO_CALLS: &str = "<script>for (const k of ['RTCPeerConnection', 'webkitRTCPeerConnection']) \
     Object.defineProperty(window, k, { value: undefined }); document.currentScript.remove()</script>";

/// How the name of a copy ends. Its path is shown to agents and in terminals, and
/// nothing opens a file of this kind outside the box.
pub const KEPT: &str = ".page";

pub fn is_page(file: &Path) -> bool {
    let kinds = ["html", "htm", &KEPT[1..]];
    (file.extension()).is_some_and(|e| kinds.iter().any(|kind| e.eq_ignore_ascii_case(kind)))
}

/// Something a page would load from elsewhere. It wouldn't get it, and look
/// broken. That helps whoever made it. What keeps it in is the box.
pub fn outside(page: &str) -> Option<String> {
    let mut rest = page;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        if let Some(comment) = rest.strip_prefix("!--") {
            rest = comment.split_once("-->").map_or("", |(_, after)| after);
            continue;
        }
        let end = rest.find(|c: char| !c.is_ascii_alphanumeric());
        let name = rest[..end.unwrap_or(rest.len())].to_ascii_lowercase();
        let loads: &[&str] = match name.as_str() {
            "script" | "iframe" | "audio" | "track" | "embed" => &["src"],
            "img" | "source" => &["src", "srcset"],
            "video" => &["src", "poster"],
            "link" | "image" | "use" => &["href", "xlink:href"],
            "object" => &["data"],
            _ => &[],
        };
        let tag = &rest[name.len()..];
        let found = (attributes(tag).into_iter()).find_map(|(key, value)| match key.as_str() {
            "style" => in_styles(&value),
            key => (loads.contains(&key) && !own(&value)).then_some(value),
        });
        if !name.is_empty() && found.is_some() {
            return found;
        }
        // What is in these isn't made of tags.
        if name == "script" || name == "style" {
            let close = format!("</{name}");
            let end = tag.to_ascii_lowercase().find(&close).unwrap_or(tag.len());
            if let Some(url) = in_styles(&tag[..end]).filter(|_| name == "style") {
                return Some(url);
            }
            rest = &tag[end..];
        }
    }
    None
}

fn own(url: &str) -> bool {
    let start = url.get(..5).unwrap_or(url).to_ascii_lowercase();
    url.is_empty() || url.starts_with('#') || start == "data:" || start == "blob:"
}

fn in_styles(css: &str) -> Option<String> {
    let quotes = [' ', '"', '\''];
    let urls = css.split("url(").skip(1);
    let imports = css.split("@import").skip(1);
    let imports = imports.filter(|to| !to.trim_start().starts_with("url("));
    urls.chain(imports)
        .map(|to| to.trim_start_matches(quotes))
        .map(|to| &to[..to.find([')', ';', '"', '\'']).unwrap_or(to.len())])
        .find(|url| !own(url))
        .map(Into::into)
}

/// Writes the page with the boxes, and says where it is.
pub fn page(shelf: &Shelf, id: &str, title: &str, pages: &[Movie]) -> Result<PathBuf> {
    let mut boxes = String::new();
    for m in pages {
        let page = std::fs::read(shelf.path(&m.file))?;
        // Every way out of the attribute is escaped, or its scripts would run
        // outside the box.
        boxes += &format!(
            "<figure><figcaption><b>{title}</b> <span>{}</span></figcaption>\
             <iframe sandbox=\"allow-scripts\" referrerpolicy=\"no-referrer\" title=\"{title}\" \
             srcdoc=\"{}\"></iframe></figure>\n",
            m.note,
            escaped(&format!("{NO_CALLS}{}", String::from_utf8_lossy(&page))),
            title = escaped(&m.title),
        );
    }
    let page = include_str!("pages.html")
        .replace("{boxes}", &boxes)
        .replace("{title}", &escaped(title));
    let name = format!("play/{id}-page.html");
    shelf.write(&name, &page)?;
    Ok(shelf.folder().join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_agent_wrote_stays_in_its_box() {
        let dir = tempfile::tempdir().unwrap();
        let shelf = Shelf::beside(dir.path());
        let hostile = "\"></iframe><script>alert(1)</script>{title}{boxes}&quot;' <!-- & -->";
        shelf.write("0123456789abcdef.page", hostile).unwrap();
        let one = |title: &str| Movie {
            title: title.into(),
            note: "",
            file: "0123456789abcdef.page".into(),
            still: None,
        };
        let at = page(&shelf, "k3f", hostile, &[one(hostile), one("B")]).unwrap();
        assert!(at.ends_with("herdbook/play/k3f-page.html"));
        let text = std::fs::read_to_string(at).unwrap();
        // Ours has no script at all, so there is nothing to tell them apart by.
        assert!(!text.contains("<script"), "{text}");
        assert_eq!(text.matches("<iframe").count(), 2);
        assert_eq!(text.matches("</iframe").count(), 2);
        assert_eq!(text.matches("sandbox=\"allow-scripts\"").count(), 2);
        assert!(!text.contains("allow-same-origin") && !text.contains("file:"));
        assert!(text.find("Content-Security-Policy") < text.find("<iframe"));
        assert_eq!(text.matches("http-equiv").count(), 1);
        for part in text.split("srcdoc=\"").skip(1) {
            let inside = part.split('"').next().unwrap();
            // What a browser makes of it.
            let mut read = inside.to_string();
            for (c, to) in [
                ("&lt;", "<"),
                ("&gt;", ">"),
                ("&quot;", "\""),
                ("&#39;", "'"),
            ] {
                read = read.replace(c, to);
            }
            read = read.replace("&#123;", "{").replace("&amp;", "&");
            assert_eq!(
                read,
                format!("{NO_CALLS}{hostile}"),
                "all of it, and as it is"
            );
        }
    }

    #[test]
    fn what_a_page_would_load() {
        for (page, url) in [
            ("<script src=https://a.b/x.js></script>", "https://a.b/x.js"),
            ("<LINK rel=stylesheet HREF='style.css'>", "style.css"),
            ("<img alt='>' src=\"//a.b/c.png\">", "//a.b/c.png"),
            ("<video poster=shot.png></video>", "shot.png"),
            ("<style>p { background: url( 'a.png' ) }</style>", "a.png"),
            ("<style>@import \"a.css\";</style>", "a.css"),
            ("<style></style><img src=a.png>", "a.png"),
            ("<p style=\"background: url('a.png')\">", "a.png"),
            ("<img srcset=\"b.png 2x\">", "b.png 2x"),
        ] {
            assert_eq!(outside(page).as_deref(), Some(url), "{page}");
        }
        for page in [
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><use href=\"#a\"/></svg>",
            "<a href=\"https://a.b\">more</a>",
            "<!-- <img src=a.png> -->",
            "<script>const a = '<img src=a.png>';</script>",
            "<img src=\"data:image/png;base64,AAAA\"><video src=blob:x></video>",
            "<style>p { background: url(\"data:image/png,x\"); mask: url(#a), url() }</style>",
            "a < b",
            "<script>not closed",
        ] {
            assert_eq!(outside(page), None, "{page}");
        }
    }
}
