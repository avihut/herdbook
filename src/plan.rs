//! A project's plan: a Markdown checklist that lives in git and is changed
//! there. It is only ever read here, as it is on the project's main branch.

use crate::store::Result;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const FILE: &str = "docs/plan.md";

/// The longest title taken from a sentence, and where one without an end is cut.
const SENTENCE: usize = 110;
const CUT: usize = 96;

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Row {
    /// Names the row in links: its ID, or else made from its title.
    pub key: String,
    /// What the plan itself calls it, such as S1.3.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub title: String,
    /// The first line of its text.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub gist: String,
    pub done: bool,
    /// The rows it waits for, by key.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// All it says beyond its title. Only printed when asked for: a plan can
    /// be megabytes long.
    #[serde(skip)]
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kids: Vec<Row>,
}

/// A heading with the rows right under it.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Group {
    pub key: String,
    pub title: String,
    /// The headings it is under, without the title of the whole file.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub above: Vec<String>,
    #[serde(skip)]
    pub text: String,
    pub rows: Vec<Row>,
}

// ---- finding it

pub struct Source {
    /// Git's id for this very text: the same id means nothing has changed.
    pub id: String,
    pub branch: String,
    repo: PathBuf,
}

impl Source {
    /// The plan of the first of these folders whose repository has one.
    pub fn find(folders: &[PathBuf]) -> Option<Self> {
        folders.iter().find_map(|folder| Self::of(folder))
    }

    fn of(repo: &Path) -> Option<Self> {
        let head = git(repo, &["symbolic-ref", "-q", "refs/remotes/origin/HEAD"]);
        let main = (head.as_deref())
            .and_then(|head| head.trim().strip_prefix("refs/remotes/origin/"))
            .map(str::to_string);
        let names = match main {
            Some(main) => vec![main],
            None => {
                let mut names = vec!["main".into(), "master".into()];
                // Nothing when a commit is checked out and not a branch.
                let head = git(repo, &["symbolic-ref", "-q", "--short", "HEAD"]);
                names.extend(head.map(|head| head.trim().to_string()));
                names
            }
        };
        names.into_iter().find_map(|branch| {
            let here = format!("refs/heads/{branch}");
            let there = format!("refs/remotes/origin/{branch}");
            let blob = |at: &str| {
                let id = git(
                    repo,
                    &["rev-parse", "-q", "--verify", &format!("{at}:{FILE}")],
                )?;
                Some(id.trim().to_string())
            };
            let behind = || git(repo, &["merge-base", "--is-ancestor", &here, &there]).is_some();
            let id = match (blob(&here), blob(&there)) {
                // Fetched, but not pulled yet: the newer one counts.
                (Some(a), Some(b)) if a != b && behind() => b,
                (Some(id), _) | (None, Some(id)) => id,
                (None, None) => return None,
            };
            let repo = repo.to_path_buf();
            Some(Self { id, branch, repo })
        })
    }

    pub fn read(&self) -> Result<Vec<Group>> {
        let text = git(&self.repo, &["cat-file", "blob", &self.id])
            .ok_or_else(|| format!("git can't read {FILE} on {}", self.branch))?;
        Ok(parse(&text))
    }
}

fn git(repo: &Path, args: &[&str]) -> Option<String> {
    let mut git = Command::new("git");
    // Set inside git's own hooks, where they would win over the folder.
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        git.env_remove(name);
    }
    let out = git.arg("-C").arg(repo).args(args).output().ok()?;
    (out.status.success()).then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

// ---- reading it

/// A row as it was found, before its text is taken apart.
struct Found {
    group: usize,
    parent: Option<usize>,
    indent: usize,
    done: bool,
    text: String,
}

pub fn parse(text: &str) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    let mut found: Vec<Found> = Vec::new();
    // The headings above, and the rows above, each deeper than the one before.
    let mut heads: Vec<(usize, String)> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut fence: Option<String> = None;
    let (mut blank, mut titled) = (true, false);

    for line in text.lines() {
        let words = line.trim_start();
        let indent = width(line);
        if let Some(end) = &fence {
            if words.trim_end() == end {
                fence = None;
            }
        } else if let Some(mark) = fence_of(words) {
            fence = Some(mark);
        } else if let Some((level, title)) = heading(words).filter(|_| indent < 4) {
            open.clear();
            blank = true;
            if level == 1 && !titled {
                titled = true; // the title of the whole file
                continue;
            }
            heads.retain(|(above, _)| *above < level);
            groups.push(Group {
                title: bare(title),
                above: heads.iter().map(|(_, t)| t.clone()).collect(),
                ..Group::default()
            });
            heads.push((level, bare(title)));
            continue;
        } else if let Some((done, rest)) = checkbox(words) {
            while open.last().is_some_and(|&i| found[i].indent >= indent) {
                open.pop();
            }
            if groups.is_empty() {
                groups.push(Group {
                    title: "Plan".into(),
                    ..Group::default()
                });
            }
            found.push(Found {
                group: groups.len() - 1,
                parent: open.last().copied(),
                indent,
                done,
                text: rest.to_string(),
            });
            open.push(found.len() - 1);
            blank = false;
            continue;
        }

        // Anything else belongs to the row it is indented under. Right below a
        // row it needs no indent, as anywhere in Markdown.
        if !words.is_empty() {
            if indent > 0 {
                while open.len() > 1 && open.last().is_some_and(|&i| found[i].indent >= indent) {
                    open.pop();
                }
            } else if blank || list_mark(words).is_some() {
                open.clear();
            }
        }
        blank = words.is_empty();
        let (into, inside) = if let Some(&i) = open.last() {
            let inside = found[i].indent + 2;
            (&mut found[i].text, inside)
        } else if let Some(group) = groups.last_mut() {
            (&mut group.text, 0)
        } else {
            continue;
        };
        into.push('\n');
        into.push_str(dedent(line, inside));
    }

    let mut used = HashSet::new();
    for group in &mut groups {
        group.text = group.text.trim().to_string();
        group.key = unused(&mut used, format!("#{}", slug(&group.title)));
    }
    let mut rows: Vec<Row> = (found.iter())
        .map(|f| {
            let mut row = split(f.text.trim());
            row.done = f.done;
            let key = row.id.clone().unwrap_or_else(|| slug(&row.title));
            row.key = unused(&mut used, key);
            row
        })
        .collect();
    // Children come after their parent, so from the end each is complete
    // before it is handed on.
    for f in found.iter().rev() {
        let row = rows.pop().expect("one for each");
        match f.parent {
            Some(parent) => rows[parent].kids.insert(0, row),
            None => groups[f.group].rows.insert(0, row),
        }
    }
    groups
}

/// How far in a line starts. A tab counts as four.
pub fn width(line: &str) -> usize {
    (line.chars().take_while(|c| c.is_whitespace()))
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum()
}

fn dedent(line: &str, by: usize) -> &str {
    let mut left = by;
    line.trim_start_matches(|c: char| {
        let wide = if c == '\t' { 4 } else { 1 };
        let take = c.is_whitespace() && left > 0;
        left = left.saturating_sub(wide);
        take
    })
}

pub fn fence_of(words: &str) -> Option<String> {
    let mark = words.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let long = words.chars().take_while(|c| *c == mark).count();
    // ```code``` on one line is no fence.
    let rest = &words[long..];
    (long >= 3 && !rest.contains('`')).then(|| mark.to_string().repeat(long))
}

pub fn heading(words: &str) -> Option<(usize, &str)> {
    let level = words.chars().take_while(|c| *c == '#').count();
    let title = words[level..].strip_prefix(' ')?;
    let title = title.trim().trim_end_matches('#').trim_end();
    ((1..=6).contains(&level) && !title.is_empty()).then_some((level, title))
}

/// What follows `- `, `* `, `+ `, `1. ` or `1) `.
pub fn list_mark(words: &str) -> Option<&str> {
    if let Some(rest) = words.strip_prefix(['-', '*', '+']) {
        return rest.strip_prefix(' ');
    }
    let rest = words.trim_start_matches(|c: char| c.is_ascii_digit());
    (rest.len() < words.len()).then_some(())?;
    rest.strip_prefix(['.', ')'])?.strip_prefix(' ')
}

/// Any other sign than a tick leaves the row open: better one too many than a
/// row nobody sees.
fn checkbox(words: &str) -> Option<(bool, &str)> {
    let mut rest = list_mark(words)?.trim_start().strip_prefix('[')?.chars();
    let mark = rest.next()?;
    let rest = rest.as_str().strip_prefix(']')?;
    (rest.is_empty() || rest.starts_with(' ')).then(|| (matches!(mark, 'x' | 'X'), rest.trim()))
}

/// Takes a row's text apart: an ID and a remark in brackets if it starts with
/// them, then the bold text or the first sentence as its title.
fn split(src: &str) -> Row {
    let mut row = Row {
        needs: needs(src).0,
        ..Row::default()
    };
    let (mut x, mut remark) = (src, "");
    loop {
        if row.id.is_none()
            && let Some((id, rest)) = id_of(x)
        {
            row.id = Some(id.into());
            x = rest;
        } else if row.labels.is_empty()
            && remark.is_empty()
            && let Some((inside, rest)) = remark_of(x)
        {
            let parts = inside.split([',', ';']).map(str::trim);
            let (labels, other): (Vec<&str>, Vec<&str>) = parts.partition(|t| is_label(t));
            row.labels = labels.into_iter().map(str::to_string).collect();
            remark = if other.is_empty() { "" } else { inside };
            x = rest;
        } else {
            break;
        }
    }
    let first = paragraph(x);
    let (title, text) = if let Some((bold, rest)) = bold_of(first) {
        (bare(bold), &x[first.len() - rest.len()..])
    } else if let Some(end) = end_of(first, &['.', '!', '?']) {
        (bare(&first[..end]), &x[end + 1..])
    } else if first.chars().count() <= SENTENCE {
        (bare(first), &x[first.len()..])
    } else if let Some(end) = end_of(first, &[':']) {
        (bare(&first[..end]), &x[end + 1..])
    } else {
        let short: String = bare(first).chars().take(CUT).collect();
        let short = short
            .rsplit_once(' ')
            .map_or(&short[..], |(words, _)| words);
        (format!("{}…", short.trim_end_matches([',', ':', ';'])), x)
    };
    row.title = match title.trim_end_matches(['.', ':']).trim() {
        "" => row
            .id
            .clone()
            .unwrap_or_else(|| "A row without a title".into()),
        title => title.into(),
    };
    row.text = text.trim().to_string();
    if !row.title.ends_with('…') {
        row.gist = gist(&row.text);
    }
    if !remark.is_empty() {
        row.text = format!("({remark})\n\n{}", row.text).trim().to_string();
    }
    row
}

/// S1.3, AB12-4a: letters, a number, and at least one more part.
fn id_len(x: &str) -> Option<usize> {
    let letters = x.bytes().take_while(u8::is_ascii_uppercase).count();
    let digits = (x[letters..].bytes())
        .take_while(u8::is_ascii_digit)
        .count();
    if !(1..=6).contains(&letters) || digits == 0 {
        return None;
    }
    let start = letters + digits;
    let mut end = start;
    while let Some(part) = x[end..].strip_prefix(['.', '-']) {
        let long = (part.bytes())
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        if long == 0 {
            break;
        }
        end += 1 + long;
    }
    (end > start).then_some(end)
}

fn id_of(x: &str) -> Option<(&str, &str)> {
    let (id, rest) = x.split_at(id_len(x)?);
    let rest = rest.strip_prefix([':', '.']).unwrap_or(rest);
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    // "S1.3 - The title"
    let dash = (rest.strip_prefix(['-', '–', '—'])).filter(|r| r.starts_with(' '));
    Some((id, dash.unwrap_or(rest).trim_start()))
}

/// What a row says in brackets before anything else, and what follows it.
fn remark_of(x: &str) -> Option<(&str, &str)> {
    let mut deep = 0;
    let end = paragraph(x.strip_prefix('(').map(|_| x)?)
        .char_indices()
        .find_map(|(i, c)| {
            deep += match c {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            (deep == 0).then_some(i)
        })?;
    let rest = x[end + 1..].trim_start_matches([':', '.']).trim_start();
    (!rest.is_empty()).then_some((&x[1..end], rest))
}

/// One short word, such as P2 or docs.
fn is_label(t: &str) -> bool {
    (1..=14).contains(&t.chars().count())
        && t.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
}

/// The text up to the first empty line, list or piece of code.
fn paragraph(x: &str) -> &str {
    let mut end = 0;
    for line in x.split_inclusive('\n') {
        let words = line.trim();
        if end > 0 && (words.is_empty() || list_mark(words).is_some() || fence_of(words).is_some())
        {
            break;
        }
        end += line.len();
    }
    x[..end].trim_end()
}

/// The bold text at the start, and what follows it.
fn bold_of(x: &str) -> Option<(&str, &str)> {
    let (bold, rest) = x.strip_prefix("**")?.split_once("**")?;
    (!bold.trim().is_empty() && bold.chars().count() <= 2 * SENTENCE)
        .then(|| (bold, rest.strip_prefix(['.', ':']).unwrap_or(rest)))
}

/// Where one of these first ends something, if that is short enough for a title.
fn end_of(x: &str, ends: &[char]) -> Option<usize> {
    const SHORT: [&str; 6] = ["e.g", "i.e", "etc", "vs", "cf", "approx"];
    let (mut code, mut deep) = (false, 0);
    for (n, (i, c)) in x.char_indices().enumerate() {
        if n > SENTENCE {
            break;
        }
        match c {
            '`' => code = !code,
            '(' => deep += 1,
            ')' => deep -= 1,
            c if ends.contains(&c) && !code && deep <= 0 && n >= 4 => {
                let after = x[i + 1..].chars().next();
                let word = x[..i].rsplit([' ', '\n', '(']).next().unwrap_or("");
                if after.is_none_or(char::is_whitespace) && !SHORT.contains(&word) {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// What "Needs S1.2, S1.4 and S2.1." names, and where in the text it says so.
fn needs(x: &str) -> (Vec<String>, Vec<std::ops::Range<usize>>) {
    let (mut ids, mut at) = (Vec::new(), Vec::new());
    for (start, word) in x.match_indices("Needs ") {
        if x[..start].ends_with(|c: char| c.is_alphanumeric()) {
            continue;
        }
        let mut end = start + word.len();
        let mut next = end;
        while let Some(long) = id_len(&x[next..]) {
            ids.push(x[next..next + long].to_string());
            end = next + long;
            let rest = &x[end..];
            let Some(more) = [", and ", ", ", " and "]
                .iter()
                .find(|s| rest.starts_with(**s))
            else {
                break;
            };
            next = end + more.len();
        }
        if end > start + word.len() {
            end += usize::from(x[end..].starts_with('.'));
            at.push(start..end);
        }
    }
    (ids, at)
}

/// The first line of a text, without its marks and without what it needs,
/// which is shown by itself.
fn gist(text: &str) -> String {
    let mut x = text.to_string();
    for at in needs(text).1.into_iter().rev() {
        x.replace_range(at, "");
    }
    let mut fence = false;
    for line in x.lines() {
        let words = line.trim();
        if fence_of(words).is_some() {
            fence = !fence;
            continue;
        }
        let words = bare(words.trim_start_matches(['#', '>', '-', '+', '*', ' ']));
        if !fence && !words.is_empty() {
            let short: String = words.chars().take(140).collect();
            return short;
        }
    }
    String::new()
}

/// Without Markdown's marks: no emphasis, no code, links as their words.
fn bare(x: &str) -> String {
    let mut out = String::with_capacity(x.len());
    let mut rest = x;
    while let Some(c) = rest.chars().next() {
        if c == '['
            && let Some((words, after)) = rest[1..].split_once("](")
            && !words.contains('[')
            && let Some((_, after)) = after.split_once(')')
        {
            out.push_str(words);
            rest = after;
            continue;
        }
        if !matches!(c, '*' | '`') {
            out.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    crate::ops::one_line(&out)
}

/// At most 40 letters and numbers of any language, with dashes between words.
pub fn slug(x: &str) -> String {
    let mut out = String::new();
    let x = x.replace(['\'', '’'], ""); // the menu's: one word
    for word in (x.split(|c: char| !c.is_alphanumeric())).filter(|w| !w.is_empty()) {
        if !out.is_empty() && out.chars().count() + word.chars().count() >= 40 {
            break;
        }
        if !out.is_empty() {
            out.push('-');
        }
        out.extend(word.to_lowercase().chars().take(40));
    }
    if out.is_empty() { "row".into() } else { out }
}

fn unused(used: &mut HashSet<String>, key: String) -> String {
    let mut free = key.clone();
    for n in 2.. {
        if used.insert(free.clone()) {
            break;
        }
        free = format!("{key}-{n}");
    }
    free
}

// ---- using it

impl Row {
    /// Finished, with everything under it.
    pub fn over(&self) -> bool {
        self.done && self.kids.iter().all(Row::over)
    }
}

/// Every row with how deep it is, parents first.
pub fn walk<'a>(rows: &'a [Row], f: &mut dyn FnMut(&'a Row, usize)) {
    fn go<'a>(rows: &'a [Row], depth: usize, f: &mut dyn FnMut(&'a Row, usize)) {
        for row in rows {
            f(row, depth);
            go(&row.kids, depth + 1, f);
        }
    }
    go(rows, 0, f);
}

pub fn find<'a>(groups: &'a [Group], key: &str) -> Option<(&'a Group, &'a Row)> {
    let mut found = None;
    for group in groups {
        walk(&group.rows, &mut |row, _| {
            if row.key == key {
                found = Some((group, row));
            }
        });
    }
    found
}

#[cfg(test)]
mod tests;
