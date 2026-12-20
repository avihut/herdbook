use super::*;

/// Titles with what is under them: `One (Two, Three x)`.
fn picture(rows: &[Row]) -> String {
    let one = |row: &Row| {
        let done = if row.done { " x" } else { "" };
        match picture(&row.kids) {
            kids if kids.is_empty() => format!("{}{done}", row.title),
            kids => format!("{}{done} ({kids})", row.title),
        }
    };
    rows.iter().map(one).collect::<Vec<_>>().join(", ")
}

fn row(text: &str) -> Row {
    let mut groups = parse(&format!("## G\n- [ ] {text}\n"));
    groups.remove(0).rows.remove(0)
}

#[test]
fn headings_rows_and_steps() {
    let groups = parse(
        "# The whole plan
Some words about it.

## Sign-in
What this part is for.

- [x] S1.1 Issue tokens
- [ ] S1.2 Rotate tokens
  - [ ] Log the refused ones
    - [x] Pick a format
  - [ ] Cap the age
* [ ] Another kind of list
1. [X] And a numbered one

### Later
No rows here.

## Sync
+ [ ] Split the queue
",
    );
    let seen: Vec<_> = (groups.iter())
        .map(|g| (g.title.as_str(), g.above.join("/"), picture(&g.rows)))
        .collect();
    assert_eq!(
        seen,
        [
            ("Sign-in", "".into(), "Issue tokens x, Rotate tokens (Log the refused ones (Pick a format x), Cap the age), Another kind of list, And a numbered one x".into()),
            ("Later", "Sign-in".into(), String::new()),
            ("Sync", "".into(), "Split the queue".into()),
        ]
    );
    assert_eq!(groups[0].text, "What this part is for.");
    assert_eq!(groups[0].rows[1].key, "S1.2");
    assert_eq!(groups[0].rows[1].kids[0].key, "log-the-refused-ones");
    assert!(!groups[0].rows[1].over());
}

#[test]
fn a_plan_without_headings_or_rows() {
    assert_eq!(
        picture(&parse("- [ ] One\n- [ ] Two\n")[0].rows),
        "One, Two"
    );
    assert!(parse("Just text\n- and a list\n").is_empty());
    assert!(parse("").is_empty());
    assert_eq!(parse("## A\r\n- [ ] One\r\n- [ ] Two\r\n")[0].rows.len(), 2);
}

#[test]
fn text_belongs_to_the_row_above_it() {
    let groups = parse(
        "## G
- [ ] **One.** First line
goes on without an indent.

  A second paragraph:

  - a list
  - of things

  ```md
  - [ ] not a row
  ## not a heading
  ```
  - [ ] Step.
    Its text.
  Back to the first.
- [ ] Two

Not about Two.
- not a row
",
    );
    let rows = &groups[0].rows;
    assert_eq!(picture(rows), "One (Step), Two");
    assert_eq!(
        rows[0].text,
        "First line\ngoes on without an indent.\n\nA second paragraph:\n\n- a list\n- of things\n\n```md\n- [ ] not a row\n## not a heading\n```\nBack to the first."
    );
    assert_eq!(rows[0].gist, "First line");
    assert_eq!(rows[0].kids[0].text, "Its text.");
    assert_eq!(rows[1].text, "");
    assert_eq!(groups[0].text, "Not about Two.\n- not a row");
}

#[test]
fn a_title_is_the_bold_text_or_the_first_sentence() {
    let title = |text: &str| row(text).title;
    assert_eq!(
        title("**The `menu` says “cookie”.** More."),
        "The menu says “cookie”"
    );
    assert_eq!(
        title("Cut the 2.0 release. Then rest."),
        "Cut the 2.0 release"
    );
    assert_eq!(
        title("Read [the notes](https://x.test/a) first"),
        "Read the notes first"
    );
    assert_eq!(title("Retry, e.g. twice. Then stop."), "Retry, e.g. twice");
    assert_eq!(title("Run `a. b` again! Now"), "Run a. b again");
    assert_eq!(title("**"), "A row without a title");
    assert_eq!(title(""), "A row without a title");
    assert_eq!(title("S1.3"), "S1.3");

    let long = row(&format!(
        "When {}it stops. Then more.",
        "the queue is long ".repeat(9)
    ));
    assert!(
        long.title.ends_with('…') && long.title.chars().count() <= 97,
        "{}",
        long.title
    );
    assert!(long.text.starts_with("When the queue"), "nothing is lost");
    assert_eq!(long.gist, "", "the text only says the title again");

    let colon = row(&format!(
        "Split the sync queue: {}",
        "in pieces of a hundred ".repeat(9)
    ));
    assert_eq!(colon.title, "Split the sync queue");
    assert!(colon.text.starts_with("in pieces"));
    // What is in brackets ends nothing.
    let inside = format!(
        "CI (parked, 2 May: see below. Or not) on Macs: {}",
        "more ".repeat(30)
    );
    assert_eq!(
        title(&inside),
        "CI (parked, 2 May: see below. Or not) on Macs"
    );
    // Cutting never lands inside a letter.
    assert!(title(&"é—日本語 ".repeat(60)).ends_with('…'));
    assert!(title(&"日".repeat(300)).ends_with('…'));
}

#[test]
fn ids_labels_and_remarks() {
    let parts = |text: &str| {
        let r = row(text);
        (r.id.unwrap_or_default(), r.labels.join(","), r.title)
    };
    let want = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    assert_eq!(
        parts("S1.3 (P2, docs) Title"),
        want("S1.3", "P2,docs", "Title")
    );
    assert_eq!(parts("(P2) AB12-4a: Title"), want("AB12-4a", "P2", "Title"));
    assert_eq!(parts("S1.3 — **Title.** Text"), want("S1.3", "", "Title"));
    assert_eq!(parts("S1.3's rest"), want("", "", "S1.3's rest"));
    assert_eq!(parts("P2 is no ID"), want("", "", "P2 is no ID"));
    assert_eq!(parts("(just a note)"), want("", "", "(just a note)"));
    assert_eq!(parts("(open Title"), want("", "", "(open Title"));

    let found = row("(P3, found in review (twice), 2 May; docs) The page says “cookie”. Fix it.");
    assert_eq!(found.labels, ["P3", "docs"]);
    assert_eq!(found.title, "The page says “cookie”");
    assert_eq!(found.gist, "Fix it.");
    assert_eq!(
        found.text, "(P3, found in review (twice), 2 May; docs)\n\nFix it.",
        "the remark stays readable"
    );
}

#[test]
fn what_a_row_needs() {
    let r = row("S1.5 Ship it. Needs S1.2, S1.3 and S2.1. Needs care too. The rest.");
    assert_eq!(r.needs, ["S1.2", "S1.3", "S2.1"]);
    assert_eq!(r.gist, "Needs care too. The rest.");
    assert!(r.text.starts_with("Needs S1.2"));
    assert!(row("Nobody Needs-S1.2 this").needs.is_empty());
}

#[test]
fn keys_never_repeat() {
    let groups = parse(
        "## A\n- [ ] Same\n- [ ] Same\n- [ ] S1.1 x\n- [ ] S1.1 y\n- [ ] ?!\n## A\n- [ ] Same 2\n",
    );
    let mut keys = Vec::new();
    for g in &groups {
        keys.push(g.key.as_str());
        walk(&g.rows, &mut |row, _| keys.push(row.key.as_str()));
    }
    assert_eq!(
        keys,
        [
            "#a", "same", "same-2", "S1.1", "S1.1-2", "row", "#a-2", "same-2-2"
        ]
    );
    assert_eq!(find(&groups, "S1.1-2").expect("there").1.title, "y");
    assert!(find(&groups, "S9.9").is_none());
}

/// Whatever is in the file, reading it ends, and keeps every checkbox.
#[test]
fn any_text_can_be_read() {
    let bits = [
        "- [ ] ", "  ", "\n", "# ", "## ", "`", "```", "**", "(", ")", "S1.2", "Needs ", "é",
        "日本", ". ", "[a](", "\t", "1. [x] ", "a ", ":", "\r\n",
    ];
    let mut seed = 7_u64;
    for _ in 0..4_000 {
        let mut text = String::new();
        for _ in 0..40 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            text += bits[usize::try_from((seed >> 33) % bits.len() as u64).expect("small")];
        }
        for g in parse(&text) {
            walk(&g.rows, &mut |row, _| {
                assert!(!row.title.is_empty() && !row.key.is_empty())
            });
        }
    }
}
