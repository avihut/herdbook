//! The checks in a task's text: its `- [ ]` lines, which a person ticks one by one.
//! The text is the only place they are kept in, so whoever reads it sees them.
//!
//! What counts as a check is decided here alone. The panel gets the lines it is
//! on, so it never draws a box that can't be ticked.

use crate::plan::{fence_of, heading, list_mark, width};
use crate::store::Result;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Check {
    /// The line of the text it is on, from 0.
    pub line: usize,
    /// The line after the last one that belongs to it. Checks below it count
    /// for themselves, so it ends where the first of them starts.
    pub end: usize,
    /// How many items of a list it is in, and how far in what belongs to it starts.
    pub depth: usize,
    pub inside: usize,
    pub done: bool,
    /// What it says.
    pub text: String,
    /// "3." when the list is numbered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
    /// The line of the heading it is under.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<usize>,
    /// What people and agents noted at it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
}

/// A quote in what belongs to a check, that starts with who says it:
/// `> **You:** it asked me twice`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Note {
    /// "you", or an agent's name.
    pub by: String,
    pub text: String,
    /// The lines it is on, as for a check.
    pub line: usize,
    pub end: usize,
}

/// A line that starts an item of a list.
struct Item<'a> {
    mark: &'a str,
    /// What comes after the sign, and how far in from where the item starts.
    rest: &'a str,
    inside: usize,
}

fn item(words: &str) -> Option<Item<'_>> {
    let rest = list_mark(words).or_else(|| matches!(words, "-" | "*" | "+").then_some(""))?;
    let mark = words[..words.len() - rest.len()].trim_end();
    let gap = rest.len() - rest.trim_start().len();
    // With more room than this it is an item that starts with code.
    let gap = if gap > 3 { 0 } else { gap };
    Some(Item {
        mark,
        rest: rest.trim_start(),
        inside: mark.len() + 1 + gap,
    })
}

/// Only what Markdown itself takes for a box: `[ ]`, `[x]` and `[X]`.
fn boxed(rest: &str) -> Option<(bool, &str)> {
    let (done, rest) = (rest.strip_prefix("[ ]").map(|rest| (false, rest)))
        .or_else(|| Some((true, rest.strip_prefix("[x]").or(rest.strip_prefix("[X]"))?)))?;
    let words = rest.trim();
    // Without a word there is nothing to tick.
    (rest.starts_with(char::is_whitespace) && !words.is_empty()).then_some((done, words))
}

/// Whether this line ends the code that `mark` began.
fn closes(words: &str, mark: &str) -> bool {
    let words = words.trim_end();
    words.starts_with(mark) && words.chars().all(|c| mark.starts_with(c))
}

pub fn of(text: &str) -> Vec<Check> {
    let mut out: Vec<Check> = Vec::new();
    // How far in the text of each list item around a line starts.
    let mut around: Vec<usize> = Vec::new();
    let mut open: Option<usize> = None; // the check that the next lines belong to
    let mut head = None;
    let mut fence: Option<String> = None;
    let mut blank = true;
    let mut last = 0; // the line after the last one with words on it

    for (n, line) in text.lines().enumerate() {
        let words = line.trim_start();
        if let Some(mark) = &fence {
            if closes(words, mark) {
                fence = None;
            }
            last = n + 1;
            continue;
        }
        if words.trim_end().is_empty() {
            blank = true;
            continue;
        }
        let far = width(line);
        let found = item(words);
        let title = heading(words).is_some();
        // Right below a paragraph, a line without an indent still belongs to it.
        if blank || title || found.is_some() || fence_of(words).is_some() {
            while around.last().is_some_and(|inside| far < *inside) {
                around.pop();
            }
        }
        let base = around.last().copied().unwrap_or(0);
        let code = far >= base + 4;
        if let Some(i) =
            open.filter(|&i| !code && far < out[i].inside && (blank || title || found.is_some()))
        {
            out[i].end = last;
            open = None;
        }
        blank = false;
        if !code {
            if let Some(mark) = fence_of(words) {
                fence = Some(mark);
            } else if title && base == 0 {
                head = Some(n);
            } else if let Some(item) = found {
                let inside = far + item.inside;
                let depth = around.len();
                around.push(inside);
                if let Some((done, said)) = boxed(item.rest) {
                    if let Some(i) = open {
                        out[i].end = last;
                    }
                    open = Some(out.len());
                    out.push(Check {
                        line: n,
                        end: n + 1,
                        depth,
                        inside,
                        done,
                        text: said.to_string(),
                        mark: (item.mark.len() > 1).then(|| item.mark.to_string()),
                        head,
                        notes: Vec::new(),
                    });
                }
            }
        }
        last = n + 1;
    }
    if let Some(i) = open {
        out[i].end = last;
    }
    let lines: Vec<&str> = text.lines().collect();
    for check in &mut out {
        check.notes = notes(&lines, check);
    }
    out
}

/// What a line of a quote says.
fn quote(line: &str) -> Option<&str> {
    let said = line.trim_start().strip_prefix('>')?;
    Some(said.strip_prefix(' ').unwrap_or(said).trim_end())
}

fn notes(lines: &[&str], check: &Check) -> Vec<Note> {
    let mut out = Vec::new();
    let mut fence: Option<String> = None;
    let mut n = check.line + 1;
    while n < check.end {
        let words = lines[n].trim_start();
        let first = match &fence {
            Some(mark) => {
                if closes(words, mark) {
                    fence = None;
                }
                None
            }
            None => {
                fence = fence_of(words);
                quote(lines[n]).filter(|_| width(lines[n]) < check.inside + 4)
            }
        };
        let Some(first) = first else {
            n += 1;
            continue;
        };
        let line = n;
        n += 1;
        let rest: Vec<&str> = (lines[n..check.end].iter())
            .map_while(|line| quote(line))
            .collect();
        n += rest.len();
        let who = (first.strip_prefix("**")).and_then(|said| said.split_once(":**"));
        let Some((by, said)) = who.filter(|(by, _)| !by.trim().is_empty() && !by.contains('*'))
        else {
            continue;
        };
        let said = [&[said.trim_start()][..], &rest].concat().join("\n");
        out.push(Note {
            by: if by == "You" { "you" } else { by }.to_string(),
            text: said.trim().to_string(),
            line,
            end: n,
        });
    }
    out
}

/// "2/5", or None for a text without checks.
pub fn count(text: &str) -> Option<String> {
    let all = of(text);
    let done = all.iter().filter(|c| c.done).count();
    (!all.is_empty()).then(|| format!("{done}/{}", all.len()))
}

/// The text with the boxes on these lines ticked, or opened again. Every other
/// character stays as it was.
fn set(text: &str, lines: &[usize], done: bool) -> String {
    let mark = if done { "[x]" } else { "[ ]" };
    (text.split_inclusive('\n').enumerate())
        .map(
            |(n, line)| match line.find('[').filter(|_| lines.contains(&n)) {
                Some(at) => format!("{}{mark}{}", &line[..at], &line[at + 3..]),
                None => line.to_string(),
            },
        )
        .collect()
}

/// Ticks one check, counted from 1, or opens it again. With `said`, the text may
/// have changed since somebody looked at it: the check is the one that says
/// this, and if that can't be told apart, none is.
pub fn tick(text: &str, n: usize, said: Option<&str>, done: bool) -> Result<(String, Check)> {
    let found = find(text, n, said)?;
    Ok((set(text, &[found.line], done), found))
}

/// Writes what `by` has to say at a check, in place of what they said there
/// before. Without words, that goes. The check is found as for a tick.
pub fn note(
    text: &str,
    n: usize,
    said: Option<&str>,
    by: &str,
    words: &str,
) -> Result<(String, Check)> {
    let found = find(text, n, said)?;
    let mut new = put(text, &found, by, words.trim());
    if !text.ends_with('\n') {
        new.truncate(new.trim_end().len());
    }
    Ok((new, found))
}

fn put(text: &str, check: &Check, by: &str, words: &str) -> String {
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    let quoted = |line: Option<&String>| line.is_some_and(|line| quote(line).is_some());
    let empty = |line: Option<&String>| line.is_some_and(|line| line.trim().is_empty());
    let by = by.replace('*', "");
    let name = if by == "you" { "You" } else { &by };
    let pad = " ".repeat(check.inside);
    let mut new: Vec<String> = (format!("**{name}:** {words}").lines())
        .map(|line| format!("{pad}> {line}").trim_end().to_string() + "\n")
        .collect();
    let had = check.notes.iter().find(|note| note.by == by);
    let Some(had) = had else {
        if words.is_empty() {
            return text.to_string();
        }
        let at = check.end;
        if let Some(line) = lines[at - 1].strip_suffix('\n').is_none().then_some(at - 1) {
            lines[line].push('\n');
        }
        // Or two quotes would be one.
        if quoted(lines.get(at - 1)) {
            new.insert(0, "\n".into());
        }
        lines.splice(at..at, new);
        return lines.concat();
    };
    if !words.is_empty() {
        lines.splice(had.line..had.end, new);
        return lines.concat();
    }
    lines.drain(had.line..had.end);
    // The empty line that kept it apart from another one.
    let at = had.line;
    if at >= 2 && empty(lines.get(at - 1)) && quoted(lines.get(at - 2)) {
        lines.remove(at - 1);
    } else if empty(lines.get(at)) && quoted(lines.get(at + 1)) {
        lines.remove(at);
    }
    lines.concat()
}

fn find(text: &str, n: usize, said: Option<&str>) -> Result<Check> {
    let all = of(text);
    if all.is_empty() {
        return Err("there are no checks in its text".into());
    }
    let there = n.checked_sub(1).and_then(|i| all.get(i));
    let found = match said {
        None => there.ok_or_else(|| match all.len() {
            1 => format!("there is no check {n}, only one"),
            len => format!("there is no check {n}, they go from 1 to {len}"),
        })?,
        Some(said) => {
            let same: Vec<_> = all.iter().filter(|c| c.text == said).collect();
            match &same[..] {
                [] => {
                    return Err("its text has changed, and this check isn't in it any more".into());
                }
                [one] => one,
                _ => there
                    .filter(|c| c.text == said)
                    .ok_or("its text has changed, and more than one check in it says this")?,
            }
        }
    };
    Ok(found.clone())
}

/// What a new text for a task kept of the old one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Kept {
    pub ticks: usize,
    pub notes: usize,
}

/// A new text for a task, with the ticks of the old one, and what the person
/// noted, at every check that still says the same. It never takes a tick away,
/// and where it can't tell two checks apart, none is ticked: one too few is
/// noticed, one too many isn't.
pub fn carry(old: &str, new: &str) -> (String, Kept) {
    let (was, now) = (of(old), of(new));
    fn yours(check: &Check) -> Option<&Note> {
        check.notes.iter().find(|note| note.by == "you")
    }
    if !was.iter().any(|c| c.done || yours(c).is_some()) {
        return (new.to_string(), Kept::default());
    }
    let (titles_was, titles_now) = (titles(old), titles(new));
    let mut lines = Vec::new();
    let mut said = Vec::new();
    // First by what it says and the heading it is under, then by what it says.
    let by_head = (pairs(&was, |c| (under(&titles_was, c), c.text.as_str())))
        .into_iter()
        .collect::<HashMap<_, _>>();
    let by_words = pairs(&was, |c| c.text.as_str())
        .into_iter()
        .collect::<HashMap<_, _>>();
    let now_head = pairs(&now, |c| (under(&titles_now, c), c.text.as_str()));
    let now_words: HashMap<_, _> = pairs(&now, |c| c.text.as_str()).into_iter().collect();
    for (key, here) in now_head {
        let there = by_head.get(&key).filter(|there| there.len() == here.len());
        let there = there.or_else(|| {
            let alone = now_words.get(key.1).is_some_and(|all| all.len() == 1);
            by_words
                .get(key.1)
                .filter(|there| alone && there.len() == 1)
        });
        for (now, was) in here.iter().zip(there.into_iter().flatten()) {
            if was.done && !now.done {
                lines.push(now.line);
            }
            if let (Some(note), None) = (yours(was), yours(now)) {
                said.push((*now, note));
            }
        }
    }
    let kept = Kept {
        ticks: lines.len(),
        notes: said.len(),
    };
    // From the end, so that the lines above stay where they are.
    said.sort_by_key(|(check, _)| std::cmp::Reverse(check.line));
    let text = (said.iter()).fold(set(new, &lines, true), |text, (check, note)| {
        put(&text, check, "you", &note.text)
    });
    (text, kept)
}

/// The checks that share a key, in the order of the text.
fn pairs<'a, K: std::hash::Hash + Eq>(
    all: &'a [Check],
    key: impl Fn(&'a Check) -> K,
) -> Vec<(K, Vec<&'a Check>)> {
    let mut at: HashMap<K, usize> = HashMap::new();
    let mut out: Vec<Vec<&Check>> = Vec::new();
    for check in all {
        let i = *at.entry(key(check)).or_insert(out.len());
        if i == out.len() {
            out.push(Vec::new());
        }
        out[i].push(check);
    }
    let mut keyed: Vec<_> = at.into_iter().collect();
    keyed.sort_by_key(|(_, i)| *i);
    (keyed.into_iter().zip(out))
        .map(|((key, _), list)| (key, list))
        .collect()
}

fn titles(text: &str) -> Vec<&str> {
    (text.lines())
        .map(|line| heading(line.trim_start()).map_or("", |(_, title)| title))
        .collect()
}

fn under<'a>(titles: &[&'a str], check: &Check) -> &'a str {
    check.head.map_or("", |line| titles[line])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> Vec<(usize, bool, String)> {
        of(text)
            .into_iter()
            .map(|c| (c.line, c.done, c.text))
            .collect()
    }

    fn ticks(ticks: usize) -> Kept {
        Kept { ticks, notes: 0 }
    }

    fn lines(text: &str) -> Vec<usize> {
        of(text).iter().map(|c| c.line).collect()
    }

    #[test]
    fn every_kind_of_list_can_have_checks() {
        let text = "Try it.\n\n- [ ] one\n* [x] two\n+ [X] three\n\n1. [ ] four\n2) [x] five\n";
        assert_eq!(
            said(text),
            [
                (2, false, "one".into()),
                (3, true, "two".into()),
                (4, true, "three".into()),
                (6, false, "four".into()),
                (7, true, "five".into()),
            ]
        );
        let marks: Vec<_> = of(text).into_iter().map(|c| c.mark).collect();
        assert_eq!(
            marks,
            [None, None, None, Some("1.".into()), Some("2)".into())]
        );
    }

    #[test]
    fn what_only_looks_like_a_check_is_none() {
        for text in [
            "- [] no room",
            "- [ ]",
            "- [x]glued",
            "- [-] another sign",
            "- [a] letter",
            "- [x](https://example.com)",
            "[ ] no list",
            "text - [ ] inside",
            "> - [ ] in a quote",
            "```\n- [ ] code\n```",
            "~~~md\n- [ ] code\n```\n- [ ] still code\n~~~",
            "````\n```\n- [ ] code\n````",
            "Text:\n\n    - [ ] indented code",
            "- a\n\n      - [ ] indented code in an item",
            "- [x]",
        ] {
            assert_eq!(said(text), [], "{text}");
        }
        assert_eq!(lines("```\ncode\n`````\n- [ ] after it"), [3]);
        assert_eq!(lines("```code``` on one line\n- [ ] after it"), [1]);
    }

    #[test]
    fn checks_can_be_nested() {
        let text = "- Phone\n  - [ ] one\n    - [x] two\n- [ ] three\n    - [ ] four\n\t- [ ] five";
        let found: Vec<_> = of(text)
            .into_iter()
            .map(|c| (c.line, c.depth, c.inside))
            .collect();
        assert_eq!(
            found,
            [(1, 1, 4), (2, 2, 6), (3, 0, 2), (4, 1, 6), (5, 1, 6)]
        );
    }

    #[test]
    fn what_is_below_a_check_belongs_to_it() {
        let ends = |text: &str| of(text).iter().map(|c| (c.line, c.end)).collect::<Vec<_>>();
        assert_eq!(ends("- [ ] one\n  more\n\n  and more\n\nText"), [(0, 4)]);
        assert_eq!(ends("- [ ] one\nright below\n\nText"), [(0, 2)]);
        assert_eq!(
            ends("- [ ] one\n  - [ ] two\n    more\n- three"),
            [(0, 1), (1, 3)]
        );
        assert_eq!(
            ends("- [ ] one\n  ```\n  code\n\n  ```\n## Two\n- [ ] x"),
            [(0, 5), (6, 7)]
        );
        assert_eq!(ends("- [ ] one\n  - plain\n  - [ ] two"), [(0, 2), (2, 3)]);
        assert_eq!(ends("- [ ] one\n\n\n"), [(0, 1)]);
    }

    #[test]
    fn a_check_knows_its_heading() {
        let text = "- [ ] zero\n\n# A\n- [ ] one\n### B\n```\n# no heading\n```\n- [ ] two\n";
        let heads: Vec<_> = of(text).into_iter().map(|c| c.head).collect();
        assert_eq!(heads, [None, Some(2), Some(4)]);
    }

    #[test]
    fn a_tick_changes_three_characters() {
        let text = "See [it](x).\r\n\r\n- [ ] one [link](y)\r\n\t* [X]  two \r\n";
        let (ticked, check) = tick(text, 1, None, true).unwrap();
        assert_eq!(ticked, text.replace("- [ ]", "- [x]"));
        assert_eq!(check.text, "one [link](y)");
        assert_eq!(tick(&ticked, 1, None, false).unwrap().0, text);
        assert_eq!(
            tick(text, 2, None, false).unwrap().0,
            text.replace("[X]", "[ ]")
        );
        assert_eq!(
            tick(text, 2, None, true).unwrap().0,
            text.replace("[X]", "[x]")
        );
        for n in [0, 3] {
            assert!(
                tick(text, n, None, true)
                    .unwrap_err()
                    .to_string()
                    .contains("from 1 to 2")
            );
        }
        assert!(tick("Text", 1, None, true).is_err());
    }

    #[test]
    fn a_tick_finds_its_check_in_a_text_that_has_changed() {
        let text = "- [ ] new\n- [ ] one\n- [ ] same\n- [ ] same\n";
        assert_eq!(tick(text, 1, Some("one"), true).unwrap().1.line, 1);
        assert_eq!(tick(text, 9, Some("one"), true).unwrap().1.line, 1);
        assert_eq!(tick(text, 4, Some("same"), true).unwrap().1.line, 3);
        assert!(tick(text, 2, Some("same"), true).is_err());
        assert!(tick(text, 1, Some("gone"), true).is_err());
    }

    #[test]
    fn ticks_stay_in_a_new_text() {
        let old = "## A\n- [x] one\n- [ ] two\n- [x] three\n";
        let (new, kept) = carry(
            old,
            "New\n\n## A\n- [ ] zero\n- [ ] three!\n- [ ] two\n* [ ] one\n",
        );
        assert_eq!(kept, ticks(1));
        assert_eq!(
            new,
            "New\n\n## A\n- [ ] zero\n- [ ] three!\n- [ ] two\n* [x] one\n"
        );
        // Under another heading it is still the only one that says this.
        assert_eq!(
            carry(old, "## B\n- [ ] one"),
            ("## B\n- [x] one".into(), ticks(1))
        );
        // A tick of its own is never taken away, and isn't counted.
        assert_eq!(
            carry(old, "- [x] one\n- [x] two"),
            ("- [x] one\n- [x] two".into(), ticks(0))
        );
        assert_eq!(
            carry("no checks", "- [ ] one"),
            ("- [ ] one".into(), ticks(0))
        );
    }

    #[test]
    fn checks_that_say_the_same_are_told_apart_or_left_open() {
        let old = "## A\n- [x] works\n## B\n- [ ] works\n";
        assert_eq!(carry(old, old), (old.into(), ticks(0)));
        let fresh = old.replace("[x]", "[ ]");
        assert_eq!(carry(old, &fresh), (old.into(), ticks(1)));
        assert_eq!(
            carry(old, "## B\n- [ ] works"),
            ("## B\n- [ ] works".into(), ticks(0))
        );
        // Which of the two is left can't be told.
        assert_eq!(
            carry(old, "## C\n- [ ] works"),
            ("## C\n- [ ] works".into(), ticks(0))
        );
        // Two in one place go by their order, unless one of them is gone.
        let two = "- [ ] works\n- [x] works";
        assert_eq!(
            carry(two, "- [ ] works\n- [ ] works"),
            (two.into(), ticks(1))
        );
        assert_eq!(carry(two, "- [ ] works"), ("- [ ] works".into(), ticks(0)));
    }

    const TRY: &str = "\
Try it.

- [ ] Signing in
  Sign out first.
  - [ ] on a tablet
- [x] Signing out
";

    fn noted(text: &str, n: usize, by: &str, words: &str) -> String {
        note(text, n, None, by, words).unwrap().0
    }

    #[test]
    fn a_note_is_a_quote_at_its_check() {
        let one = noted(TRY, 1, "you", "It asked me twice.");
        assert_eq!(
            one,
            "\
Try it.

- [ ] Signing in
  Sign out first.
  > **You:** It asked me twice.
  - [ ] on a tablet
- [x] Signing out
"
        );
        let all = of(&one);
        assert_eq!(all.len(), 3);
        let note = Note {
            by: "you".into(),
            text: "It asked me twice.".into(),
            line: 4,
            end: 5,
        };
        assert_eq!(all[0].notes, [note]);
        assert!(all[1].notes.is_empty() && all[2].notes.is_empty());
    }

    #[test]
    fn a_note_can_be_changed_and_removed() {
        let one = noted(TRY, 2, "you", "Once\n\n- or twice");
        assert!(
            one.contains("    > **You:** Once\n    >\n    > - or twice\n- [x]"),
            "{one}"
        );
        assert_eq!(of(&one)[1].notes[0].text, "Once\n\n- or twice");
        let two = noted(&one, 2, "you", "Never");
        assert_eq!(two, noted(TRY, 2, "you", "Never"));
        assert_eq!(noted(&two, 2, "you", ""), TRY);
        assert_eq!(noted(TRY, 2, "you", ""), TRY, "there was none");
    }

    #[test]
    fn everybody_has_a_note_of_their_own() {
        let mine = noted(TRY, 1, "you", "It asked me twice.");
        let both = noted(&mine, 1, "auth/builder", "Fixed, please try again.");
        let all = of(&both);
        let said: Vec<_> = all[0].notes.iter().map(|n| n.by.as_str()).collect();
        assert_eq!(said, ["you", "auth/builder"]);
        assert!(
            both.contains("twice.\n\n  > **auth/builder:** Fixed"),
            "{both}"
        );
        assert_eq!(noted(&both, 1, "auth/builder", ""), mine);
        let theirs = noted(&both, 1, "you", "");
        assert_eq!(
            theirs,
            noted(TRY, 1, "auth/builder", "Fixed, please try again.")
        );
    }

    #[test]
    fn a_note_goes_to_the_end_of_a_text_too() {
        let text = noted("- [ ] one", 1, "you", "Yes");
        assert_eq!(text, "- [ ] one\n  > **You:** Yes");
        assert_eq!(noted(&text, 1, "you", ""), "- [ ] one");
        let text = noted(
            "1. [ ] one\n\n   ```\n   > **You:** code\n   ```\n\nAfter\n",
            1,
            "you",
            "Yes",
        );
        assert_eq!(
            text,
            "1. [ ] one\n\n   ```\n   > **You:** code\n   ```\n   > **You:** Yes\n\nAfter\n"
        );
        assert_eq!(of(&text)[0].notes.len(), 1, "code says nothing");
    }

    #[test]
    fn a_plain_quote_is_no_note() {
        let text =
            "- [ ] one\n  > It says **this:** no\n  > **You:** nor this\n\n  > ** :** nor this\n";
        assert!(of(text)[0].notes.is_empty());
    }

    #[test]
    fn what_a_person_noted_stays_in_a_new_text() {
        let old = noted(TRY, 1, "you", "It asked me twice.");
        let old = noted(&old, 1, "auth/builder", "Fixed.");
        let new = "# Once more\n\n- [ ] Something new\n- [ ] Signing in\n- [ ] Signing out\n";
        let (text, kept) = carry(&old, new);
        assert_eq!(kept, Kept { ticks: 1, notes: 1 });
        assert_eq!(
            text,
            "# Once more\n\n- [ ] Something new\n- [ ] Signing in\n  > **You:** It asked me twice.\n- [x] Signing out\n"
        );
        assert_eq!(
            carry(&text, &text),
            (text.clone(), Kept::default()),
            "it has all of them"
        );
    }
}
