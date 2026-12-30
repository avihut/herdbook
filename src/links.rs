//! Previews of the links in a text: what a page says about itself for others
//! to show (https://ogp.me). They are fetched when the text is saved, by
//! whoever saves it. So reading a text never asks a site for anything, which
//! would tell it that you did.

use crate::ops::one_line;
use crate::pictures::{Shelf, sum};
use crate::store::Result;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::net::{IpAddr, ToSocketAddrs};
use std::process::{Command, Stdio};

const MOST_LINKS: usize = 20;
const PAGE: u64 = 1024 * 1024;
const PICTURE: u64 = 5 * 1024 * 1024;
const AGAIN: i64 = 24 * 60 * 60 * 1000; // ms: until a page that said nothing is asked again

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Preview {
    pub url: String,
    pub at: i64,
    pub title: Option<String>,
    pub text: Option<String>,
    /// The name of a copy, see `pictures`.
    pub picture: Option<String>,
}

fn file(url: &str) -> String {
    format!("links/{:016x}.json", sum(url.as_bytes()))
}

pub fn known(shelf: &Shelf, url: &str) -> Option<Preview> {
    let text = std::fs::read_to_string(shelf.folder().join(file(url))).ok()?;
    serde_json::from_str::<Preview>(&text)
        .ok()
        .filter(|p| p.url == url)
}

/// The links of a text that there is no preview of yet.
pub fn missing(shelf: &Shelf, text: &str, now: i64) -> Vec<String> {
    let mut all = urls(text);
    all.retain(|url| known(shelf, url).is_none_or(|p| p.title.is_none() && p.at < now - AGAIN));
    all.truncate(MOST_LINKS);
    all
}

/// Fetches what is missing in a process of its own, so saving a text takes no
/// longer.
pub fn send_for(shelf: &Shelf, text: &str) -> Result<()> {
    let off = std::env::var_os("HERDBOOK_PREVIEWS").is_some_and(|v| v == "off");
    let urls = if off {
        vec![]
    } else {
        missing(shelf, text, crate::tell::now()?)
    };
    let Some(dir) = shelf.folder().parent().filter(|_| !urls.is_empty()) else {
        return Ok(());
    };
    let mut c = Command::new(std::env::current_exe()?);
    c.arg("--dir").arg(dir).args(["fetch", "--"]).args(urls);
    crate::tell::alone(&mut c).spawn()?;
    Ok(())
}

/// All at once: one slow site doesn't hold up the others.
pub fn fetch_all(shelf: &Shelf, urls: &[String], now: i64) {
    std::thread::scope(|all| {
        for url in urls.iter().take(MOST_LINKS) {
            // One that can't be written is asked for again some other time.
            all.spawn(move || fetch(shelf, url, now).ok());
        }
    });
}

fn fetch(shelf: &Shelf, url: &str, now: i64) -> Result<()> {
    let mut found = page(url).unwrap_or_default();
    let picture = found.picture.take().and_then(|p| join(url, &p));
    let picture = picture.and_then(|p| get(&p, PICTURE)).filter(|p| p.whole);
    found.picture = picture.and_then(|p| shelf.keep_bytes(&p.bytes).ok());
    found.url = url.to_string();
    found.at = now;
    shelf.write(&file(url), &serde_json::to_string(&found)?)
}

fn page(url: &str) -> Option<Preview> {
    let page = get(url, PAGE)?;
    (page.kind.contains("html")).then(|| describe(&String::from_utf8_lossy(&page.bytes)))
}

#[derive(Debug, PartialEq)]
struct Found {
    kind: String,
    bytes: Vec<u8>,
    whole: bool,
}

/// What is at an address: its type and its first bytes. curl knows about
/// certificates and proxies. Where it may go is decided here, for each step of
/// a redirect: a text must not make this computer ask its own network.
fn get(url: &str, most: u64) -> Option<Found> {
    let mut url = url.to_string();
    for _ in 0..5 {
        let (host, port) = host(&url)?;
        let ips: Vec<_> = ((host.as_str(), port).to_socket_addrs().ok()?)
            .map(|a| a.ip())
            .filter(|ip| public(*ip))
            .map(|ip| {
                if ip.is_ipv6() {
                    format!("[{ip}]")
                } else {
                    ip.to_string()
                }
            })
            .collect();
        if ips.is_empty() {
            return None;
        }
        let mut c = Command::new("curl");
        // First, or it reads the person's own settings.
        c.args(["--disable", "--silent", "--include", "--max-time", "10"]);
        c.args([
            "--proto",
            "=http,https",
            "--noproxy",
            "*",
            "--user-agent",
            "link preview",
        ]);
        c.args([
            "--resolve",
            &format!("{host}:{port}:{}", ips.join(",")),
            "--url",
            &url,
        ]);
        c.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut curl = c.spawn().ok()?;
        let mut bytes = Vec::new();
        let read = curl.stdout.take()?.take(most).read_to_end(&mut bytes);
        read.ok()?;
        let cut = bytes.len() as u64 == most;
        if cut {
            let _ = curl.kill();
        }
        let whole = curl.wait().ok()?.success() && !cut;
        let (status, headers, body) = answer(&bytes)?;
        let header = |name: &str| {
            (headers.iter())
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.clone())
        };
        match status {
            200..=299 => {
                let kind = header("content-type").unwrap_or_default().to_lowercase();
                return Some(Found {
                    kind,
                    bytes: body.to_vec(),
                    whole,
                });
            }
            300..=399 => url = join(&url, &header("location")?)?,
            _ => return None,
        }
    }
    None
}

type Headers = Vec<(String, String)>;

/// The status, the headers and the body of what curl printed.
fn answer(mut bytes: &[u8]) -> Option<(u16, Headers, &[u8])> {
    loop {
        let end = bytes.windows(4).position(|w| w == b"\r\n\r\n")?;
        let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
        let body = &bytes[end + 4..];
        let mut lines = head.lines();
        let status = lines.next()?.split_whitespace().nth(1)?.parse().ok()?;
        // "100 Continue" comes before the answer.
        if status >= 200 {
            let header = |l: &str| l.split_once(':').map(|(n, v)| (n.into(), v.trim().into()));
            return Some((status, lines.filter_map(header).collect(), body));
        }
        bytes = body;
    }
}

/// The host and the port of a web address. None if it is no such address, or
/// has a name and password in it, which belong to somebody.
fn host(url: &str) -> Option<(String, u16)> {
    let (rest, usual) = match url.strip_prefix("https://") {
        Some(rest) => (rest, 443),
        None => (url.strip_prefix("http://")?, 80),
    };
    let place = rest.split(['/', '?', '#', '\\']).next()?;
    if place.contains(['@', '[', '%']) {
        return None;
    }
    let (host, port) = match place.split_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (place, usual),
    };
    (host.contains('.')).then(|| (host.to_lowercase(), port))
}

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_documentation()
                || ip.is_multicast()
                || a == 0
                || a >= 240
                || (a == 100 && (64..128).contains(&b))
                || (a == 198 && (18..20).contains(&b)))
        }
        // 2000::/3 is all that is given out. Parts of it lead to addresses of
        // the old kind, and could be one of the above.
        IpAddr::V6(ip) => {
            let [a, b, ..] = ip.segments();
            a & 0xe000 == 0x2000
                && a != 0x2002
                && !(a == 0x2001 && b < 0x200)
                && (a, b) != (0x2001, 0xdb8)
        }
    }
}

/// Where a link on a page leads.
fn join(base: &str, to: &str) -> Option<String> {
    let to = to.trim();
    if to.starts_with("https://") || to.starts_with("http://") {
        return Some(to.into());
    }
    let scheme = base.split_once("://")?.0;
    if let Some(rest) = to.strip_prefix("//") {
        return Some(format!("{scheme}://{rest}"));
    }
    if to.contains(':') || to.is_empty() {
        return None;
    }
    let start = scheme.len() + 3;
    let end = base[start..]
        .find(['/', '?', '#'])
        .map_or(base.len(), |i| i + start);
    let path = base[end..].split(['?', '#']).next()?;
    let folder = path.rfind('/').map_or("/", |i| &path[..=i]);
    let path = if to.starts_with('/') {
        to.into()
    } else {
        format!("{folder}{to}")
    };
    Some(format!("{}{path}", &base[..end]))
}

/// What a page says about itself.
fn describe(html: &str) -> Preview {
    let mut found = Preview::default();
    let mut plain: (Option<String>, Option<String>) = (None, None);
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        let name: String = rest
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        match name.to_ascii_lowercase().as_str() {
            "title" if plain.0.is_none() => {
                let text = rest.split_once('>').map_or("", |(_, t)| t);
                plain.0 = tidy(text.split('<').next().unwrap_or_default(), 200);
            }
            "meta" => {
                let tag = attributes(&rest[name.len()..]);
                let get = |n: &str| tag.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
                let (Some(key), Some(value)) = (get("property").or(get("name")), get("content"))
                else {
                    continue;
                };
                let key = key.to_ascii_lowercase();
                let (to, most) = match key.as_str() {
                    "og:title" | "twitter:title" => (&mut found.title, 200),
                    "og:description" | "twitter:description" => (&mut found.text, 400),
                    "og:image" | "og:image:url" | "twitter:image" => (&mut found.picture, 2000),
                    "description" => (&mut plain.1, 400),
                    _ => continue,
                };
                // What is meant for everybody wins over what is for one site.
                if to.is_none() || key.starts_with("og:") && key != "og:image:url" {
                    *to = tidy(value, most).or(to.take());
                }
            }
            _ => {}
        }
    }
    found.title = found.title.or(plain.0);
    found.text = found.text.or(plain.1);
    found
}

/// The attributes of a tag, up to its end.
pub fn attributes(tag: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = tag.trim_start();
    while !rest.is_empty() && !rest.starts_with('>') {
        let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '=' | '>'));
        let end = end.unwrap_or(rest.len());
        let name = rest[..end].to_ascii_lowercase();
        rest = rest[end..].trim_start();
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            rest = after.trim_start();
            let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
            let body = &rest[quote.map_or(0, |_| 1)..];
            let end = body.find(|c: char| match quote {
                Some(q) => c == q,
                None => c.is_whitespace() || c == '>',
            });
            value = &body[..end.unwrap_or(body.len())];
            rest = body[value.len()..]
                .strip_prefix(quote.unwrap_or('\0'))
                .unwrap_or(&body[value.len()..]);
        }
        // A "/" before the end, or something that is no attribute at all.
        if name.is_empty() {
            let next = rest
                .chars()
                .next()
                .filter(|c| *c != '>')
                .map_or(0, char::len_utf8);
            rest = &rest[next..];
        }
        out.push((name, value.to_string()));
        rest = rest.trim_start();
    }
    out
}

/// One line of plain text, or nothing.
fn tidy(text: &str, most: usize) -> Option<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out += &rest[..at];
        rest = &rest[at..];
        let end = rest
            .char_indices()
            .take(12)
            .find(|(_, c)| *c == ';')
            .map(|(i, _)| i);
        let c = end.and_then(|end| match &rest[1..end] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            "rsquo" => Some('’'),
            code => {
                let code = code.strip_prefix('#')?;
                let n = match code.strip_prefix(['x', 'X']) {
                    Some(hex) => u32::from_str_radix(hex, 16),
                    None => code.parse(),
                };
                n.ok().and_then(char::from_u32)
            }
        });
        match (c, end) {
            (Some(c), Some(end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out += rest;
    let out = one_line(&out);
    let short: String = out.chars().take(most).collect();
    let cut = short.len() < out.len();
    (!short.is_empty()).then(|| {
        if cut {
            format!("{}…", short.trim_end())
        } else {
            short
        }
    })
}

/// The web addresses in a text, each once.
pub fn urls(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("http") {
        rest = &rest[at..];
        if !rest.starts_with("http://") && !rest.starts_with("https://") {
            rest = &rest[4..];
            continue;
        }
        let mut depth = 0;
        let end = rest.find(|c: char| match c {
            '(' => {
                depth += 1;
                false
            }
            ')' => {
                depth -= 1;
                depth < 0
            }
            _ => {
                c.is_whitespace()
                    || c.is_control()
                    || matches!(c, '<' | '>' | '"' | '`' | '|' | ']' | '\\')
            }
        });
        let all = &rest[..end.unwrap_or(rest.len())];
        let url = all.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*', '_']);
        if host(url).is_some() && !out.iter().any(|u| u == url) {
            out.push(url.to_string());
        }
        rest = &rest[all.len()..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finding_links() {
        let text = "See [it](https://ogp.me), <https://a.example/x?y=1>. Or https://b.example/Foo_(bar)!\n\
                    `http://localhost:3000` https://me:pw@c.example httpd https://ogp.me";
        let want = [
            "https://ogp.me",
            "https://a.example/x?y=1",
            "https://b.example/Foo_(bar)",
        ];
        assert_eq!(urls(text), want);
    }

    #[test]
    fn only_the_web_is_asked() {
        for no in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "172.16.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "255.255.255.255",
            "::1",
            "::ffff:127.0.0.1",
            "fe80::1",
            "fd00::1",
            "2002:7f00:1::",
            "2001:db8::1",
        ] {
            assert!(!public(no.parse().unwrap()), "{no}");
        }
        for yes in ["93.184.216.34", "2606:4700::6810:84e5", "2a00:1450:4001::1"] {
            assert!(public(yes.parse().unwrap()), "{yes}");
        }
        assert_eq!(
            host("https://A.example:8443/x"),
            Some(("a.example".into(), 8443))
        );
        for no in [
            "ftp://a.example",
            "https://localhost/",
            "https://a@b.example",
            "https://[::1]/",
            "file:///etc",
        ] {
            assert_eq!(host(no), None, "{no}");
        }
        assert_eq!(get("http://127.0.0.1.:1/", 10), None);
    }

    #[test]
    fn where_links_lead() {
        let base = "https://a.example/one/two?x#y";
        for (to, want) in [
            ("https://b.example/", Some("https://b.example/")),
            ("//b.example/z", Some("https://b.example/z")),
            ("/z.png", Some("https://a.example/z.png")),
            ("z.png", Some("https://a.example/one/z.png")),
            ("javascript:x", None),
        ] {
            assert_eq!(join(base, to).as_deref(), want, "{to}");
        }
        assert_eq!(
            join("https://a.example", "z").as_deref(),
            Some("https://a.example/z")
        );
    }

    #[test]
    fn what_a_page_says() {
        let page = describe(
            "<html><head><title>Plain &amp; simple</title><meta name=description content='For &quot;all&quot;'>\
             <META content=\"The title > all\" property=\"og:title\" /><meta name=\"twitter:title\" content=\"T\">\
             <meta property=og:image content=/a.png><meta charset=utf-8><meta property='og:description' content='  '>",
        );
        assert_eq!(page.title.as_deref(), Some("The title > all"));
        assert_eq!(page.text.as_deref(), Some("For \"all\""));
        assert_eq!(page.picture.as_deref(), Some("/a.png"));
        let page = describe("<title>\n Plain &#38; &#x2014; &bogus; &\n</title><meta");
        assert_eq!(page.title.as_deref(), Some("Plain & — &bogus; &"));
        assert_eq!(tidy(&"é".repeat(300), 200).unwrap().chars().count(), 201);
        for odd in [
            "<meta content=\"x",
            "<meta =>",
            "<meta a=b/>",
            "<",
            "<meta '\">",
            "<title",
            "<meta é=ü ö",
        ] {
            describe(odd);
        }
    }

    #[test]
    fn what_curl_prints() {
        let text =
            b"HTTP/1.1 100 Continue\r\n\r\nHTTP/2 301 \r\nLocation: /x\r\nA: b:c\r\n\r\nbody";
        let (status, headers, body) = answer(text).unwrap();
        assert_eq!((status, body), (301, &b"body"[..]));
        assert_eq!(headers[0], ("Location".into(), "/x".into()));
        assert_eq!(headers[1].1, "b:c");
        assert!(answer(b"HTTP/2 200\r\n").is_none());
    }
}
