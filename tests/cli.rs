//! The command as people and agents use it. Every test has a folder of its
//! own, so none of them touches the real list.

use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

fn command(dir: &TempDir, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_herdbook"));
    c.args(args).env("HERDBOOK_DIR", dir.path());
    // No test asks a site for anything.
    c.env("HERDBOOK_PREVIEWS", "off");
    // Nor reads what the real app has left unsaved, see `files`.
    c.env("HERDR_APP_HOME", "/nowhere/app");
    for var in ["HC_TERMINAL_ID", "HERDBOOK_AS", "HERDBOOK_SPACE"] {
        c.env_remove(var);
    }
    // As in one of git's hooks, where these would win over the folder. The
    // repository isn't there, so nothing can be written to a real one.
    c.env("GIT_DIR", "/nowhere/.git")
        .env("GIT_INDEX_FILE", "/nowhere/.git/index");
    c
}

fn raw(dir: &TempDir, args: &[&str]) -> Output {
    command(dir, args).output().unwrap()
}

fn ok(dir: &TempDir, args: &[&str]) -> String {
    let out = raw(dir, args);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn fails(dir: &TempDir, args: &[&str]) -> String {
    let out = raw(dir, args);
    assert!(!out.status.success(), "{args:?} should fail");
    String::from_utf8(out.stderr).unwrap()
}

fn desk() -> TempDir {
    let dir = TempDir::new().unwrap();
    ok(&dir, &["spaces", "--add", "auth"]);
    dir
}

fn add(dir: &TempDir, title: &str, more: &[&str]) -> String {
    let args = [&["--space", "auth", "--json", "add", title], more].concat();
    let made: Value = serde_json::from_str(&ok(dir, &args)).unwrap();
    made["id"].as_str().unwrap().to_string()
}

fn list(dir: &TempDir) -> String {
    ok(dir, &["--space", "auth", "list"])
}

#[test]
fn a_list_from_start_to_finish() {
    let dir = desk();
    let a = add(&dir, "Rotate tokens", &[]);
    let b = add(&dir, "Keep the old one valid", &["--under", &a]);
    let c = add(&dir, "Write it down", &[]);
    ok(&dir, &["start", &b]);
    ok(&dir, &["assign", &b, "auth/builder"]);
    ok(&dir, &["importance", &b, "high"]);
    let want = format!(
        "# auth\n- [ ] Rotate tokens  ^{a}\n  - [/] Keep the old one valid  @auth/builder  !high  ^{b}\n- [ ] Write it down  ^{c}\n"
    );
    assert_eq!(list(&dir), want);

    ok(&dir, &["done", &a]);
    assert!(list(&dir).contains("  - [x] Keep"));
    ok(&dir, &["reopen", &b]);
    assert!(
        list(&dir).contains("- [ ] Rotate"),
        "its parent reopens too"
    );
    ok(&dir, &["undo"]);
    ok(&dir, &["undo"]);
    assert_eq!(list(&dir), want);

    ok(&dir, &["move", &c, "--before", &a]);
    assert!(list(&dir).starts_with("# auth\n- [ ] Write"));
    ok(&dir, &["move", &a, "--under", &c]);
    ok(&dir, &["rm", &c]);
    assert_eq!(list(&dir), "# auth\n");
    assert_eq!(ok(&dir, &["undo", "--run"]), "Undid 9 changes\n");
    assert_eq!(ok(&dir, &["undo"]), "Nothing to undo\n");
    assert_eq!(ok(&dir, &["redo", "--run"]), "Redid 9 changes\n");
}

#[test]
fn text_is_piped_in() {
    let dir = desk();
    let id = add(&dir, "Ask", &[]);
    let body = |text: &str| {
        let mut child = (command(&dir, &["body", &id])
            .stdin(Stdio::piped())
            .stdout(Stdio::null()))
        .spawn()
        .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
        assert!(child.wait().unwrap().success());
    };
    body("## Who\nAsk the team.\n\n");
    assert_eq!(
        ok(&dir, &["show", &id]),
        format!("- [ ] Ask  …  ^{id}\n\n## Who\nAsk the team.\n")
    );
    body("");
    assert_eq!(ok(&dir, &["show", &id]), format!("- [ ] Ask  ^{id}\n"));
}

/// Gives a task a text as `who`, and returns what the command says.
fn write_text(dir: &TempDir, who: &str, id: &str, text: &str, more: &[&str]) -> String {
    let mut child = (command(dir, &[&["--as", who, "body", id], more].concat())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped()))
    .spawn()
    .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    pipe.write_all(text.as_bytes()).unwrap();
    drop(pipe);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn a_check_in_a_text_is_ticked() {
    let dir = desk();
    let text = "Try it.\n\n## Phone\n- [ ] It **asks** once\n  Lock it first.\n- [ ] It ends";
    let id = add(&dir, "Sign-in", &["--text", text]);
    add(&dir, "Other", &["--text", "No checks"]);
    let shown = || serde_json::from_str::<Value>(&ok(&dir, &["--json", "show", &id])).unwrap();
    assert!(list(&dir).contains("Sign-in  … 0/2  ^"), "{}", list(&dir));

    let said = ok(&dir, &["tick", &id, "1"]);
    assert_eq!(said, "Tick “It **asks** once” in “Sign-in”\n");
    assert!(
        ok(&dir, &["show", &id]).contains("- [x] It **asks** once\n  Lock it first.\n- [ ] It")
    );
    assert!(list(&dir).contains("  … 1/2  "));
    let first = json!({ "line": 3, "end": 5, "depth": 0, "inside": 2, "done": true,
        "text": "It **asks** once", "head": 2 });
    assert_eq!(shown()["checks"][0], first);

    // The panel's list has them too, and a text without any says nothing of them.
    let all: Value =
        serde_json::from_str(&ok(&dir, &["--json", "--space", "auth", "list"])).unwrap();
    let tasks = &all["spaces"][0]["tasks"];
    assert_eq!(tasks[0]["checks"][0], first);
    assert_eq!(tasks[1]["checks"], Value::Null);

    assert_eq!(ok(&dir, &["tick", &id, "1"]), "Nothing to change\n");
    ok(&dir, &["undo"]);
    assert_eq!(shown()["body"], text);
    ok(&dir, &["redo"]);
    ok(&dir, &["tick", &id, "1", "--off"]);
    assert_eq!(shown()["body"], text);

    // By what it says, wherever it is by now.
    write_text(&dir, "you", &id, "- [ ] New\n- [ ] It ends", &[]);
    ok(&dir, &["tick", &id, "1", "--says", "It ends"]);
    assert_eq!(shown()["body"], "- [ ] New\n- [x] It ends");
    let gone = fails(&dir, &["tick", &id, "1", "--says", "It **asks** once"]);
    assert!(gone.contains("isn't in it any more"), "{gone}");
    assert!(fails(&dir, &["tick", &id, "3"]).contains("from 1 to 2"));
}

#[test]
fn an_agent_that_rewrites_a_text_keeps_its_ticks() {
    let dir = desk();
    let id = add(&dir, "Sign-in", &["--text=- [x] One\n- [ ] Two"]);
    let body = || {
        let shown: Value = serde_json::from_str(&ok(&dir, &["--json", "show", &id])).unwrap();
        shown["body"].as_str().unwrap().to_string()
    };
    let new = "Again.\n\n- [ ] Zero\n- [ ] One";
    let said = write_text(&dir, "auth/builder", &id, new, &[]);
    assert!(said.contains("\nKept 1 tick, at checks"), "{said}");
    assert_eq!(body(), "Again.\n\n- [ ] Zero\n- [x] One");
    // One step back, with the text.
    ok(&dir, &["--as", "auth/builder", "undo"]);
    assert_eq!(body(), "- [x] One\n- [ ] Two");

    let edit = ["--as", "auth/builder", "--json", "edit", &id, "--text", new];
    let said: Value = serde_json::from_str(&ok(&dir, &edit)).unwrap();
    assert_eq!(said["kept_ticks"], 1);
    assert_eq!(body(), "Again.\n\n- [ ] Zero\n- [x] One");
    assert!(!ok(&dir, &[&edit[..2], &edit[3..], &["--untick"]].concat()).contains("Kept"));
    assert_eq!(body(), new);

    // What you write yourself stays as you wrote it.
    ok(&dir, &["tick", &id, "2"]);
    assert!(!write_text(&dir, "you", &id, new, &[]).contains("Kept"));
    assert_eq!(body(), new);
    ok(&dir, &["tick", &id, "2"]);
    write_text(&dir, "auth/builder", &id, new, &["--untick"]);
    assert_eq!(body(), new);
}

#[test]
fn a_note_stays_at_its_check() {
    let dir = desk();
    let text = "Try it.\n\n- [x] It asks once\n- [ ] It ends";
    let id = add(&dir, "Sign-in", &["--text", text]);
    let shown = || serde_json::from_str::<Value>(&ok(&dir, &["--json", "show", &id])).unwrap();

    // Words that look like an option are words.
    let said = ok(
        &dir,
        &["note", &id, "2", "--says=It ends", "--", "- not", "--yet"],
    );
    assert_eq!(said, "Add a note at “It ends” in “Sign-in”\n");
    let one = format!("{text}\n  > **You:** - not --yet");
    assert_eq!(shown()["body"], one);
    let note = json!([{ "by": "you", "text": "- not --yet", "line": 4, "end": 5 }]);
    assert_eq!(shown()["checks"][1]["notes"], note);
    assert_eq!(shown()["checks"][0]["notes"], Value::Null);
    let all: Value =
        serde_json::from_str(&ok(&dir, &["--json", "--space", "auth", "list"])).unwrap();
    assert_eq!(all["spaces"][0]["tasks"][0]["checks"][1]["notes"], note);

    let said = ok(&dir, &["note", &id, "2", "It took", "a minute"]);
    assert_eq!(said, "Change the note at “It ends” in “Sign-in”\n");
    let two = format!("{text}\n  > **You:** It took a minute");
    assert_eq!(shown()["body"], two);
    ok(&dir, &["undo"]);
    assert_eq!(shown()["body"], one);
    ok(&dir, &["redo"]);

    // An agent has one of its own, and a new text from it keeps yours.
    let agent = ["--as", "auth/builder"];
    ok(
        &dir,
        &[&agent[..], &["note", &id, "2", "Faster now"]].concat(),
    );
    assert_eq!(shown()["checks"][1]["notes"][1]["by"], "auth/builder");
    let new = "Again.\n\n- [ ] It ends\n- [ ] It asks once";
    let said = write_text(&dir, "auth/builder", &id, new, &[]);
    assert!(
        said.contains("\nKept 1 tick and 1 note, at checks"),
        "{said}"
    );
    let kept = "Again.\n\n- [ ] It ends\n  > **You:** It took a minute\n- [x] It asks once";
    assert_eq!(shown()["body"], kept);
    let edit = [&agent[..], &["--json", "edit", &id, "--text", new]].concat();
    let said: Value = serde_json::from_str(&ok(&dir, &edit)).unwrap();
    assert_eq!(said["kept_notes"], 1);

    let said = ok(&dir, &["note", &id, "1"]);
    assert_eq!(said, "Remove the note at “It ends” in “Sign-in”\n");
    assert_eq!(
        shown()["body"],
        "Again.\n\n- [ ] It ends\n- [x] It asks once"
    );
    assert_eq!(ok(&dir, &["note", &id, "1"]), "Nothing to change\n");
    let gone = fails(&dir, &["note", &id, "1", "--says=Gone", "Oh"]);
    assert!(gone.contains("isn't in it any more"), "{gone}");
}

#[test]
fn a_text_can_come_with_the_title() {
    let dir = desk();
    let id = add(&dir, "One", &["--text", "Why\n\n- so\n"]);
    let body = || {
        let shown: Value = serde_json::from_str(&ok(&dir, &["--json", "show", &id])).unwrap();
        (shown["title"].clone(), shown["body"].clone())
    };
    assert_eq!(body(), ("One".into(), "Why\n\n- so".into()));
    ok(&dir, &["edit", &id, "Two"]);
    assert_eq!(body(), ("Two".into(), "Why\n\n- so".into()));
    ok(&dir, &["edit", &id, "--text=- a list", "--", "Three"]);
    assert_eq!(body(), ("Three".into(), "- a list".into()));
    ok(&dir, &["undo"]);
    assert_eq!(body(), ("Two".into(), "Why\n\n- so".into()));
    assert!(ok(&dir, &["edit", &id, "--text="]).contains("the text of"));
    assert_eq!(body(), ("Two".into(), Value::Null));
    fails(&dir, &["edit", &id]);
}

#[test]
fn text_from_anywhere_cannot_steer_the_terminal() {
    let dir = desk();
    let id = add(&dir, "Red\u{1b}[31m\nand \u{9b}2J gone", &[]);
    ok(&dir, &["assign", &id, "x\n- [x] Fake  ^zzz"]);
    ok(&dir, &["--as", "\u{1b}]0;title\u{7}", "start", &id]);
    let mut child = (command(&dir, &["body", &id])
        .stdin(Stdio::piped())
        .stdout(Stdio::null()))
    .spawn()
    .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all("one\r\u{1b}[2Ktwo\n\tthree\u{9b}\u{7f}".as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success());
    let seen = [list(&dir), ok(&dir, &["show", &id]), ok(&dir, &["history"])].concat();
    assert!(
        !seen
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t'),
        "{seen:?}"
    );
    assert_eq!(
        list(&dir).lines().count(),
        2,
        "nobody can add a line that isn't a task"
    );
    assert!(seen.contains("two\n\tthree"));

    let json = ok(&dir, &["--json", "show", &id]);
    assert!(!json.trim_end().chars().any(char::is_control), "{json:?}");
    let task: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        task["body"], "one\r\u{1b}[2Ktwo\n\tthree\u{9b}\u{7f}",
        "JSON loses nothing"
    );
}

#[test]
fn mistakes_say_what_to_do() {
    let dir = desk();
    let id = add(&dir, "Task", &[]);
    let under = add(&dir, "Under", &["--under", &id]);
    assert!(fails(&dir, &["list"]).contains("--space"));
    assert!(fails(&dir, &["--space", "atuh", "list"]).contains("no space called atuh"));
    assert!(fails(&dir, &["done", "zzz"]).contains("no task zzz"));
    assert!(fails(&dir, &["move", &id, "--under", &under]).contains("under itself"));
    assert!(fails(&dir, &["edit", &id, "  "]).contains("needs a title"));
    ok(&dir, &["spaces", "--add", "auth"]);
    assert!(fails(&dir, &["--space", "auth", "list"]).contains("2 spaces are called auth"));
    let out = raw(&dir, &["--json", "done", "zzz"]);
    let error: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(error["error"].as_str().unwrap().contains("no task zzz"));
}

#[test]
fn undo_is_only_your_own() {
    let dir = desk();
    let id = add(&dir, "Task", &[]);
    ok(&dir, &["--as", "auth/builder", "done", &id]);
    assert_eq!(ok(&dir, &["undo"]), "Undid: Add “Task”\n");
    assert_eq!(
        ok(&dir, &["--as", "auth/builder", "undo"]).lines().count(),
        2
    );
}

/// Several agents finish something at the same moment. Nobody's work is lost,
/// also when the very first thing they do is create the list.
#[test]
fn many_at_once() {
    let dir = TempDir::new().unwrap();
    let start: Vec<_> = (0..8)
        .map(|i| {
            command(&dir, &["spaces", "--add", &format!("space {i}")])
                .stdout(Stdio::null())
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in start {
        assert!(child.wait().unwrap().success());
    }
    std::thread::scope(|s| {
        for i in 0..8 {
            let dir = &dir;
            s.spawn(move || {
                for n in 0..15 {
                    ok(
                        dir,
                        &[
                            "--space",
                            &format!("space {i}"),
                            "--as",
                            &format!("agent {i}"),
                            "add",
                            &format!("{i}-{n}"),
                        ],
                    );
                }
            });
        }
    });
    let all = ok(&dir, &["list", "--all"]);
    assert_eq!(all.lines().filter(|l| l.starts_with("- [ ]")).count(), 120);
    let ids: std::collections::HashSet<_> = all.lines().filter_map(|l| l.split_once('^')).collect();
    assert_eq!(ids.len(), 120);
}

/// The panel knows Herdr's ids, an agent only its terminal. They have to end up
/// in the same list, whoever comes first.
#[cfg(unix)]
#[test]
fn the_panel_and_an_agent_share_one_list() {
    use std::os::unix::fs::PermissionsExt;
    let bin = TempDir::new().unwrap();
    let fake = bin.path().join("herdr-app");
    let ls = r#"{"spaces":[{"id":"sp2","name":"auth","tabs":[{"terminals":[{"terminal":"t2","app":"codex","name":"builder"}]}]}]}"#;
    std::fs::write(&fake, format!("#!/bin/sh\necho '{ls}'\n")).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let sync = r#"[{"id":"sp2","name":"auth","parent":"sp1"},{"id":"sp1","name":"tidewater","parent":""}]"#;

    for order in ["panel, agent", "agent, panel", "panel, agent, panel"] {
        let dir = TempDir::new().unwrap();
        for who in order.split(", ") {
            if who == "panel" {
                ok(&dir, &["spaces", "--sync", sync]);
                ok(
                    &dir,
                    &["--space", "sp2", "--as", "you", "add", "From the panel"],
                );
            } else {
                let path = format!(
                    "{}:{}",
                    bin.path().display(),
                    std::env::var("PATH").unwrap()
                );
                let mut c = command(&dir, &["add", "From the agent"]);
                let out = c
                    .env("PATH", path)
                    .env("HC_TERMINAL_ID", "t2")
                    .output()
                    .unwrap();
                assert!(out.status.success(), "{out:?}");
            }
        }
        let all: Value = serde_json::from_str(&ok(&dir, &["--json", "list", "--all"])).unwrap();
        let spaces = all["spaces"].as_array().unwrap();
        assert_eq!(spaces.len(), 2, "{order}");
        let (auth, top) = (&spaces[0], &spaces[1]);
        assert_eq!(
            (&auth["name"], &top["name"]),
            (&"auth".into(), &"tidewater".into())
        );
        assert_eq!(
            auth["parent"], top["id"],
            "{order}: an agent doesn't move the space"
        );
        let tasks = auth["tasks"].as_array().unwrap();
        assert_eq!(tasks.len(), order.split(", ").count());
        assert!(tasks.iter().any(|t| t["created_by"] == "auth/builder"));
    }
}

#[test]
fn a_change_can_return_the_list() {
    let dir = desk();
    let id = add(&dir, "Task", &[]);
    let json = |args: &[&str]| -> Value {
        serde_json::from_str(&ok(&dir, &[&["--json", "--with-list"], args].concat())).unwrap()
    };
    let done = json(&["done", &id]);
    assert_eq!(done["label"], "Finish “Task”");
    assert_eq!(done["spaces"][0]["tasks"][0]["status"], "done");
    let undone = json(&["undo"]);
    assert_eq!(undone["ids"][0], id.as_str());
    assert_eq!(undone["spaces"][0]["tasks"][0]["status"], "todo");
}

/// The titles of what is marked as new.
fn new_ones(dir: &TempDir) -> Vec<String> {
    fn walk(tasks: &Value, out: &mut Vec<String>) {
        for task in tasks.as_array().unwrap() {
            if !task["new"].is_null() {
                out.push(task["title"].as_str().unwrap().to_string());
            }
            walk(&task["kids"], out);
        }
    }
    let all: Value = serde_json::from_str(&ok(dir, &["--json", "list", "--all"])).unwrap();
    let mut out = Vec::new();
    for space in all["spaces"].as_array().unwrap() {
        walk(&space["tasks"], &mut out);
    }
    out.sort();
    out
}

#[test]
fn what_agents_add_is_new_until_you_have_seen_it() {
    let dir = desk();
    let mine = add(&dir, "Mine", &[]);
    let theirs = add(&dir, "Theirs", &["--as", "auth/builder"]);
    let other = add(&dir, "Also theirs", &["--as", "auth/builder"]);
    assert_eq!(new_ones(&dir), ["Also theirs", "Theirs"]);
    let all: Value = serde_json::from_str(&ok(&dir, &["--json", "list", "--all"])).unwrap();
    let mark = &all["spaces"][0]["tasks"][1]["new"];
    assert_eq!(mark["by"], "auth/builder");
    assert!(mark["at"].is_i64());

    // A question on a task that was there already is new too.
    let asking = ["--as", "auth/builder", "ask", "--task", &mine];
    ok(&dir, &[&asking[..], &["--option", "A day"]].concat());
    assert_eq!(new_ones(&dir), ["Also theirs", "Mine", "Theirs"]);
    // Taken back, it isn't there to be new.
    ok(&dir, &["--as", "auth/builder", "undo"]);
    assert_eq!(new_ones(&dir), ["Also theirs", "Theirs"]);

    // Only you say what you have seen.
    let refused = fails(&dir, &["--as", "auth/builder", "seen", &theirs]);
    assert!(refused.contains("only the person"), "{refused}");
    let seen = |args: &[&str]| -> Vec<Value> {
        let out = ok(&dir, &[&["--json", "seen"], args].concat());
        let out: Value = serde_json::from_str(&out).unwrap();
        out["ids"].as_array().unwrap().clone()
    };
    assert_eq!(seen(&[&theirs, "zzz"]), [theirs.as_str()]);
    assert!(seen(&[&theirs]).is_empty());
    assert_eq!(new_ones(&dir), ["Also theirs"]);
    assert_eq!(seen(&["--all"]), [other.as_str()]);
    assert!(new_ones(&dir).is_empty());
    assert_eq!(seen(&["--back", &other]), [other.as_str()]);
    assert_eq!(new_ones(&dir), ["Also theirs"]);
    // What you change you have seen.
    ok(&dir, &["start", &other]);
    assert!(new_ones(&dir).is_empty());
}

#[test]
fn undoing_a_run_brings_the_marks_back() {
    let dir = desk();
    let a = add(&dir, "A", &["--as", "auth/builder"]);
    let b = add(&dir, "B", &["--as", "auth/builder"]);
    ok(&dir, &["seen", &a]);
    ok(&dir, &["done", &b]);
    // One change taken back is meant: what you saw stays seen.
    ok(&dir, &["undo"]);
    assert!(new_ones(&dir).is_empty());
    ok(&dir, &["redo"]);
    ok(&dir, &["--json", "--with-list", "undo", "--run"]);
    assert_eq!(new_ones(&dir), ["A", "B"]);
}

#[test]
fn a_task_can_be_added_between_others() {
    let dir = desk();
    let first = add(&dir, "First", &[]);
    let last = add(&dir, "Last", &[]);
    let kid = add(&dir, "Kid", &["--under", &first]);
    ok(&dir, &["add", "Second", "--after", &first]);
    ok(&dir, &["add", "Third", "--before", &last]);
    ok(&dir, &["done", &first]);
    ok(&dir, &["add", "Elder kid", "--before", &kid]);
    let all: Value = serde_json::from_str(&ok(&dir, &["--json", "list", "--all"])).unwrap();
    let tasks = all["spaces"][0]["tasks"].as_array().unwrap();
    let titles = |tasks: &[Value]| -> Vec<String> {
        (tasks
            .iter()
            .map(|t| t["title"].as_str().unwrap().to_string()))
        .collect()
    };
    assert_eq!(titles(tasks), ["First", "Second", "Third", "Last"]);
    assert_eq!(
        titles(tasks[0]["kids"].as_array().unwrap()),
        ["Elder kid", "Kid"]
    );
    assert_eq!(
        tasks[0]["status"], "todo",
        "something is left to do under it"
    );
    // One step to undo, not two.
    ok(&dir, &["undo"]);
    assert!(!list(&dir).contains("Elder kid"));
}

// ---- the plan

/// Git without the settings of whoever runs the tests.
fn git(dir: &std::path::Path, args: &[&str]) {
    let mut git = Command::new("git");
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            git.env_remove(name);
        }
    }
    let out = (git.arg("-C").arg(dir))
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn write_plan(dir: &std::path::Path, text: &str) {
    std::fs::create_dir_all(dir.join("docs")).unwrap();
    std::fs::write(dir.join("docs/plan.md"), text).unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", "Plan"]);
}

const PLAN: &str = "# Notes app, 2.0

## Sign-in

- [x] S1.1 (P1) **Issue tokens on sign-in.** They last an hour.
- [ ] S1.2 (P1, server) **Rotate tokens on refresh.** Needs S1.1. Keep the old one for a moment.
  - [x] Pick a format
  - [ ] Log the refused ones

## Later

- [x] Rename the menu
";

fn repo(branch: &str) -> TempDir {
    let repo = TempDir::new().unwrap();
    git(repo.path(), &["init", "-q", "-b", branch]);
    write_plan(repo.path(), PLAN);
    repo
}

fn plan(repo: &std::path::Path, more: &[&str]) -> Value {
    let args = [&["--json", "plan", "--repo", repo.to_str().unwrap()], more].concat();
    serde_json::from_str(&ok(&desk(), &args)).unwrap()
}

#[test]
fn the_plan_as_an_agent_reads_it() {
    let (dir, repo) = (desk(), repo("main"));
    let at = repo.path().to_str().unwrap();
    assert_eq!(
        ok(&dir, &["plan", "--repo", at]),
        "docs/plan.md on main: 2 open, 3 finished

# Sign-in
- [ ] Rotate tokens on refresh  …  (P1, server)  needs S1.1  ^S1.2
  - [ ] Log the refused ones  ^log-the-refused-ones
"
    );
    assert!(ok(&dir, &["plan", "--all", "--repo", at]).contains("# Later\n- [x] Rename the menu"));
    assert_eq!(
        ok(&dir, &["plan", "S1.2", "--repo", at]),
        "- [ ] Rotate tokens on refresh  …  (P1, server)  needs S1.1  ^S1.2

Needs S1.1. Keep the old one for a moment.
- [x] Pick a format  ^pick-a-format
- [ ] Log the refused ones  ^log-the-refused-ones
"
    );
    assert!(fails(&dir, &["plan", "S9.9", "--repo", at]).contains("no row S9.9 in the plan"));
    assert!(
        fails(&dir, &["plan", "--repo", dir.path().to_str().unwrap()]).contains("no plan here")
    );
}

#[test]
fn the_plan_is_the_one_on_the_main_branch() {
    for branch in ["main", "master", "trunk"] {
        let repo = repo(branch);
        assert_eq!(plan(repo.path(), &[])["branch"], branch);
    }
    let first = repo("main");
    let id = plan(first.path(), &[])["id"].clone();

    // Neither another branch nor what isn't committed counts.
    git(first.path(), &["switch", "-q", "-c", "draft"]);
    write_plan(first.path(), "- [ ] Only a draft\n");
    std::fs::write(first.path().join("docs/plan.md"), "gone").unwrap();
    assert_eq!(plan(first.path(), &[])["id"], id);
    git(first.path(), &["switch", "-q", "-f", "--detach", "draft"]);
    assert_eq!(plan(first.path(), &[])["id"], id);

    // A bare repository with its worktrees beside it.
    let home = TempDir::new().unwrap();
    let bare = home.path().join(".git");
    let from = first.path().to_str().unwrap();
    git(
        home.path(),
        &["clone", "-q", "--bare", from, bare.to_str().unwrap()],
    );
    git(home.path(), &["worktree", "add", "-q", "draft", "draft"]);
    assert_eq!(plan(home.path(), &[])["id"], id);
    assert_eq!(plan(&home.path().join("draft"), &[])["id"], id);
}

#[test]
fn a_fetched_plan_counts_before_it_is_pulled() {
    let origin = repo("main");
    let home = TempDir::new().unwrap();
    let clone = home.path().join("clone");
    let (from, to) = (origin.path().to_str().unwrap(), clone.to_str().unwrap());
    git(home.path(), &["clone", "-q", from, to]);
    let first = plan(&clone, &[])["id"].clone();

    write_plan(origin.path(), "- [ ] Newer\n");
    assert_eq!(plan(&clone, &[])["id"], first);
    git(&clone, &["fetch", "-q"]);
    let newer = plan(&clone, &[])["id"].clone();
    assert_ne!(newer, first);

    // Changed here too, and not pushed: what is here counts.
    write_plan(&clone, "- [ ] Mine\n");
    assert_eq!(plan(&clone, &[])["groups"][0]["rows"][0]["title"], "Mine");
}

#[test]
fn the_panel_asks_for_the_plan_only_once() {
    let (dir, repo) = (desk(), repo("main"));
    let all = plan(repo.path(), &[]);
    assert_eq!(all["file"], "docs/plan.md");
    assert_eq!(all["groups"][0]["rows"][1]["kids"][0]["done"], true);
    assert!(!all.to_string().contains("They last an hour.\\n"));
    let again = plan(repo.path(), &["--have", all["id"].as_str().unwrap()]);
    assert_eq!(
        (&again["same"], &again["groups"]),
        (&Value::Bool(true), &Value::Null)
    );

    // The first of several folders that has one, and none is no error.
    let (none, at) = (dir.path().to_str().unwrap(), repo.path().to_str().unwrap());
    let args = [
        "--json", "plan", "--repo", "/nowhere", "--repo", none, "--repo", at,
    ];
    let found: Value = serde_json::from_str(&ok(&dir, &args)).unwrap();
    assert_eq!(found["id"], all["id"]);
    assert_eq!(ok(&dir, &args[..6]), "{\"id\":null}\n");

    // An agent in the repository needn't say which one, in either form.
    for args in [&["plan"][..], &["--json", "plan"], &["plan", "S1.2"]] {
        let out = command(&dir, args)
            .current_dir(repo.path())
            .output()
            .unwrap();
        let out = String::from_utf8(out.stdout).unwrap();
        assert!(out.contains("Rotate tokens on refresh"), "{args:?}: {out}");
    }

    let head = plan(repo.path(), &["#sign-in"]);
    assert_eq!(
        (&head["title"], &head["text"]),
        (&"Sign-in".into(), &"".into())
    );
    let row = plan(repo.path(), &["S1.2"]);
    assert_eq!(row["text"], "Needs S1.1. Keep the old one for a moment.");
    assert_eq!(row["group"], "Sign-in");
}

#[test]
fn a_row_becomes_one_task() {
    let (dir, repo) = (desk(), repo("main"));
    let at = repo.path().to_str().unwrap();
    let take = |more: &[&'static str]| [&["--space", "auth", "add", "--repo", at], more].concat();
    let made = ok(&dir, &take(&["--plan", "S1.2"]));
    assert!(
        made.starts_with("- [ ] Rotate tokens on refresh  plan:S1.2  ^"),
        "{made}"
    );
    let id = made.trim().rsplit('^').next().unwrap();
    assert!(fails(&dir, &take(&["--plan", "S1.2"])).contains(&format!(
        "is a task already: “Rotate tokens on refresh”, ^{id}"
    )));
    assert!(fails(&dir, &take(&["--plan", "S1.9"])).contains("no row S1.9"));
    assert_eq!(list(&dir).lines().count(), 2, "nothing was added");

    ok(
        &dir,
        &take(&["--plan", "rename-the-menu", "Call it Settings"]),
    );
    assert!(list(&dir).contains("Call it Settings  plan:rename-the-menu"));
    assert!(ok(&dir, &["history"]).contains("Add “Call it Settings” from the plan"));
    ok(&dir, &["undo", "--run"]);
    assert_eq!(list(&dir), "# auth\n");
    ok(&dir, &take(&["--plan", "S1.2"]));
}

// ---- decisions

/// Stands in for Herdr: a space with an agent in t2 and a shell in t3. What is
/// sent to a terminal ends up in a file.
#[cfg(unix)]
struct Herdr {
    bin: TempDir,
    dir: TempDir,
}

/// What is still waiting to send something would find the real programs once
/// the stand-ins are gone.
#[cfg(unix)]
impl Drop for Herdr {
    fn drop(&mut self) {
        let mut stop = Command::new("pkill");
        stop.arg("-f").arg(self.dir.path()).output().unwrap();
    }
}

#[cfg(unix)]
impl Herdr {
    fn new() -> Self {
        let it = Self {
            bin: TempDir::new().unwrap(),
            dir: TempDir::new().unwrap(),
        };
        it.agent(r#""codex""#);
        it.program(
            "hc",
            r#"echo "$HC_TERMINAL_ID|$*" >> "$(dirname "$0")/sent""#,
        );
        it
    }

    fn program(&self, name: &str, script: &str) {
        use std::os::unix::fs::PermissionsExt;
        // Never half written, as it may be running at this moment.
        let (new, path) = (self.bin.path().join("new"), self.bin.path().join(name));
        std::fs::write(&new, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::rename(new, path).unwrap();
    }

    fn agent(&self, app: &str) {
        let ls = format!(
            r#"{{"spaces":[{{"id":"sp2","name":"auth","tabs":[{{"terminals":[
                {{"terminal":"t2","app":{app},"name":"builder"}},
                {{"terminal":"t3","app":null,"name":null}}]}}]}}]}}"#
        );
        self.program("herdr-app", &format!("cat <<'LS'\n{ls}\nLS"));
    }

    fn command(&self, terminal: Option<&str>, args: &[&str]) -> Command {
        let mut c = command(&self.dir, args);
        let path = std::env::var("PATH").unwrap();
        c.env("PATH", format!("{}:{path}", self.bin.path().display()));
        if let Some(terminal) = terminal {
            c.env("HC_TERMINAL_ID", terminal);
        }
        c
    }

    fn run(&self, terminal: Option<&str>, args: &[&str]) -> String {
        let out = self.command(terminal, args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn you(&self, args: &[&str]) -> String {
        self.run(None, &[&["--as", "you", "--space", "auth"], args].concat())
    }

    fn sent(&self) -> String {
        std::fs::read_to_string(self.bin.path().join("sent")).unwrap_or_default()
    }

    /// Whether the asker of the first question knows.
    fn told(&self) -> Value {
        let all: Value = serde_json::from_str(&self.you(&["--json", "list"])).unwrap();
        all["spaces"][0]["tasks"][0]["told"].clone()
    }

    fn until(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let start = std::time::Instant::now();
        while !done(self) {
            assert!(start.elapsed().as_secs() < 40, "{what}: {}", self.sent());
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}

#[cfg(unix)]
const ASK: [&str; 8] = [
    "ask",
    "How long?",
    "--option",
    "A week: simple",
    "--option",
    "A day",
    "--recommend",
    "2",
];

#[cfg(unix)]
#[test]
fn an_answer_goes_to_the_agent_that_asked() {
    let herdr = Herdr::new();
    let asked = herdr.run(Some("t2"), &ASK);
    assert!(asked.starts_with("- [?] #1 How long?  ^"), "{asked}");
    assert!(asked.contains("typed into this terminal"), "{asked}");
    assert_eq!(herdr.told(), Value::Null);

    // Sent by whoever comes along, but not in that one's name.
    herdr.run(Some("t3"), &["--as", "you", "answer", "1", "--option", "2"]);
    herdr.until("an answer", |h| !h.sent().is_empty());
    herdr.until("told", |h| h.told() == "told");
    herdr.you(&["undo"]);
    herdr.until("taken back", |h| h.sent().lines().count() > 1);
    let sent = herdr.sent();
    let id = &asked.split_once('^').unwrap().1[..3];
    assert_eq!(
        sent.lines().collect::<Vec<_>>(),
        [
            format!(
                "|send -- t2 <herdbook task=\"{id}\">Answer to #1 “How long?”: A day</herdbook>"
            ),
            format!(
                "|send -- t2 <herdbook task=\"{id}\">The answer to #1 “How long?” was taken back. Wait for a new one.</herdbook>"
            ),
        ]
    );
}

/// An answer typed into a shell would run as a command.
#[cfg(unix)]
#[test]
fn nothing_is_typed_where_no_agent_is() {
    let herdr = Herdr::new();
    herdr.run(Some("t2"), &ASK);
    herdr.agent("null");
    herdr.you(&["answer", "1", "$(reboot)"]);
    herdr.until("missed", |h| h.told() == "missed");
    assert_eq!(herdr.sent(), "");
    // Asked from a shell, or from nowhere: there is nobody to type to.
    let asked = herdr.run(Some("t3"), &["--as", "auth/script", "ask", "And this?"]);
    assert!(asked.contains("`herdbook wait 2`"), "{asked}");
}

#[cfg(unix)]
#[test]
fn an_agent_that_is_busy_hears_it_later() {
    let herdr = Herdr::new();
    let asked = herdr.run(Some("t2"), &ASK);
    let id = &asked.split_once('^').unwrap().1[..3];
    herdr.program("hc", "exit 9");
    herdr.you(&["answer", "1", "Two weeks"]);
    herdr.until("later", |h| h.told() == "later");
    herdr.program("hc", r#"echo "$*" >> "$(dirname "$0")/sent""#);
    herdr.until("told", |h| h.told() == "told");
    assert_eq!(
        herdr.sent(),
        format!(
            "send -- t2 <herdbook task=\"{id}\">Answer to #1 “How long?”: Two weeks</herdbook>\n"
        )
    );
}

#[cfg(unix)]
#[test]
fn an_agent_can_wait_for_the_answer() {
    let herdr = Herdr::new();
    herdr.run(Some("t2"), &ASK);
    let none = (herdr.command(Some("t2"), &["wait", "1", "--timeout", "0"]))
        .output()
        .unwrap();
    assert_eq!((none.status.code(), none.stdout), (Some(2), Vec::new()));

    let waiting = (herdr.command(Some("t2"), &["wait", "#1", "--timeout", "60"]))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // It has to be listening, or the answer is typed instead.
    let ear = herdr.dir.path().join("herdbook");
    herdr.until("listening", |_| {
        (std::fs::read_dir(&ear).into_iter().flatten().flatten())
            .any(|f| f.file_name().to_string_lossy().starts_with("wait-"))
    });
    herdr.you(&["answer", "1", "-o", "1", "for now"]);
    let out = waiting.wait_with_output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text, "Answer to #1 “How long?”: A week\nNote: for now\n");
    assert_eq!(herdr.told(), "told");
    let json = herdr.run(Some("t2"), &["--json", "wait", "1"]);
    let json: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["state"], "answered");
    assert_eq!(json["answer"]["option"], 0);
    assert_eq!(json["text"], text.trim_end());
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert_eq!(herdr.sent(), "", "it has it already");
    let left = std::fs::read_dir(&ear).unwrap().flatten();
    // The backups and what the copy as Markdown keeps are there to stay.
    let stays = ["backups", "markdown.json", "markdown.lock"];
    let left = left.filter(|f| !stays.iter().any(|name| f.file_name() == *name));
    assert_eq!(left.count(), 0, "nothing stays behind");
}

// ---- waiting for several

/// Three questions of the agent in t2: #1, #2 and #3, by their ids.
#[cfg(unix)]
fn three(herdr: &Herdr) -> [String; 3] {
    ["How long?", "Which route?", "Rename it?"].map(|title| {
        let asked = herdr.run(Some("t2"), &["--json", "ask", title]);
        let asked: Value = serde_json::from_str(&asked).unwrap();
        asked["id"].as_str().unwrap().to_string()
    })
}

#[cfg(unix)]
impl Herdr {
    /// The questions that somebody is waiting for, in order.
    fn ears(&self) -> Vec<String> {
        let files = std::fs::read_dir(self.dir.path().join("herdbook"));
        let mut all: Vec<_> = (files.into_iter().flatten().flatten())
            .filter_map(|f| {
                let name = f.file_name().into_string().ok()?;
                Some(
                    name.strip_prefix("wait-")?
                        .strip_suffix(".lock")?
                        .to_string(),
                )
            })
            .collect();
        all.sort();
        all
    }

    /// Starts to wait in t2, and comes back once it listens for all of these.
    fn listening(&self, args: &[&str], to: &[&String]) -> std::process::Child {
        let args = [args, &["--timeout", "60"]].concat();
        let child = (self.command(Some("t2"), &args))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        self.until("listening", |h| {
            let ears = h.ears();
            to.iter().all(|id| ears.contains(id))
        });
        child
    }

    /// What the askers of the questions know, in the order they were asked.
    fn all_told(&self) -> Vec<Value> {
        let all: Value = serde_json::from_str(&self.you(&["--json", "list"])).unwrap();
        let tasks = all["spaces"][0]["tasks"].as_array().unwrap();
        tasks.iter().map(|t| t["told"].clone()).collect()
    }
}

#[cfg(unix)]
fn ended(waiting: std::process::Child) -> String {
    let out = waiting.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[cfg(unix)]
#[test]
fn several_questions_are_waited_for_at_once() {
    let herdr = Herdr::new();
    let [a, b, c] = three(&herdr);

    let waiting = herdr.listening(&["wait", "1", "#2", &c], &[&a, &b, &c]);
    herdr.you(&["answer", "2", "the old one"]);
    assert_eq!(
        ended(waiting),
        format!(
            "Answer to #2 “Which route?”: the old one\n\nStill open: #1, #3. `herdbook wait {a} {c}` waits for them.\n"
        )
    );
    assert!(
        herdr.ears().is_empty(),
        "the others are no longer waited for"
    );
    assert_eq!(herdr.all_told(), [Value::Null, "told".into(), Value::Null]);

    // The command it named waits for the rest, and so on.
    let waiting = herdr.listening(&["--json", "wait", &a, &c], &[&a, &c]);
    herdr.you(&["answer", "3", "yes"]);
    let json: Value = serde_json::from_str(&ended(waiting)).unwrap();
    assert_eq!(
        json,
        json!({
            "ended": [{
                "id": c, "num": 3, "state": "answered",
                "answer": { "option": null, "choice": null, "text": "yes", "by": "you" },
                "text": "Answer to #3 “Rename it?”: yes",
            }],
            "open": [{ "id": a, "num": 1 }],
        })
    );

    let waiting = herdr.listening(&["wait", &a], &[&a]);
    herdr.you(&["answer", "1", "a day"]);
    assert_eq!(ended(waiting), "Answer to #1 “How long?”: a day\n");
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert_eq!(herdr.sent(), "", "it has all three, and nothing is typed");
}

/// Two answers can come while nobody looks. Both are taken at once, or one
/// would be typed and then given again by the next wait.
#[cfg(unix)]
#[test]
fn all_that_have_ended_are_given_together_and_once() {
    let herdr = Herdr::new();
    let [a, b, c] = three(&herdr);
    // Nobody is there to hear it, so it stays to be taken.
    herdr.agent("null");
    herdr.you(&["answer", "1", "a day"]);
    herdr.you(&["answer", "2", "the old one"]);
    herdr.until("missed", |h| h.all_told()[..2] == ["missed", "missed"]);
    herdr.agent(r#""codex""#);

    let first = herdr.run(Some("t2"), &["wait", "1", "2", "3"]);
    assert_eq!(
        first,
        format!(
            "Answer to #1 “How long?”: a day\n\nAnswer to #2 “Which route?”: the old one\n\nStill open: #3. `herdbook wait {c}` waits for it.\n"
        ),
        "what was never heard is new"
    );
    assert_eq!(
        herdr.all_told(),
        ["told".into(), "told".into(), Value::Null]
    );

    // Asked for again, they end it at once and aren't passed off as new.
    let again = herdr.run(Some("t2"), &["wait", "1", "2", "3"]);
    assert_eq!(
        again.matches("You had this one already:\n").count(),
        2,
        "{again}"
    );
    let json = herdr.run(Some("t2"), &["--json", "wait", &a, &b]);
    let json: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["ended"][0]["again"], true);
    assert_eq!(json["ended"][1]["again"], true);
    assert_eq!(json["open"], json!([]));

    // Another agent hasn't been told anything by the asker being told.
    let other = herdr.run(
        Some("t2"),
        &["--as", "auth/other", "--json", "wait", "1", "2"],
    );
    let other: Value = serde_json::from_str(&other).unwrap();
    assert_eq!(other["ended"][0].get("again"), None);
    assert_eq!(herdr.sent(), "");
}

/// Whatever the timing, each answer is given once: by a wait or in the
/// terminal, and never by both as new.
#[cfg(unix)]
#[test]
fn answers_close_together_are_each_given_once() {
    let herdr = Herdr::new();
    let ids = three(&herdr);
    let waiting = herdr.listening(
        &["--json", "wait", "1", "2", "3"],
        &ids.iter().collect::<Vec<_>>(),
    );
    let answering: Vec<_> = (["1", "2", "3"].iter())
        .map(|n| {
            (herdr.command(
                None,
                &["--as", "you", "--space", "auth", "answer", n, "yes"],
            ))
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
        })
        .collect();
    for mut child in answering {
        assert!(child.wait().unwrap().success());
    }

    let mut heard: Vec<String> = Vec::new();
    let mut said = ended(waiting);
    loop {
        let json: Value = serde_json::from_str(&said).unwrap();
        for one in json["ended"].as_array().unwrap() {
            if one.get("again").is_none() {
                heard.push(one["id"].as_str().unwrap().to_string());
            }
        }
        let open: Vec<_> = (json["open"].as_array().unwrap().iter())
            .filter(|o| o.get("coming").is_none())
            .map(|o| o["id"].as_str().unwrap().to_string())
            .collect();
        match &open[..] {
            [] => break,
            // It may have been typed since, as nobody waited. Asked for alone it
            // would be given again without a word about that, so ask for all.
            [_] => {
                said = herdr.run(Some("t2"), &["--json", "wait", "1", "2", "3"]);
            }
            many => {
                let args: Vec<_> = many.iter().map(String::as_str).collect();
                let args = [&["--json", "wait"], &args[..], &["--timeout", "60"]].concat();
                said = herdr.run(Some("t2"), &args);
            }
        }
    }
    herdr.until("all heard", |h| h.all_told() == ["told", "told", "told"]);
    for (i, id) in ids.iter().enumerate() {
        let waited = heard.iter().filter(|h| *h == id).count();
        let typed = herdr
            .sent()
            .matches(&format!("Answer to #{} ", i + 1))
            .count();
        assert_eq!(waited + typed, 1, "#{}: {heard:?} {}", i + 1, herdr.sent());
    }
}

#[cfg(unix)]
#[test]
fn what_ends_without_an_answer_ends_the_wait_too() {
    let herdr = Herdr::new();
    let [a, b, c] = three(&herdr);
    let waiting = herdr.listening(&["wait", "1", "2", "3"], &[&a, &b, &c]);
    herdr.you(&["status", &b, "dropped"]);
    assert_eq!(
        ended(waiting),
        format!(
            "#2 “Which route?” was closed without an answer.\n\nStill open: #1, #3. `herdbook wait {a} {c}` waits for them.\n"
        )
    );

    let waiting = herdr.listening(&["wait", &a, &c], &[&a, &c]);
    herdr.you(&["remove", &a]);
    assert_eq!(
        ended(waiting),
        format!(
            "#1 “How long?” was deleted without an answer.\n\nStill open: #3. `herdbook wait {c}` waits for it.\n"
        ),
        "it has its number, although it is gone"
    );

    // Gone before the wait began: the id still says what became of it.
    let json = herdr.run(Some("t2"), &["--json", "wait", &a, &c]);
    let json: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(json["ended"][0]["state"], "gone");
    assert_eq!(json["ended"][0]["num"], Value::Null);
    assert_eq!(json["ended"][0]["again"], true, "it was told so above");
    let text = herdr.run(Some("t2"), &["wait", &a, &c]);
    assert!(text.starts_with("You had this one already:\n#1 "), "{text}");

    // An answer taken back before anybody looked: nothing has ended.
    herdr.agent("null");
    herdr.you(&["answer", "3", "yes"]);
    herdr.you(&["undo"]);
    herdr.agent(r#""codex""#);
    let none = (herdr.command(Some("t2"), &["wait", "3", "3", &c, "--timeout", "0"]))
        .output()
        .unwrap();
    assert_eq!((none.status.code(), none.stdout), (Some(2), Vec::new()));
}

/// An agent must learn of a mistyped id at once, and without losing an answer.
#[cfg(unix)]
#[test]
fn a_question_that_is_not_there_ends_it_and_takes_nothing() {
    let herdr = Herdr::new();
    let [a, ..] = three(&herdr);
    let task = herdr.you(&["--json", "add", "No question"]);
    let task: Value = serde_json::from_str(&task).unwrap();
    let task = task["id"].as_str().unwrap();
    herdr.agent("null");
    herdr.you(&["answer", "1", "a day"]);
    herdr.until("missed", |h| h.all_told()[0] == "missed");
    herdr.agent(r#""codex""#);

    for (other, said) in [
        ("zzz", "no task zzz"),
        ("99", "no question #99 in this project"),
        (task, &format!("no task {task}")),
    ] {
        let out = (herdr.command(Some("t2"), &["wait", "1", other, "--timeout", "60"]))
            .output()
            .unwrap();
        let error = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(1), "{other}: {error}");
        assert!(out.stdout.is_empty() && error.contains(said), "{error}");
        assert_eq!(herdr.all_told()[0], "missed", "it is still to be heard");
        assert!(herdr.ears().is_empty());
    }

    // The same question twice is one question, by number or by id.
    for twice in [["1", "1"], ["1", &a]] {
        let out = herdr.run(Some("t2"), &["wait", twice[0], twice[1]]);
        assert_eq!(out, "Answer to #1 “How long?”: a day\n", "{twice:?}");
    }
}

#[cfg(unix)]
#[test]
fn several_waits_share_their_questions() {
    let herdr = Herdr::new();
    let [a, b, _] = three(&herdr);

    let one = herdr.listening(&["wait", "1"], &[&a]);
    let both = herdr.listening(&["wait", "1", "2"], &[&a, &b]);
    herdr.you(&["answer", "2", "the old one"]);
    assert!(ended(both).starts_with("Answer to #2 "));
    // The one that is left still listens, or #1 would be typed as well.
    let ear = herdr.dir.path().join(format!("herdbook/wait-{a}.lock"));
    let held = std::fs::File::open(ear).unwrap().try_lock();
    assert!(
        matches!(held, Err(std::fs::TryLockError::WouldBlock)),
        "{held:?}"
    );
    herdr.you(&["answer", "1", "a day"]);
    assert_eq!(ended(one), "Answer to #1 “How long?”: a day\n");
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert_eq!(herdr.sent(), "");
    assert!(herdr.ears().is_empty(), "nothing stays behind");

    // Only for one's own questions: who asked hears the others as ever.
    let other = herdr.run(
        Some("t2"),
        &["--as", "auth/other", "--json", "ask", "Theirs?"],
    );
    let other: Value = serde_json::from_str(&other).unwrap();
    let other = other["id"].as_str().unwrap().to_string();
    let mut waiting = herdr.listening(&["wait", "3", &other], &[]);
    herdr.until("listening", |h| !h.ears().is_empty());
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(herdr.ears().len(), 1, "{:?}", herdr.ears());
    waiting.kill().unwrap();
    waiting.wait().unwrap();
}

#[test]
fn asking_and_answering() {
    let dir = desk();
    let run = |args: &[&str]| {
        ok(
            &dir,
            &[&["--space", "auth", "--as", "auth/builder"], args].concat(),
        )
    };
    let notes = dir.path().join("notes.md");
    std::fs::write(&notes, "Tokens **expire**.\n").unwrap();
    let file = notes.to_str().unwrap();
    let mut ask = vec!["ask", "How long?", "--file", file, "--assume", "1"];
    ask.extend(["-o", "A week: simple: no refresh", "-o", "A day"]);
    let asked = run(&ask);
    assert!(asked.contains("- [~] #1 How long?"), "{asked}");
    assert!(asked.contains("Go on with “A week”"), "{asked}");
    let shown = run(&["show", "1"]);
    assert!(
        shown.ends_with(
            "Tokens **expire**.\n\n1. A week (went on with this)\n   simple: no refresh\n2. A day\n"
        ),
        "{shown}"
    );

    // Two lines of options, but only one question.
    let id = asked.lines().next().unwrap().split_once('^').unwrap().1;
    run(&[
        "ask", "--task", id, "-o", "An hour", "-o", "A day", "-o", "A week",
    ]);
    let shown = run(&["show", "#1"]);
    assert!(shown.starts_with("- [?] #1 How long?"), "{shown}");
    assert!(shown.contains("3. A week"), "{shown}");
    assert!(shown.contains("**expire**"), "the text stays: {shown}");

    let no = |args: &[&str], why: &str| {
        let out = fails(&dir, &[&["--space", "auth"], args].concat());
        assert!(out.contains(why), "{args:?}: {out}");
    };
    no(&["answer", "1", "-o", "4"], "only 1 to 3");
    no(&["answer", "1", "-o", "0"], "0 is not in");
    no(&["answer", "1"], "required");
    no(&["answer", "1", " "], "choose an option");
    no(&["done", "1"], "is a question");
    no(&["answer", "7", "x"], "no question #7");
    no(&["ask", "What?", "--recommend", "1"], "no options");
    no(&["ask", "What?", "--option", " : why"], "needs a title");
    no(&["ask", "What?", "-o", "A: b", "-o", "A"], "two options");
    no(&["ask"], "required");
    run(&["answer", "1", "None", "of", "these"]);
    let all = run(&["list", "--all"]);
    assert!(all.contains("- [x] #1 How long?  → None of these"), "{all}");
    no(&["answer", "1", "x"], "has an answer: “None of these”");
    no(&["ask", "--task", id, "-o", "A"], "has an answer");
    run(&["reopen", "1"]);
    assert!(run(&["list"]).contains("- [?] #1 How long?"));
}

#[test]
fn picking_several() {
    let dir = desk();
    let run = |args: &[&str]| ok(&dir, &[&["--space", "auth"], args].concat());
    let no = |args: &[&str], why: &str| {
        let out = fails(&dir, &[&["--space", "auth"], args].concat());
        assert!(out.contains(why), "{args:?}: {out}");
    };
    let ask = |more: &[&str]| {
        let options = ["-o", "Retry, twice: a", "-o", "Say why", "-o", "Nothing"];
        run(&[&["ask", "What next?"], &options[..], more].concat())
    };
    ask(&["--many", "--recommend", "1,3"]);
    let shown = run(&["show", "1"]);
    assert!(
        shown.ends_with(
            "\nAny number can be picked:\n\n1. [ ] Retry, twice (recommended)\n   a\n\
             2. [ ] Say why\n3. [ ] Nothing (recommended)\n"
        ),
        "{shown}"
    );
    no(&["answer", "1", "-o", "1,4"], "only 1 to 3");
    no(&["answer", "1", "-o", "1", "--none"], "cannot be used");
    run(&["answer", "1", "-o", "3,1", "-o", "1", "Soon"]);
    let shown = run(&["show", "1"]);
    assert!(
        shown.contains("2. [ ] Say why\n3. [x] Nothing (recommended)"),
        "{shown}"
    );
    assert!(
        shown.ends_with("Answer from you: Retry, twice, Nothing\nNote: Soon\n"),
        "{shown}"
    );
    assert_eq!(
        run(&["wait", "1"]),
        "Answer to #1 “What next?”: 2 picked\n1. Retry, twice\n3. Nothing\nNote: Soon\n"
    );
    let json: Value = serde_json::from_str(&run(&["--json", "show", "1"])).unwrap();
    assert_eq!(json["ask"]["many"], serde_json::json!([0, 2]));
    assert_eq!(
        json["answer"]["picked"][1],
        serde_json::json!({ "option": 2, "title": "Nothing" })
    );

    ask(&["--many"]);
    run(&["answer", "2", "--none"]);
    assert_eq!(
        run(&["wait", "2"]),
        "Answer to #2 “What next?”: None of them\n"
    );
    ask(&["--many"]);
    run(&["answer", "3", "Something else"]);
    assert_eq!(
        run(&["wait", "3"]),
        "Answer to #3 “What next?”: Something else\n"
    );

    // Where one is asked for, only one can be taken.
    ask(&[]);
    no(&["answer", "4", "-o", "1,2"], "asks for one");
    no(&["answer", "4", "--none"], "asks for one");
    let two = ["ask", "What?", "-o", "A", "-o", "B", "--recommend", "1,2"];
    no(&two, "only one option can be recommended");
    no(&["ask", "What?", "--many"], "nothing to pick from");
    no(
        &["ask", "What?", "-o", "A", "--many", "--assume", "1"],
        "cannot be used",
    );
}

#[test]
fn pictures_are_kept_beside_the_list() {
    let dir = desk();
    let png = |name: &str, side: u32| {
        let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        bytes.extend([side.to_be_bytes(), side.to_be_bytes()].concat());
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path.to_str().unwrap().to_string()
    };
    let (line, button) = (png("line.png", 20), png("button.png", 30));
    let notes = dir.path().join("notes.md");
    std::fs::write(&notes, "Now:\n\n![Today](line.png)\n").unwrap();
    let ask = |more: &[&str]| {
        let start = [
            "--space", "auth", "ask", "Which?", "-o", "Line: a", "-o", "Button",
        ];
        raw(&dir, &[&start, more].concat())
    };
    let (one, two) = (format!("1={line}"), format!("2={button}"));
    let file = notes.to_str().unwrap();
    assert!(
        ask(&["--picture", &one, "--picture", &two, "--file", file])
            .status
            .success()
    );
    for path in [&line, &button] {
        std::fs::remove_file(path).unwrap();
    }
    let shown = ok(&dir, &["--space", "auth", "show", "1"]);
    let paths: Vec<&str> = (shown.split(['(', ')', '\n', ' ']))
        .filter(|w| w.ends_with(".png"))
        .collect();
    assert_eq!(paths.len(), 3, "{shown}");
    assert_eq!(paths[0], paths[1], "the same picture is there once");
    for (path, side) in paths.iter().zip([20, 20, 30]) {
        assert!(path.ends_with(&format!("-{side}x{side}.png")), "{path}");
        assert!(std::path::Path::new(path).is_file(), "{path}");
    }
    assert!(shown.contains("   a\n   Picture: /"), "{shown}");
    let json: Value =
        serde_json::from_str(&ok(&dir, &["--space", "auth", "--json", "show", "1"])).unwrap();
    assert!(!json["body"].as_str().unwrap().contains('/'), "{json}");
    assert!(json["ask"]["options"][1]["picture"].is_string());

    for (picture, why) in [
        ("3=x.png", "no option 3"),
        ("0=x.png", "as 1="),
        ("x.png", "as 1="),
        ("1=gone.png", "gone.png"),
    ] {
        let out = ask(&["--picture", picture]);
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(
            !out.status.success() && err.contains(why),
            "{picture}: {err}"
        );
    }
    assert!(!list(&dir).contains("#2"), "nothing was asked then");
}

/// Stands in for the browser: where it writes what it opened, and its `PATH`.
fn browser(dir: &TempDir) -> (std::path::PathBuf, String) {
    use std::os::unix::fs::PermissionsExt;
    let opened = dir.path().join("opened");
    for name in ["open", "xdg-open"] {
        let path = dir.path().join(name);
        let script = format!("#!/bin/sh\necho \"$1\" > \"{}\"\n", opened.display());
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    (opened, format!("{}:/usr/bin:/bin", dir.path().display()))
}

#[test]
fn pages_open_in_a_box() {
    let dir = desk();
    let file = |name: &str, bytes: &[u8]| {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path.to_str().unwrap().to_string()
    };
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend([8u32.to_be_bytes(), 4u32.to_be_bytes()].concat());
    let still = file("still.png", &png);
    for name in ["one", "two", "text"] {
        let page = format!("<title>{name}</title><script>'{name}'</script>");
        file(&format!("{name}.html"), page.as_bytes());
    }
    file("three.mp4", b"\0\0\0\x18ftypisom");
    let n = |n: usize, name: &str| format!("{n}={}", dir.path().join(name).display());
    let ask = |more: &[&str]| {
        let start = "--space auth ask Which? --many --recommend 1,2 -o A -o B -o C -o D";
        raw(
            &dir,
            &[&start.split(' ').collect::<Vec<_>>(), more].concat(),
        )
    };
    let notes = file(
        "notes.md",
        format!("![Try](text.html){{still={still}}}").as_bytes(),
    );
    let mut given: Vec<String> = vec!["--file".into(), notes];
    for (i, name) in ["one.html", "two.html", "three.mp4"].iter().enumerate() {
        given.extend([
            "--picture".into(),
            n(i + 1, name),
            "--still".into(),
            n(i + 1, "still.png"),
        ]);
    }
    let asked = ask(&given.iter().map(String::as_str).collect::<Vec<_>>());
    let asked = String::from_utf8([asked.stderr, asked.stdout].concat()).unwrap();
    assert!(asked.contains("The movie is shown"), "{asked}");
    assert!(
        asked.contains("The pages are shown by pictures, and open side by side"),
        "{asked}"
    );
    let shown = ok(&dir, &["--space", "auth", "show", "1"]);
    assert_eq!(shown.matches("   Page: ").count(), 2, "{shown}");
    assert!(!shown.contains(".html"), "a browser would open it: {shown}");

    let (opened, path) = browser(&dir);
    let play = |name: &str| {
        let mut c = command(&dir, &["--space", "auth", "play", "1", name]);
        let out = c.env("PATH", &path).output().unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(out.status.success(), "{err}");
        std::fs::read_to_string(std::fs::read_to_string(&opened).unwrap().trim()).unwrap()
    };
    let task: Value =
        serde_json::from_str(&ok(&dir, &["--space", "auth", "--json", "show", "1"])).unwrap();
    let page = play(task["ask"]["options"][1]["movie"].as_str().unwrap());
    assert_eq!(page.matches("<iframe").count(), 2, "not the movie: {page}");
    assert_eq!(
        page.matches("<span>Recommended</span>").count(),
        2,
        "{page}"
    );
    assert!(page.contains("&#39;one&#39;") && page.contains("&#39;two&#39;"));
    let body = task["body"].as_str().unwrap();
    let page = play(&body["![Try](".len()..body.find(')').unwrap()]);
    assert!(page.contains("<b>Try</b>") && page.contains("&#39;text&#39;"));
    assert_eq!(page.matches("<iframe").count(), 1);

    file("cdn.html", b"<script src=https://a.example/x.js></script>");
    file("latin.html", b"<p>\xe9");
    let still = n(1, "still.png");
    for (more, why) in [
        (
            vec!["--picture", &n(1, "one.html")],
            "--still for an option",
        ),
        (
            vec!["--picture", &n(1, "cdn.html"), "--still", &still],
            "https://a.example/x.js",
        ),
        (
            vec!["--picture", &n(1, "latin.html"), "--still", &still],
            "UTF-8",
        ),
    ] {
        let out = ask(&more);
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(
            !out.status.success() && err.contains(why),
            "{more:?}: {err}"
        );
    }
    assert!(!list(&dir).contains("#2"), "nothing was asked then");
}

#[test]
fn movies_play_in_the_browser() {
    let dir = desk();
    let file = |name: &str, bytes: &[u8]| {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path.to_str().unwrap().to_string()
    };
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend([8u32.to_be_bytes(), 4u32.to_be_bytes()].concat());
    let last = file("last.png", &png);
    let movie = |n: &str| {
        file(
            &format!("{n}.mp4"),
            format!("\0\0\0\x18ftyp {n}").as_bytes(),
        )
    };
    let (one, two) = (movie("one"), movie("two"));
    let ask = |more: &[&str]| {
        let start = ["--space", "auth", "ask", "Which <b>?", "-o", "Slide: a"];
        raw(
            &dir,
            &[&start[..], &["-o", "Fade", "-o", "None"], more].concat(),
        )
    };
    let n = |n: usize, path: &str| format!("{n}={path}");
    let (first, second, still) = (n(1, &one), n(2, &two), n(1, &last));
    let other = n(2, &last);
    let given = ["--picture", &first, "--still", &still, "--picture", &second];
    let both = [&given[..], &["--still", &other, "--recommend", "2"]].concat();
    let asked = String::from_utf8(ask(&both).stdout).unwrap();
    assert!(asked.contains("play side by side"), "{asked}");
    for path in [&one, &two, &last] {
        std::fs::remove_file(path).unwrap();
    }
    let shown = ok(&dir, &["--space", "auth", "show", "1"]);
    assert_eq!(shown.matches("-8x4.png").count(), 2, "{shown}");
    let task: Value =
        serde_json::from_str(&ok(&dir, &["--space", "auth", "--json", "show", "1"])).unwrap();
    let (id, name) = (&task["id"], &task["ask"]["options"][1]["movie"]);
    let (id, name) = (id.as_str().unwrap(), name.as_str().unwrap());

    let (opened, path) = browser(&dir);
    let play = |movie: &str| {
        let mut c = command(&dir, &["play", id, movie]);
        c.env("PATH", &path).output().unwrap()
    };
    assert!(play(name).status.success());
    let page = std::fs::read_to_string(std::fs::read_to_string(&opened).unwrap().trim()).unwrap();
    assert_eq!(page.matches("<video").count(), 2, "both, to be compared");
    assert!(page.contains("<b>2. Fade</b> <span>Recommended</span>"));
    assert!(page.contains("Which &lt;b&gt;?") && !page.contains("Which <b>"));

    std::fs::remove_file(&opened).unwrap();
    for no in ["0123456789abcdef.mp4", "../../herdbook.db", "/etc/hosts"] {
        let out = play(no);
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(
            !out.status.success() && err.contains("no such movie"),
            "{err}"
        );
    }
    assert!(!opened.exists(), "only what the task names is played");

    let (one, last) = (n(1, &movie("one")), n(1, &file("last.png", &png)));
    for (more, why) in [
        (vec!["--picture", &last, "--still", &last], "only a movie"),
        (vec!["--still", &last], "option 1 has no movie"),
        (vec!["--picture", &one], "picture"),
        (vec!["--picture", &one, "--still", &one], "PNG"),
    ] {
        let out = ask(&more);
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(
            !out.status.success() && err.contains(why),
            "{more:?}: {err}"
        );
    }
    assert!(!list(&dir).contains("#2"), "nothing was asked then");
}

#[test]
fn numbers_count_per_project() {
    let dir = desk();
    ok(&dir, &["spaces", "--add", "flaky"]);
    let ask = |space: &str, more: &[&str]| {
        let args = [&["--space", space, "ask", "Which?"], more].concat();
        let line = ok(&dir, &args);
        line.split_whitespace().nth(2).unwrap().to_string()
    };
    assert_eq!(ask("auth", &[]), "#1");
    assert_eq!(ask("flaky", &[]), "#1");
    assert_eq!(ask("auth", &["--number", "48"]), "#48");
    assert_eq!(ask("auth", &[]), "#49");
    assert!(fails(&dir, &["show", "1"]).contains("#1 can be ^"));
    ok(&dir, &["--space", "flaky", "show", "1"]);
    ok(&dir, &["show", "48"]);
    let moved = ok(&dir, &["move", "48", "--space", "flaky"]);
    assert!(moved.contains("now #2"), "{moved}");
}

#[test]
fn what_waits_for_an_answer() {
    let dir = desk();
    ok(&dir, &["spaces", "--add", "api", "--under", "auth"]);
    ok(&dir, &["spaces", "--add", "other"]);
    let at = |space: &str, args: &[&str]| ok(&dir, &[&["--space", space], args].concat());
    let none = at("auth", &["waiting"]);
    assert_eq!(none, "Nothing is waiting on the person\n");
    at("auth", &["ask", "First?"]);
    at("auth", &["ask", "Went on", "-o", "A", "--assume", "1"]);
    at("api", &["ask", "Below?"]);
    at("other", &["ask", "Elsewhere?"]);
    at("auth", &["add", "A task"]);
    let here = at("api", &["waiting"]);
    let titles = |text: &str| -> Vec<String> {
        (text.lines())
            .map(|l| l.split("  ^").next().unwrap().to_string())
            .collect()
    };
    let project = ["# api", "- [?] #3 Below?", "", "# auth", "- [?] #1 First?"];
    assert_eq!(titles(&here), project);
    let all = at("auth", &["waiting", "--all"]);
    assert!(all.contains("# other\n- [?] #1 Elsewhere?"), "{all}");
    at("auth", &["answer", "1", "Yes"]);
    let json: Value = serde_json::from_str(&at("auth", &["--json", "waiting"])).unwrap();
    let waiting = json["waiting"].as_array().unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0]["title"], "Below?");
    assert_eq!(waiting[0]["num"], 3);

    // What is important comes first, and then what has waited longest.
    at("other", &["ask", "Soon?", "--importance", "low"]);
    let top = at("other", &["add", "A task", "--importance", "high"]);
    assert!(top.contains("!high"), "{top}");
    let top = top.trim().rsplit('^').next().unwrap();
    at(
        "other",
        &["ask", "Now?", "--under", top, "--importance", "high"],
    );
    let order = titles(&at("other", &["waiting"]));
    let want = [
        "# other",
        "- [?] #3 Now?  !high",
        "- [?] #1 Elsewhere?",
        "- [?] #2 Soon?  !low",
    ];
    assert_eq!(order, want);

    // A task can wait on the person as well.
    at("other", &["status", top, "waiting"]);
    let order = titles(&at("other", &["waiting"]));
    assert_eq!(order[1..3], ["- [?] #3 Now?  !high", "- [!] A task  !high"]);
    let json: Value = serde_json::from_str(&at("other", &["--json", "waiting"])).unwrap();
    assert_eq!(json["waiting"][1]["num"], Value::Null);
}

#[test]
fn every_status_has_a_mark() {
    let dir = desk();
    let id = ok(&dir, &["--space", "auth", "add", "Rotate tokens"]);
    let id = id.trim().rsplit('^').next().unwrap();
    for (status, mark) in [
        ("doing", '/'),
        ("waiting", '!'),
        ("landed", '>'),
        ("parked", '|'),
        ("done", 'x'),
        ("dropped", '-'),
        ("todo", ' '),
    ] {
        ok(&dir, &["status", id, status]);
        let said = ok(&dir, &["--space", "auth", "list"]);
        assert!(
            said.contains(&format!("- [{mark}] Rotate tokens")),
            "{said}"
        );
        let json: Value = serde_json::from_str(&ok(&dir, &["--json", "show", id])).unwrap();
        assert_eq!(json["status"], status);
    }
    assert!(fails(&dir, &["status", id, "later"]).contains("possible values: todo, doing"));
}

fn labels_of(dir: &TempDir, id: &str) -> Vec<String> {
    let shown: Value = serde_json::from_str(&ok(dir, &["--json", "show", id])).unwrap();
    (shown["labels"].as_array().unwrap().iter())
        .map(|l| l.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn labels_are_the_topics_of_a_task() {
    let dir = desk();
    ok(&dir, &["spaces", "--add", "api", "--under", "auth"]);
    ok(&dir, &["spaces", "--add", "other"]);
    let a = add(&dir, "Rotate tokens", &["--label", "docs", "--label", "CI"]);
    assert_eq!(labels_of(&dir, &a), ["docs", "CI"]);
    assert!(ok(&dir, &["show", &a]).contains("  #docs  #CI  ^"));

    // Neither case nor the spaces around a name make another label.
    assert_eq!(
        ok(&dir, &["label", &a, "  DOCS ", "ci"]),
        "Nothing to change\n"
    );
    ok(&dir, &["label", &a, " needs   review\n"]);
    assert_eq!(labels_of(&dir, &a), ["docs", "CI", "needs review"]);
    assert!(list(&dir).contains("#needs review  ^"));
    assert!(fails(&dir, &["label", &a, "  "]).contains("needs a name"));
    assert!(
        fails(&dir, &["add", "--space", "auth", "New", "--label", ""]).contains("needs a name")
    );
    fails(&dir, &["label", &a]);
    assert!(!list(&dir).contains("New"), "nothing was added");

    // The project writes a label one way, and another project has its own.
    let at = |space: &str, args: &[&str]| ok(&dir, &[&["--space", space], args].concat());
    let b = at(
        "api",
        &[
            "--json",
            "add",
            "Deploy",
            "--label",
            "ci",
            "--label",
            "Needs Review",
        ],
    );
    let b: Value = serde_json::from_str(&b).unwrap();
    let b = b["id"].as_str().unwrap().to_string();
    assert_eq!(labels_of(&dir, &b), ["CI", "needs review"]);
    let c = at("other", &["--json", "add", "Elsewhere", "--label", "ci"]);
    let c: Value = serde_json::from_str(&c).unwrap();
    assert_eq!(labels_of(&dir, c["id"].as_str().unwrap()), ["ci"]);

    // Its spelling can be put right where only one task has it.
    ok(&dir, &["label", &a, "Docs", "--remove", "docs"]);
    assert_eq!(labels_of(&dir, &a), ["CI", "needs review", "Docs"]);

    // Every name after --remove is taken off, none put on.
    let said = ok(
        &dir,
        &["label", &a, "--remove", "ci", "NEEDS review", "nope"],
    );
    assert_eq!(said, "Take CI, needs review off “Rotate tokens”\n");
    assert_eq!(labels_of(&dir, &a), ["Docs"]);
    assert_eq!(
        ok(&dir, &["label", &a, "--remove", "nope"]),
        "Nothing to change\n"
    );
}

#[test]
fn labels_change_as_one() {
    let dir = desk();
    let a = add(&dir, "Rotate tokens", &["--label", "docs", "--label", "ci"]);
    let said = ok(&dir, &["label", &a, "api", "ui", "--remove", "docs"]);
    assert_eq!(said, "Change the labels of “Rotate tokens”\n");
    assert!(ok(&dir, &["history"]).contains("Change the labels of"));
    ok(&dir, &["undo"]);
    assert_eq!(labels_of(&dir, &a), ["docs", "ci"]);
    ok(&dir, &["redo"]);
    assert_eq!(labels_of(&dir, &a), ["ci", "api", "ui"]);

    // What somebody else did to them since is kept.
    ok(&dir, &["--as", "auth/builder", "label", &a, "bug"]);
    assert!(ok(&dir, &["undo"]).ends_with("What somebody else changed since stays as it is\n"));
    assert_eq!(labels_of(&dir, &a), ["ci", "api", "ui", "bug"]);

    // Adding a task with labels is one change too.
    add(&dir, "Second", &["--label", "x"]);
    ok(&dir, &["undo"]);
    assert!(!list(&dir).contains("Second"));
}

#[test]
fn a_list_can_be_cut_to_a_label() {
    let dir = desk();
    ok(&dir, &["spaces", "--add", "other"]);
    let a = add(&dir, "Sign-in", &[]);
    let b = add(&dir, "Write the guide", &["--under", &a, "--label", "Docs"]);
    add(&dir, "Fix the test", &["--under", &a, "--label", "ci"]);
    add(&dir, "Read it again", &["--under", &b]);
    add(&dir, "Loose end", &[]);
    let want = format!("# auth\n- [ ] Sign-in  ^{a}\n  - [ ] Write the guide  #Docs  ^{b}\n");
    assert_eq!(
        ok(&dir, &["--space", "auth", "list", "--label", " docs "]),
        want
    );
    assert_eq!(ok(&dir, &["list", "--all", "--label", "docs"]), want);
    assert_eq!(
        ok(&dir, &["--space", "other", "list", "--label", "docs"]),
        "# other\n"
    );
    let json: Value = serde_json::from_str(&ok(
        &dir,
        &["--json", "--space", "auth", "list", "--label", "docs"],
    ))
    .unwrap();
    let tasks = &json["spaces"][0]["tasks"];
    assert_eq!(tasks.as_array().unwrap().len(), 1);
    assert_eq!(tasks[0]["kids"].as_array().unwrap().len(), 1);
    assert_eq!(tasks[0]["kids"][0]["labels"], json!(["Docs"]));
    assert!(tasks[0]["kids"][0]["kids"].as_array().unwrap().is_empty());
}

/// What holds a task up by now, as the list says it.
fn held(dir: &TempDir, id: &str) -> Vec<String> {
    let all: Value = serde_json::from_str(&ok(dir, &["--json", "list", "--all"])).unwrap();
    let mut left: Vec<&Value> = (all["spaces"].as_array().unwrap().iter())
        .flat_map(|s| s["tasks"].as_array().unwrap())
        .collect();
    while let Some(task) = left.pop() {
        if task["id"] == id {
            let held = task["blocked_by"].as_array().into_iter().flatten();
            return held.map(|x| x.as_str().unwrap().to_string()).collect();
        }
        left.extend(task["kids"].as_array().unwrap());
    }
    panic!("no task {id}");
}

#[test]
fn a_task_waits_until_the_others_are_over() {
    let dir = desk();
    let deploy = add(&dir, "Deploy", &[]);
    let review = add(&dir, "Review", &[]);
    let docs = add(&dir, "Docs", &[]);

    let said = ok(&dir, &["wait-for", &deploy, &review, &docs]);
    assert_eq!(said, "Make “Deploy” wait for “Review”, “Docs”\n");
    assert_eq!(held(&dir, &deploy), [review.clone(), docs.clone()]);
    assert!(held(&dir, &review).is_empty());
    let shown = list(&dir);
    assert!(
        shown.contains(&format!("Deploy  waits:{review},{docs}  ^{deploy}")),
        "{shown}"
    );
    let shown = ok(&dir, &["show", &deploy]);
    assert!(shown.contains("\nWaits for:\n- [ ] Review  ^"), "{shown}");
    let shown = ok(&dir, &["show", &review]);
    assert!(
        shown.contains("\nHolds up:\n- [ ] Deploy  waits:"),
        "{shown}"
    );

    // Done, dropped and removed each let go, and reopening makes it wait again.
    ok(&dir, &["done", &review]);
    assert_eq!(held(&dir, &deploy), std::slice::from_ref(&docs));
    ok(&dir, &["status", &docs, "dropped"]);
    assert!(held(&dir, &deploy).is_empty());
    ok(&dir, &["reopen", &review]);
    assert_eq!(held(&dir, &deploy), std::slice::from_ref(&review));
    ok(&dir, &["remove", &review]);
    assert!(held(&dir, &deploy).is_empty());
    ok(&dir, &["undo"]); // the removal
    assert_eq!(held(&dir, &deploy), std::slice::from_ref(&review));
    ok(&dir, &["undo"]); // the reopening
    assert!(held(&dir, &deploy).is_empty());

    // A finished task isn't held up, whatever it was to wait for.
    ok(&dir, &["reopen", &review]);
    ok(&dir, &["done", &deploy]);
    assert!(held(&dir, &deploy).is_empty());
    assert!(!ok(&dir, &["show", &review]).contains("Holds up"));
}

#[test]
fn waiting_never_goes_in_a_circle() {
    let dir = desk();
    let [a, b, c] = ["A", "B", "C"].map(|x| add(&dir, x, &[]));
    let whole = add(&dir, "Whole", &[]);
    let part = add(&dir, "Part", &["--under", &whole]);
    let step = add(&dir, "Step", &["--under", &part]);

    assert!(fails(&dir, &["wait-for", &a, &a]).contains("can't wait for itself"));
    for (who, on) in [(&part, &whole), (&step, &whole)] {
        assert!(fails(&dir, &["wait-for", who, on]).contains("is a part of"));
    }
    for (who, on) in [(&whole, &part), (&whole, &step)] {
        assert!(fails(&dir, &["wait-for", who, on]).contains("needs it already"));
    }

    ok(&dir, &["wait-for", &a, &b]);
    assert!(fails(&dir, &["wait-for", &b, &a]).contains("circle"));
    ok(&dir, &["wait-for", &b, &c]);
    assert!(
        fails(&dir, &["wait-for", &c, &a]).contains("circle"),
        "through others"
    );

    // Through what is part of what: the step can't begin before C is done, C not
    // before the whole is, and the whole has the step in it.
    ok(&dir, &["wait-for", &c, &whole]);
    assert!(fails(&dir, &["wait-for", &step, &c]).contains("circle"));
    assert!(fails(&dir, &["wait-for", &step, &a]).contains("circle"));

    // All or nothing, and against what the same command has added.
    let [x, y] = ["X", "Y"].map(|x| add(&dir, x, &[]));
    ok(&dir, &["wait-for", &y, &x]);
    assert!(fails(&dir, &["wait-for", &x, &b, &y]).contains("circle"));
    assert!(held(&dir, &x).is_empty(), "not even the one that was fine");
    assert!(fails(&dir, &["wait-for", &x, "nope"]).contains("no task nope"));

    ok(&dir, &["done", &x]);
    assert!(fails(&dir, &["wait-for", &b, &x]).contains("is finished"));
}

#[test]
fn waits_change_as_one() {
    let dir = desk();
    let [a, b, c, d] = ["A", "B", "C", "D"].map(|x| add(&dir, x, &[]));
    ok(&dir, &["wait-for", &a, &b]);
    assert_eq!(ok(&dir, &["wait-for", &a, &b]), "Nothing to change\n");
    let said = ok(&dir, &["wait-for", &a, &c, &d, "--remove", &b]);
    assert_eq!(said, "Change what “A” waits for\n");
    ok(&dir, &["undo"]);
    assert_eq!(held(&dir, &a), std::slice::from_ref(&b));
    ok(&dir, &["redo"]);
    assert_eq!(held(&dir, &a), [c.clone(), d.clone()]);
    let said = ok(&dir, &["wait-for", &a, "--remove", &c, &d, &b]);
    assert_eq!(said, "Stop “A” waiting for “C”, “D”\n");
    assert!(held(&dir, &a).is_empty());

    // Moved under the one it waits for, it is a part of it and waits no longer.
    ok(&dir, &["wait-for", &a, &b]);
    ok(&dir, &["move", &a, "--under", &b]);
    assert!(held(&dir, &a).is_empty());
    ok(&dir, &["undo"]);
    assert_eq!(held(&dir, &a), [b]);
}

#[cfg(unix)]
#[test]
fn previews_of_links() {
    use std::os::unix::fs::PermissionsExt;
    let dir = desk();
    let bin = TempDir::new().unwrap();
    // Says what it was asked for, and answers like a few pages would.
    let curl = r#"#!/bin/sh
for url; do :; done
echo "$*" >> "$0.log"
head() { printf 'HTTP/2 %s\r\n%s\r\n\r\n' "$1" "$2"; }
case "$url" in
*/page) head 200 'Content-Type: text/html'
  echo '<title>Plain</title><meta property="og:title" content="A &amp; B"><meta property="og:image" content="/shot.png">' ;;
*/cut) head 200 'Content-Type: text/html'
  echo '<title>Cut</title><meta property="og:image" content="/half.png">' ;;
*/moved) head 302 'Location: /page' ;;
*/inside) head 302 'Location: http://127.0.0.1/secret' ;;
*/shot.png) head 200 'Content-Type: image/png'; cat "$0.png" ;;
*/half.png) head 200 'Content-Type: image/png'; cat "$0.png"; exit 28 ;;
*) head 404 'A: b' ;;
esac
"#;
    let path = bin.path().join("curl");
    std::fs::write(&path, curl).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x14\0\0\0\x14";
    std::fs::write(bin.path().join("curl.png"), png).unwrap();
    let paths = format!(
        "{}:{}",
        bin.path().display(),
        std::env::var("PATH").unwrap()
    );
    // An address that is public, and that nothing has to look up.
    let url = |page: &str| format!("http://93.184.216.34/{page}");
    let known = |page: &str| -> Value {
        let out = ok(&dir, &["--json", "links", "--", &url(page)]);
        serde_json::from_str::<Value>(&out).unwrap()["links"][0].clone()
    };
    let fetch = |pages: &[&str]| {
        let urls: Vec<String> = pages.iter().map(|p| url(p)).collect();
        let mut args = vec!["fetch", "--"];
        args.extend(urls.iter().map(String::as_str));
        let mut c = command(&dir, &args);
        assert!(c.env("PATH", &paths).status().unwrap().success());
    };
    fetch(&["moved", "inside", "cut", "gone"]);
    assert_eq!(known("moved")["title"], "A & B");
    let picture = known("moved")["picture"].as_str().unwrap().to_string();
    assert!(picture.ends_with("-20x20.png"), "{picture}");
    assert!(dir.path().join("herdbook").join(picture).is_file());
    assert_eq!(known("cut")["title"], "Cut");
    assert!(known("cut")["picture"].is_null(), "only half of it came");
    for page in ["inside", "gone"] {
        assert!(known(page)["title"].is_null(), "{page}");
    }
    let log = || std::fs::read_to_string(bin.path().join("curl.log")).unwrap();
    assert!(!log().contains("secret"), "{}", log());

    // Saving a text asks for what isn't known yet, and doesn't wait for it.
    let id = ok(&dir, &["--space", "auth", "add", "Read it"]);
    let id = id.trim().rsplit('^').next().unwrap().to_string();
    let notes = dir.path().join("notes.md");
    let text = format!("See [it]({}), and {}.", url("page"), url("gone"));
    std::fs::write(&notes, text).unwrap();
    assert!(known("page").is_null());
    let asked = log().matches("/gone").count();
    let mut c = command(&dir, &["body", &id]);
    c.stdin(std::fs::File::open(&notes).unwrap());
    c.env("PATH", &paths).env_remove("HERDBOOK_PREVIEWS");
    assert!(c.status().unwrap().success());
    let start = std::time::Instant::now();
    while known("page").is_null() {
        assert!(start.elapsed().as_secs() < 20, "it was never asked for");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(known("page")["title"], "A & B");
    assert_eq!(log().matches("/gone").count(), asked, "asked a moment ago");
}

#[cfg(unix)]
#[test]
fn an_agent_shows_a_task() {
    let herdr = Herdr::new();
    let id = herdr.run(Some("t2"), &["add", "Rotate tokens"]);
    let id = id.trim().rsplit('^').next().unwrap().to_string();
    let focus = |terminal| {
        let out = herdr
            .command(terminal, &["--json", "focus", &id])
            .output()
            .unwrap();
        (
            out.status.success(),
            serde_json::from_slice::<Value>(&out.stdout).unwrap(),
        )
    };
    // The panel: notes what it was asked, and writes its answer into the wish.
    let panel = |answer: &str| {
        let wish = herdr.dir.path().join("herdbook/focus.json");
        let wish = wish.display();
        herdr.program(
            "herdr-app",
            &format!(
                r#"if [ "$1" = ls ]; then echo '{{"spaces":[{{"id":"sp2","name":"auth","tabs":[{{"terminals":[{{"terminal":"t2","app":"codex","name":"builder"}}]}}]}}]}}'; exit; fi
echo "$*" >> "$(dirname "$0")/asked"; cat "{wish}" > "$(dirname "$0")/wish"
{answer}"#
            )
            .replace("SAY", &format!(r#"sed -i.bak 's/^{{/{{"answer":"'"$SAID"'",/' "{wish}""#)),
        );
    };
    let read = |name: &str| std::fs::read_to_string(herdr.bin.path().join(name)).unwrap();

    panel("SAID=shown; SAY");
    let said = herdr.run(Some("t2"), &["focus", &id]);
    assert_eq!(said, "“Rotate tokens” is open beside this terminal\n");
    assert_eq!(read("asked"), "do mod.open {\"name\":\"herdbook-focus\"}\n");
    let wish: Value = serde_json::from_str(&read("wish")).unwrap();
    assert_eq!(
        (&wish["id"], &wish["terminal"], &wish["by"]),
        (&json!(id), &json!("t2"), &json!("auth/builder"))
    );
    assert!(wish["answer"].is_null(), "not the one before");
    // It is no change of the list.
    assert_eq!(herdr.run(Some("t2"), &["history"]).lines().count(), 1);

    panel("SAID=tab; SAY");
    assert_eq!(
        focus(Some("t2")),
        (true, json!({ "id": id, "became": "tab" }))
    );
    // An agent never hears that something shows when it doesn't, or may not.
    panel("SAID=zoomed; SAY");
    let (ok, said) = focus(Some("t2"));
    assert!(
        !ok && said["error"].as_str().unwrap().contains("fills its tab"),
        "{said}"
    );
    panel("");
    let (ok, said) = focus(Some("t2"));
    assert!(
        !ok && said["error"].as_str().unwrap().contains("doesn't say"),
        "{said}"
    );
    panel(r#"echo '{"error":"no mod folder"}'; exit 1"#);
    let (ok, said) = focus(Some("t2"));
    assert!(
        !ok && said["error"].as_str().unwrap().contains("no mod folder"),
        "{said}"
    );
    let (ok, said) = focus(None);
    assert!(
        !ok && said["error"].as_str().unwrap().contains("only a terminal"),
        "{said}"
    );

    // Several at once take turns, and each gets its own answer.
    panel("SAID=shown; SAY");
    let all: Vec<_> = (0..4)
        .map(|_| {
            let mut c = herdr.command(Some("t2"), &["focus", &id]);
            c.stdout(Stdio::piped()).spawn().unwrap()
        })
        .collect();
    for one in all {
        assert!(one.wait_with_output().unwrap().status.success());
    }
}

#[cfg(unix)]
#[test]
fn an_agent_highlights_tasks() {
    let herdr = Herdr::new();
    let add = |title: &str| {
        let line = herdr.run(Some("t2"), &["add", title]);
        line.trim().rsplit('^').next().unwrap().to_string()
    };
    let (a, b) = (add("Rotate tokens"), add("Drop the cookies"));
    herdr.run(Some("t2"), &["ask", "Which hash?", "-o", "SHA-256"]);
    let wish = herdr.dir.path().join("herdbook/focus.json");
    let panel = |said: &str| {
        let wish = wish.display();
        herdr.program(
            "herdr-app",
            &format!(
                r#"if [ "$1" = ls ]; then echo '{{"spaces":[{{"id":"sp2","name":"auth","tabs":[{{"terminals":[{{"terminal":"t2","app":"codex","name":"builder"}}]}}]}}]}}'; exit; fi
cat "{wish}" > "$(dirname "$0")/wish"; sed -i.bak 's/^{{/{{"answer":"{said}",/' "{wish}""#
            ),
        );
    };
    let asked = || -> Value {
        serde_json::from_slice(&std::fs::read(herdr.bin.path().join("wish")).unwrap()).unwrap()
    };

    panel("shown");
    let changes = herdr.run(Some("t2"), &["history"]);
    // A decision by its number, and each of them once.
    let said = herdr.run(Some("t2"), &["highlight", &b, "1", &a, &b]);
    assert_eq!(
        said,
        "3 tasks are highlighted in the list beside this terminal\n"
    );
    let ids = asked()["ids"].clone();
    assert_eq!(
        (&ids[0], &ids[2], ids.as_array().unwrap().len()),
        (&json!(b), &json!(a), 3)
    );
    assert_eq!(
        (&asked()["terminal"], &asked()["by"], &asked()["id"]),
        (&json!("t2"), &json!("auth/builder"), &Value::Null)
    );
    let said = herdr.run(Some("t2"), &["highlight", &a]);
    assert_eq!(
        said,
        "“Rotate tokens” is highlighted in the list beside this terminal\n"
    );
    assert_eq!(
        herdr.run(Some("t2"), &["history"]),
        changes,
        "it is no change of the list"
    );

    panel("off");
    let said = herdr.run(Some("t2"), &["highlight", "--off"]);
    assert_eq!(said, "Took your highlight away\n");
    assert_eq!(asked()["ids"], json!([]));
    panel("none");
    let said = herdr.run(Some("t2"), &["highlight", "--off"]);
    assert_eq!(said, "This terminal had nothing highlighted\n");

    let fails = |terminal, args: &[&str], why: &str| {
        let args = [&["highlight"], args].concat();
        let out = herdr.command(terminal, &args).output().unwrap();
        let said = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success() && said.contains(why), "{said}");
    };
    std::fs::remove_file(herdr.bin.path().join("wish")).unwrap();
    fails(Some("t2"), &[&a, "zzz"], "no task zzz");
    fails(Some("t2"), &[], "required");
    fails(Some("t2"), &[&a, "--off"], "cannot be used with");
    fails(None, &[&a], "only a terminal");
    assert!(
        !herdr.bin.path().join("wish").exists(),
        "none of them got that far"
    );
    panel("zoomed");
    fails(Some("t2"), &[&a], "fills its tab");
}

#[test]
fn a_task_as_a_file() {
    let dir = TempDir::new().unwrap();
    let run = |args: &[&str]| {
        let out = command(&dir, args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    run(&["spaces", "--add", "auth"]);
    let add = |args: &[&str]| -> String {
        let all = [&["--space", "auth", "--json", "add"], args].concat();
        let made: Value = serde_json::from_str(&run(&all)).unwrap();
        made["id"].as_str().unwrap().into()
    };
    let top = add(&["Sign in"]);
    let id = add(&["Rotate tokens, don't leak them/ever", "--under", &top]);
    let kid = add(&["Write the test", "--under", &id]);
    let mut body = command(&dir, &["body", &id])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    body.stdin
        .take()
        .unwrap()
        .write_all(b"Every hour.\n")
        .unwrap();
    assert!(body.wait().unwrap().success());

    let path = run(&["refer", &id]);
    let path = std::path::Path::new(path.trim_end());
    assert!(path.is_absolute());
    let name = format!("{id}-rotate-tokens-dont-leak-them-ever.md");
    assert_eq!(path, dir.path().join("herdbook/tasks").join(&name));
    let text = std::fs::read_to_string(path).unwrap();
    assert_eq!(
        text,
        format!(
            "- [ ] Rotate tokens, don't leak them/ever  …  ^{id}\n\n\
             A task from Herdbook, in auth / Sign in. `herdbook show {id}` prints it as it is now.\n\n\
             Every hour.\n\n\
             Under it:\n- [ ] Write the test  ^{kid}\n"
        )
    );
    // The panel knows the name before anything is dragged.
    let list: Value = serde_json::from_str(&run(&["--json", "list", "--all"])).unwrap();
    assert_eq!(
        list["spaces"][0]["tasks"][0]["kids"][0]["file"],
        json!(name)
    );
}

#[cfg(unix)]
#[test]
fn the_skill_is_installed_and_taken_away() {
    let dir = desk();
    let home = TempDir::new().unwrap();
    let at = |path: &str| home.path().join(path);
    std::fs::create_dir_all(at(".gemini/config/skills/herdbook")).unwrap();
    std::fs::create_dir(at(".claude")).unwrap();
    let skill = |args: &[&str]| {
        let mut c = command(&dir, &[&["skill"], args].concat());
        let out = c.env("HOME", home.path()).output().unwrap();
        (
            out.status.success(),
            String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap(),
        )
    };
    let (ok, said) = skill(&["install"]);
    assert!(ok && said.contains("Linked from"), "{said}");
    assert!(
        said.contains("something else: "),
        "a skill of that name: {said}"
    );
    let linked = at(".claude/skills/herdbook/SKILL.md");
    assert!(
        std::fs::read_to_string(&linked)
            .unwrap()
            .contains("name: herdbook")
    );

    // Again, over what is there. What others put beside it stays.
    std::fs::write(at(".agents/skills/herdbook/SKILL.md"), "old").unwrap();
    std::fs::write(at(".agents/skills/herdbook/mine.md"), "mine").unwrap();
    let (_, said) = skill(&["install"]);
    assert!(!said.contains("Linked"), "{said}");
    assert_ne!(std::fs::read_to_string(&linked).unwrap(), "old");
    assert!(skill(&["uninstall"]).0);
    assert!(std::fs::symlink_metadata(at(".claude/skills/herdbook")).is_err());
    assert!(at(".agents/skills/herdbook/mine.md").exists());
    assert!(at(".gemini/config/skills/herdbook").exists());
    let (ok, said) = skill(&["uninstall"]);
    assert!(!ok && said.contains("isn't installed"), "{said}");

    // For one project or one agent, there are no links.
    let one = at("project/.claude/skills");
    let (ok, said) = skill(&["install", "--in", one.to_str().unwrap()]);
    assert!(ok && !said.contains("Linked"), "{said}");
    assert!(one.join("herdbook/composing.md").exists());
}

#[test]
fn files_come_as_links_and_pictures() {
    let dir = desk();
    let file = |name: &str, bytes: &[u8]| {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path.to_str().unwrap().to_string()
    };
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend([8u32.to_be_bytes(), 4u32.to_be_bytes()].concat());
    let shot = file("Shot [1].png", &png);
    let notes = file("My notes.txt", b"Hello");
    let text = ok(&dir, &["attach", &shot, &notes]);
    let (picture, link) = text.trim_end().split_once('\n').unwrap();
    assert!(picture.starts_with("![Shot (1)]("), "{text}");
    assert!(picture.ends_with("-8x4.png)"), "{text}");
    assert!(link.starts_with("[My notes.txt]("), "{text}");
    assert!(link.ends_with("_My-notes.txt)"), "{text}");
    let json: Value = serde_json::from_str(&ok(&dir, &["--json", "attach", &notes])).unwrap();
    assert_eq!(json["texts"][0], link);
    let copy = link.split(['(', ')']).nth(1).unwrap();
    let path = dir.path().join("herdbook").join(copy);
    assert_eq!(std::fs::read(&path).unwrap(), b"Hello");
    let whole = path.to_str().unwrap();

    // Whoever reads the task gets the whole path, and can write it back.
    let id = add(&dir, "Read this", &["--text", &text]);
    let shown = ok(&dir, &["show", &id]);
    assert!(
        shown.contains(&format!("[My notes.txt]({whole})")),
        "{shown}"
    );
    let body = |dir: &TempDir| {
        let json: Value = serde_json::from_str(&ok(dir, &["--json", "show", &id])).unwrap();
        json["body"].as_str().unwrap().to_string()
    };
    assert_eq!(body(&dir), text.trim_end());
    ok(
        &dir,
        &["edit", &id, "--text", &format!("[My notes.txt]({whole})")],
    );
    assert_eq!(body(&dir), link);

    // What is no picture after all, or a page that needs the web, is a file.
    let fake = file("fake.png", b"no picture");
    let page = file("page.html", b"<img src=https://example.com/a.png>");
    for (from, end) in [(&fake, "_fake.png)\n"), (&page, "_page.html)\n")] {
        let text = ok(&dir, &["attach", from]);
        assert!(text.starts_with('[') && text.ends_with(end), "{text}");
    }
    let folder = dir.path().to_str().unwrap();
    for (what, why) in [(folder, "folder"), ("gone.txt", "gone.txt")] {
        assert!(fails(&dir, &["attach", what]).contains(why), "{what}");
    }

    // The panel can show a copy in its folder, and nothing else.
    let (opened, path) = browser(&dir);
    let reveal = |file: &str| {
        let mut c = command(&dir, &["reveal", file]);
        c.env("PATH", &path).output().unwrap()
    };
    assert!(reveal(copy).status.success());
    let opened = std::fs::read_to_string(opened).unwrap();
    let with = if cfg!(target_os = "macos") {
        "-R"
    } else {
        "herdbook"
    };
    assert!(opened.trim_end().ends_with(with), "{opened}");
    for no in ["../My notes.txt", whole, "0123456789abcdef_gone.txt"] {
        assert!(!reveal(no).status.success(), "{no}");
    }
}

#[cfg(unix)]
#[test]
fn an_agent_gets_what_was_dropped_on_an_answer() {
    let herdr = Herdr::new();
    let from = herdr.dir.path().join("log.txt");
    std::fs::write(&from, "Hello").unwrap();
    let link = herdr.you(&["attach", from.to_str().unwrap()]);
    let link = link.trim_end();
    let folder = herdr.dir.path().join("herdbook");
    let whole = link.replace("](", &format!("]({}/", folder.display()));
    let whole = whole.as_str();
    herdr.run(Some("t2"), &ASK);
    // As a note, and as an answer by itself. Both when it is typed into the
    // terminal, and when somebody waits for it.
    for (answer, says, shows) in [
        (
            vec!["answer", "1", "-o", "1", link],
            format!("A week\nNote: {whole}"),
            format!("\nNote: {whole}\n"),
        ),
        (
            vec!["answer", "1", link],
            whole.into(),
            format!("Answer from you: {whole}\n"),
        ),
    ] {
        herdr.you(&answer);
        herdr.until("typed", |h| h.sent().contains(&says));
        let text = herdr.run(Some("t3"), &["wait", "1"]);
        assert_eq!(text, format!("Answer to #1 “How long?”: {says}\n"));
        assert!(herdr.you(&["show", "1"]).contains(&shows));
        herdr.you(&["reopen", "1"]);
    }
}

/// What a paste holds that isn't text. On a pasteboard of its own: nobody else's
/// is read, or written to.
#[cfg(target_os = "macos")]
#[test]
fn what_was_copied_can_be_attached() {
    let dir = desk();
    let board = format!("herdbook-test-{}", std::process::id());
    let copy = |what: &str| {
        let script = format!(
            "ObjC.import('AppKit'); const b = $.NSPasteboard.pasteboardWithName('{board}'); b.clearContents; {what}"
        );
        let mut c = Command::new("osascript");
        c.args(["-l", "JavaScript", "-e", &script]);
        assert!(c.output().unwrap().status.success(), "{script}");
    };
    let paste = || {
        let mut c = command(&dir, &["attach", "--pasted"]);
        c.env("HERDBOOK_PASTEBOARD", &board).output().unwrap()
    };
    let text = |out: Output| String::from_utf8(out.stdout).unwrap();
    // A window that is drawn gives a TIFF, and a screenshot a PNG.
    let draw = "const i = $.NSBitmapImageRep.alloc.initWithBitmapDataPlanesPixelsWidePixelsHighBitsPerSampleSamplesPerPixelHasAlphaIsPlanarColorSpaceNameBytesPerRowBitsPerPixel($(), 40, 20, 8, 4, true, false, 'NSDeviceRGBColorSpace', 0, 0);";
    for put in [
        "b.setDataForType(i.TIFFRepresentation, 'public.tiff')",
        "b.setDataForType(i.representationUsingTypeProperties($.NSBitmapImageFileTypePNG, $()), 'public.png')",
    ] {
        copy(&format!("{draw} {put}"));
        let text = text(paste());
        assert!(text.starts_with("![Pasted picture]("), "{text}");
        assert!(text.ends_with("-40x20.png)\n"), "{text}");
    }
    let file = |name: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, name).unwrap();
        path.display().to_string()
    };
    let files =
        [file("one 1.txt"), file("two.txt")].map(|f| format!("$.NSURL.fileURLWithPath('{f}')"));
    copy(&format!("b.writeObjects($([{}]))", files.join(",")));
    let all = text(paste());
    assert!(
        all.starts_with("[one 1.txt](") && all.contains("\n[two.txt]("),
        "{all}"
    );
    copy("b.setStringForType('Hello', 'public.utf8-plain-text')");
    let out = paste();
    assert!(!out.status.success());
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .contains("nothing to attach")
    );
    copy("b.releaseGlobally");
}

/// macOS brings what makes a picture of these.
#[cfg(target_os = "macos")]
#[test]
fn other_pictures_are_converted() {
    let dir = desk();
    let at = |name: &str| dir.path().join(name).to_str().unwrap().to_string();
    let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='20'><rect width='9' height='9'/></svg>";
    std::fs::write(at("drawing.svg"), svg).unwrap();
    let text = ok(&dir, &["attach", &at("drawing.svg")]);
    let (picture, link) = text.trim_end().split_once('\n').expect(&text);
    assert!(picture.ends_with("-40x20.png)"), "{text}");
    assert!(
        link.ends_with("_drawing.svg)"),
        "a picture of it isn't all: {text}"
    );

    // A photo that was taken with the camera on its side.
    let sips = |args: &[&str]| {
        assert!(
            std::process::Command::new("sips")
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        )
    };
    sips(&[
        "-s",
        "format",
        "jpeg",
        &at("drawing.svg"),
        "--out",
        &at("flat.jpg"),
    ]);
    let flat = std::fs::read(at("flat.jpg")).unwrap();
    let note =
        b"\xff\xe1\0\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
    std::fs::write(at("photo.jpg"), [&flat[..2], note, &flat[2..]].concat()).unwrap();
    let text = ok(&dir, &["attach", &at("photo.jpg")]);
    assert!(text.ends_with("-20x40.jpg)\n"), "{text}");
    let copy = text.split(['(', ')']).nth(1).unwrap();
    let copy = std::fs::read(dir.path().join("herdbook").join(copy)).unwrap();
    let mark = b"\x01\x12\0\x03\0\0\0\x01\0";
    let found = copy.windows(mark.len()).position(|w| w == mark).unwrap();
    assert_eq!(copy[found + mark.len()], 1, "nobody turns it once more");
}

// ---- daily backups

fn backups(dir: &TempDir) -> std::path::PathBuf {
    dir.path().join("herdbook/backups")
}

/// The days there is a copy of, newest first, with how many tasks each has.
fn copies(dir: &TempDir) -> Vec<(String, u64)> {
    let all: Value = serde_json::from_str(&ok(dir, &["--json", "backups"])).unwrap();
    (all["backups"].as_array().unwrap().iter())
        .map(|b| {
            let day = b["day"].as_str().unwrap().to_string();
            (day, b["tasks"].as_u64().unwrap())
        })
        .collect()
}

/// As if none had been made yet.
fn forget(dir: &TempDir) {
    std::fs::remove_dir_all(backups(dir)).unwrap();
}

fn files(folder: &std::path::Path) -> Vec<String> {
    let mut names: Vec<_> = (std::fs::read_dir(folder).unwrap())
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != ".lock")
        .collect();
    names.sort();
    names
}

#[test]
fn the_first_change_of_a_day_keeps_the_list_as_it_was_before() {
    let dir = desk();
    assert_eq!(
        ok(&dir, &["backups"]),
        "No backups yet. The first change of a day makes one.\n"
    );
    let a = add(&dir, "Rotate tokens", &[]);
    let made = copies(&dir);
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].1, 0, "from before the change");
    add(&dir, "Write it down", &[]);
    assert_eq!(copies(&dir), made, "one a day");

    // Whatever changes the list first: undoing does too, one change or many.
    for args in [&["undo"][..], &["redo"], &["rm", &a]] {
        let before = list(&dir).matches("- [").count() as u64;
        forget(&dir);
        ok(&dir, args);
        assert_eq!(copies(&dir)[0].1, before, "{args:?}");
    }
    forget(&dir);
    let last: Value = serde_json::from_str(&ok(&dir, &["--json", "history"])).unwrap();
    ok(&dir, &["undo", "--only", &last[0]["n"].to_string()]);
    assert_eq!(copies(&dir).len(), 1);

    // Looking at the list changes nothing.
    forget(&dir);
    list(&dir);
    ok(&dir, &["history"]);
    assert!(!backups(&dir).exists());
}

#[test]
fn two_weeks_of_copies_are_kept() {
    let dir = desk();
    std::fs::create_dir_all(backups(&dir)).unwrap();
    for day in 1..=20 {
        std::fs::write(backups(&dir).join(format!("2020-01-{day:02}.db")), "").unwrap();
    }
    // What somebody else put there stays.
    std::fs::write(backups(&dir).join("mine.db"), "").unwrap();
    add(&dir, "Rotate tokens", &[]);
    let names = files(&backups(&dir));
    assert_eq!(names.len(), 14 + 1, "{names:?}");
    assert_eq!(names[0], "2020-01-08.db", "the oldest ones went");
    assert!(names.contains(&"mine.db".to_string()));
}

#[cfg(unix)]
#[test]
fn copies_are_for_the_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = desk();
    add(&dir, "Rotate tokens", &[]);
    let mode =
        |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&backups(&dir)), 0o700);
    let names = files(&backups(&dir));
    assert_eq!(names.len(), 1);
    assert_eq!(mode(&backups(&dir).join(&names[0])), 0o600);
}

#[test]
fn without_a_copy_the_change_still_goes_through() {
    let dir = desk();
    std::fs::create_dir_all(dir.path().join("herdbook")).unwrap();
    std::fs::write(backups(&dir), "in the way").unwrap();
    let out = raw(&dir, &["--space", "auth", "add", "Rotate tokens"]);
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("no backup of the list"), "{said}");
    assert!(list(&dir).contains("Rotate tokens"));

    // The panel hears it with the list, whoever made the change.
    let read = |dir: &TempDir| -> Value {
        serde_json::from_str(&ok(dir, &["--json", "list", "--all"])).unwrap()
    };
    let warns = |of: &Value| {
        of["warning"]
            .as_str()
            .is_some_and(|w| w.contains("no backup"))
    };
    assert!(warns(&read(&dir)));
    let made = ok(&dir, &["--json", "--space", "auth", "add", "Another"]);
    assert!(warns(&serde_json::from_str(&made).unwrap()), "{made}");
    let undone = ok(&dir, &["--json", "undo"]);
    assert!(warns(&serde_json::from_str(&undone).unwrap()), "{undone}");

    // It is tried again, and once there is one nothing is said any more.
    std::fs::remove_file(backups(&dir)).unwrap();
    add(&dir, "Third", &[]);
    assert_eq!(read(&dir)["warning"], Value::Null);
    assert_eq!(copies(&dir).len(), 1);
}

#[test]
fn of_several_changes_at_once_one_makes_the_copy() {
    let dir = desk();
    let a = add(&dir, "Rotate tokens", &[]);
    // Big enough that copying takes a while.
    let mut child = (command(&dir, &["body", &a]).stdin(Stdio::piped()))
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let text = "All there is to know about tokens.\n".repeat(150_000);
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success());
    forget(&dir);

    let all: Vec<_> = (0..8)
        .map(|i| {
            let title = format!("Task {i}");
            (command(&dir, &["--space", "auth", "add", &title]))
                // Who waits for the copy of the day gives up after a second.
                .env("HERDBOOK_TURN_MS", "60000")
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in all {
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            "",
            "nothing to warn of"
        );
    }
    assert_eq!(files(&backups(&dir)).len(), 1, "no half made one left");
    assert_eq!(copies(&dir)[0].1, 1, "from before any of them");
}

#[test]
fn going_back_says_what_it_would_change_and_is_a_change_like_any_other() {
    let dir = desk();
    let a = add(&dir, "Rotate tokens", &[]);
    let b = add(&dir, "Write it down", &["--under", &a]);
    forget(&dir);
    ok(&dir, &["start", &a]); // the copy has both, and A still to do
    ok(&dir, &["rm", &b]);
    ok(&dir, &["edit", &a, "Rotate all tokens"]);
    let c = add(&dir, "New idea", &[]);
    ok(&dir, &["label", &a, "docs"]);
    ok(&dir, &["wait-for", &a, &c]);
    let now = list(&dir);
    let then = format!("# auth\n- [ ] Rotate tokens  ^{a}\n  - [ ] Write it down  ^{b}\n");
    let day = copies(&dir)[0].0.clone();

    let said = ok(&dir, &["restore", &day]);
    for line in [
        "1 brought back, 1 removed, 1 changed",
        "brought back  “Write it down”",
        "removed       “New idea”",
        "changed       “Rotate all tokens”: called “Rotate tokens”, to do, without labels, what it waits for",
        "Nothing is changed yet",
    ] {
        assert!(said.contains(line), "{line}: {said}");
    }
    assert_eq!(list(&dir), now);
    let would: Value = serde_json::from_str(&ok(&dir, &["--json", "restore", &day])).unwrap();
    assert_eq!(would["changes"].as_array().unwrap().len(), 3);
    assert_eq!(list(&dir), now);

    assert_eq!(
        ok(&dir, &["restore", &day, "--yes"]),
        format!("Go back to the backup of {day}\n")
    );
    assert_eq!(list(&dir), then);
    assert!(ok(&dir, &["history"]).contains("Go back to the backup of"));
    assert_eq!(
        ok(&dir, &["restore", &day]),
        "The list reads as it did then: nothing to change\n"
    );
    // Ids aren't given out again, also not after going back.
    let d = add(&dir, "Another idea", &[]);
    assert_ne!(c, d);
    ok(&dir, &["undo"]);
    ok(&dir, &["undo"]);
    assert_eq!(list(&dir), now);

    for day in ["2001-01-01", "../../herdbook", "yesterday"] {
        let no = fails(&dir, &["restore", day]);
        assert!(no.contains("no backup of"), "{no}");
    }
}

#[cfg(unix)]
#[test]
fn going_back_leaves_what_agents_were_told() {
    let herdr = Herdr::new();
    herdr.run(Some("t2"), &ASK);
    herdr.you(&["answer", "1", "-o", "1"]);
    herdr.until("the answer is typed", |h| h.told() == "told");
    let sent = herdr.sent();
    forget(&herdr.dir);
    herdr.you(&["add", "Something else"]); // the copy has the answered question
    let day = copies(&herdr.dir)[0].0.clone();
    // As if the copy had been made just before the agent heard of it.
    let copy = backups(&herdr.dir).join(format!("{day}.db"));
    let copy = rusqlite::Connection::open(copy).unwrap();
    let changed = copy
        .execute(
            r#"update told set fate = '{"state":"waiting"}', due = 0"#,
            [],
        )
        .unwrap();
    assert_eq!(changed, 1);
    drop(copy);

    herdr.you(&["restore", &day, "--yes"]);
    assert!(!herdr.you(&["list"]).contains("Something else"));
    herdr.run(None, &["deliver"]);
    assert_eq!(herdr.sent(), sent, "nothing is said again");

    // What going back takes away, its asker does hear of.
    forget(&herdr.dir);
    herdr.you(&["add", "A new day"]);
    let db = backups(&herdr.dir).join(format!("{day}.db"));
    let db = rusqlite::Connection::open(db).unwrap();
    db.execute(
        "update task set answer = null, status = 'todo', finished = null, finished_by = null",
        [],
    )
    .unwrap();
    drop(db);
    let said = herdr.you(&["restore", &day]);
    assert!(said.contains("the answer of #1"), "{said}");
    herdr.you(&["restore", &day, "--yes"]);
    herdr.until("its asker hears that", |h| {
        h.sent().lines().count() > sent.lines().count()
    });
}

// ---- the history, as a program shows it

fn page(dir: &TempDir, more: &[&str]) -> Vec<Value> {
    let args = [&["--json", "history"], more].concat();
    serde_json::from_str(&ok(dir, &args)).unwrap()
}

/// Puts so many seconds between the last `newer` changes and those before.
fn pause(dir: &TempDir, newer: usize, seconds: i64) {
    let db = rusqlite::Connection::open(dir.path().join("herdbook.db")).unwrap();
    db.execute(
        "update change set at = at - ? where n not in (select n from change order by n desc limit ?)",
        rusqlite::params![seconds * 1000, newer as i64],
    )
    .unwrap();
}

/// The line about the change with this number.
fn line(dir: &TempDir, n: i64) -> Value {
    let all = page(dir, &["-n", "100"]);
    all.into_iter().find(|line| line["n"] == n).unwrap()
}

#[test]
fn history_is_read_in_pages_that_keep_a_run_together() {
    let dir = desk();
    add(&dir, "First", &[]);
    add(&dir, "Second", &[]);
    pause(&dir, 0, 60);
    for title in ["Third", "Fourth", "Fifth"] {
        add(&dir, title, &[]);
    }
    let numbers =
        |lines: &[Value]| -> Vec<i64> { lines.iter().map(|l| l["n"].as_i64().unwrap()).collect() };
    // Two asked for, and the run of three is whole.
    let newest = page(&dir, &["-n", "2"]);
    assert_eq!(numbers(&newest), [5, 4, 3]);
    let older = page(&dir, &["-n", "2", "--before", "3"]);
    assert_eq!(numbers(&older), [2, 1]);
    assert_eq!(page(&dir, &["--before", "1"]), Vec::<Value>::new());
    assert_eq!(newest[0]["label"], "Add “Fifth”");
    assert_eq!(newest[0]["on"], true);
    assert!(newest[0]["task"].is_string());
    // In words it is as it was.
    let text = ok(&dir, &["history", "-n", "2", "--before", "3"]);
    assert_eq!(text.lines().count(), 2);
    assert!(text.contains("Add “Second”"), "{text}");
}

#[test]
fn each_line_of_history_says_what_it_can_still_do() {
    let dir = desk();
    let a = add(&dir, "Rotate tokens", &[]); // 1
    ok(&dir, &["edit", &a, "Rotate the tokens"]); // 2
    ok(&dir, &["--as", "auth/builder", "edit", &a, "Renew them"]); // 3
    let b = add(&dir, "Write it down", &[]); // 4
    // Yours, from here on. The agent's is nobody else's business.
    assert_eq!(line(&dir, 4)["from"], 1);
    assert_eq!(line(&dir, 2)["from"], 2);
    assert_eq!(line(&dir, 1)["from"], 3);
    assert_eq!(line(&dir, 3)["from"], Value::Null);
    assert_eq!(line(&dir, 4)["stuck"], Value::Null);
    assert_eq!(line(&dir, 2)["stuck"], "changed since");
    // The agent's can be taken back.
    assert_eq!(line(&dir, 3)["stuck"], Value::Null);

    ok(&dir, &["rm", &a]); // 5
    assert_eq!(line(&dir, 3)["stuck"], "the task is gone");
    assert_eq!(line(&dir, 3)["task"], Value::Null);
    assert_eq!(line(&dir, 4)["task"], b.as_str());
    // Deleting it can be taken back, which is all there is to it.
    assert_eq!(line(&dir, 5)["stuck"], Value::Null);

    ok(&dir, &["undo"]);
    ok(&dir, &["undo"]);
    // Now the two are what redo goes through, the one undone last first.
    assert_eq!(line(&dir, 4)["to"], 1);
    assert_eq!(line(&dir, 5)["to"], 2);
    assert_eq!(line(&dir, 5)["from"], Value::Null);
    assert_eq!(line(&dir, 4)["stuck"], Value::Null);
    // After a new change redo doesn't reach them any more.
    add(&dir, "Something else", &[]);
    assert_eq!(line(&dir, 4)["to"], Value::Null);
    assert_eq!(line(&dir, 4)["on"], false);
}

#[test]
fn everything_of_yours_from_a_change_on_can_be_taken_back() {
    let dir = desk();
    add(&dir, "Stays", &[]); // 1
    pause(&dir, 0, 60);
    add(&dir, "A slip", &[]); // 2
    pause(&dir, 0, 3600);
    ok(
        &dir,
        &[
            "--as",
            "auth/builder",
            "--space",
            "auth",
            "add",
            "The agent's",
        ],
    ); // 3
    add(&dir, "Another", &[]); // 4
    let all = list(&dir);
    assert_eq!(ok(&dir, &["undo", "--from", "2"]), "Undid 2 changes\n");
    let left = list(&dir);
    assert!(
        left.contains("Stays") && left.contains("The agent's"),
        "{left}"
    );
    assert!(
        !left.contains("A slip") && !left.contains("Another"),
        "{left}"
    );
    // They are stepped over one by one, so redo brings them back.
    assert_eq!(ok(&dir, &["redo", "--to", "2"]), "Redid: Add “A slip”\n");
    ok(&dir, &["undo"]);
    assert_eq!(ok(&dir, &["redo", "--to", "4"]), "Redid 2 changes\n");
    assert_eq!(list(&dir), all);

    // Only your own, and only what is as the command says.
    let said = fails(&dir, &["undo", "--from", "3"]);
    assert!(said.contains("change 3 isn't yours"), "{said}");
    assert!(fails(&dir, &["redo", "--to", "2"]).contains("already in effect"));
    ok(&dir, &["undo"]);
    assert!(fails(&dir, &["undo", "--from", "4"]).contains("already undone"));
    add(&dir, "Something else", &[]);
    assert!(fails(&dir, &["redo", "--to", "4"]).contains("out of reach"));
    assert!(fails(&dir, &["undo", "--from", "99"]).contains("no change 99"));
}

#[test]
fn several_changes_are_taken_back_as_one() {
    let dir = desk();
    let a = add(&dir, "Rotate tokens", &[]); // 1
    let under = ["--under", a.as_str()];
    add(&dir, "Pick a format", &under); // 2
    ok(&dir, &["done", &a]); // 3
    add(&dir, "Write it down", &[]); // 4
    let all = list(&dir);
    assert_eq!(
        ok(&dir, &["undo", "--only", "2,4,3"]),
        "Undid: Undo 3 changes\n"
    );
    assert_eq!(list(&dir), format!("# auth\n- [ ] Rotate tokens  ^{a}\n"));
    assert_eq!(page(&dir, &["-n", "100"]).len(), 5, "one change");
    for n in [2, 3, 4] {
        assert_eq!(line(&dir, n)["on"], false);
    }
    // In effect already: nothing happens, to any of them.
    let said = fails(&dir, &["undo", "--only", "1,2"]);
    assert!(said.contains("change 2 is already undone"), "{said}");
    assert!(line(&dir, 1)["on"].as_bool().unwrap());
    // Undo takes the one change back.
    ok(&dir, &["undo"]);
    assert_eq!(list(&dir), all);
    assert_eq!(line(&dir, 3)["on"], true);
    // Brought back, they come in the order they were made.
    ok(&dir, &["undo", "--only", "2,3,4"]);
    ok(&dir, &["redo", "--only", "4,2,3"]);
    assert_eq!(list(&dir), all);
}

// ---- the list as a checklist

fn checklist(dir: &TempDir) -> String {
    ok(dir, &["--space", "auth", "edit", "--print"])
}

fn file(dir: &TempDir, name: &str, text: &str) -> String {
    let path = dir.path().join(name);
    std::fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_string()
}

/// What `--preview` or `--apply` says about a text.
fn saving(dir: &TempDir, how: &str, base: &str, text: &str) -> Value {
    let (base, text) = (file(dir, "base", base), file(dir, "new", text));
    let out = ok(dir, &["--json", "edit", how, &text, "--base", &base]);
    serde_json::from_str(&out).unwrap()
}

fn done_to(report: &Value) -> Vec<String> {
    let changes = report["changes"].as_array().unwrap();
    let word = |c: &Value, key: &str| c[key].as_str().unwrap().to_string();
    changes
        .iter()
        .map(|c| format!("{}: {}", word(c, "kind"), word(c, "what")))
        .collect()
}

fn said_in(report: &Value, key: &str) -> Vec<String> {
    let all = report[key].as_array().unwrap();
    all.iter()
        .map(|n| n.as_str().unwrap_or_default().to_string())
        .collect()
}

fn entries(dir: &TempDir) -> usize {
    ok(dir, &["history", "-n", "999"]).lines().count()
}

/// The line of a task in a checklist, as it was given.
fn line_of(given: &str, id: &str) -> String {
    let line = given.lines().find(|l| l.ends_with(&format!("^{id}")));
    format!("{}\n", line.unwrap())
}

#[test]
fn a_checklist_saved_as_it_was_given_changes_nothing() {
    let dir = desk();
    let a = add(&dir, "[WIP] Match ^abc in it", &[]);
    add(&dir, "# not a heading ^c", &["--under", &a]);
    add(
        &dir,
        "[a](https://a.example), ünïcode  and   <!-- this -->",
        &[],
    );
    let args = [
        "--space",
        "auth",
        "--json",
        "add",
        "--",
        "- [x] pasted as a title",
    ];
    let made: Value = serde_json::from_str(&ok(&dir, &args)).unwrap();
    let b = made["id"].as_str().unwrap().to_string();
    add(&dir, "1. Under it", &["--under", &b]);
    ok(&dir, &["done", &b]);
    ok(
        &dir,
        &["--space", "auth", "ask", "Which db", "-o", "sqlite"],
    );
    let given = checklist(&dir);
    assert!(given.starts_with("<!-- herdbook: space="), "{given}");
    assert!(
        given.contains("\n- [ ] [WIP] Match ^abc in it  ^"),
        "{given}"
    );
    assert!(given.contains("\n- [?] Which db  ^"), "{given}");
    let before = (list(&dir), entries(&dir));
    let said = saving(&dir, "--apply", &given, &given);
    assert_eq!(said["summary"], "Nothing changed");
    assert_eq!(said["change"], Value::Null);
    assert_eq!(said_in(&said, "notes"), Vec::<String>::new());
    // Nor with a byte order mark, Windows' line ends and no first line.
    let windows = given.split_once('\n').unwrap().1.replace('\n', "\r\n");
    let said = saving(&dir, "--apply", &given, &format!("\u{feff}{windows}"));
    assert_eq!(said["summary"], "Nothing changed");
    assert_eq!((list(&dir), entries(&dir)), before);

    // Without the finished ones, they aren't there, and are left as they are.
    let short = ok(&dir, &["--space", "auth", "edit", "--print", "--hide-done"]);
    assert!(
        !short.contains("pasted as a title") && !short.contains("Under it"),
        "{short}"
    );
    let said = saving(&dir, "--apply", &short, &short);
    assert_eq!(said["summary"], "Nothing changed");
    assert_eq!((list(&dir), entries(&dir)), before);
}

#[test]
fn what_is_changed_in_a_checklist_is_one_change() {
    let dir = desk();
    let a = add(&dir, "Rotate tokens", &[]);
    let b = add(&dir, "Find who uses them", &["--under", &a]);
    let c = add(&dir, "Make new ones", &["--under", &a]);
    ok(&dir, &["start", &c]);
    let d = add(&dir, "Write it down", &["--text", "Why"]);
    ok(&dir, &["label", &d, "docs"]);
    add(&dir, "Old idea", &[]);
    let (before, n) = (list(&dir), entries(&dir));
    let given = checklist(&dir);
    let new = format!(
        "- [ ] Write it down  ^{d}\n\
         - [ ] Rotate the tokens  ^{a}\n  - [x] Find who uses them  ^{b}\n\
         - [!] Make new ones  ^{c}\n    - Tell the team\n"
    );
    let preview = saving(&dir, "--preview", &given, &new);
    assert_eq!(
        preview["summary"],
        "1 added, 1 renamed, 2 moved, 1 finished, 1 waiting on you, 1 removed"
    );
    assert_eq!(done_to(&preview)[0], "removed: Old idea", "said first");
    assert_eq!(
        (list(&dir), entries(&dir)),
        (before.clone(), n),
        "only said"
    );

    let done = saving(&dir, "--apply", &given, &new);
    assert_eq!(done_to(&done), done_to(&preview), "as said");
    assert_eq!(
        done["label"],
        format!(
            "Edit the list as text: {}",
            preview["summary"].as_str().unwrap()
        )
    );
    let now = list(&dir);
    let kid = now.lines().last().unwrap().split_once('^').unwrap().1;
    assert_eq!(
        now,
        format!(
            "# auth\n- [ ] Write it down  …  #docs  ^{d}\n\
             - [ ] Rotate the tokens  ^{a}\n  - [x] Find who uses them  ^{b}\n\
             - [!] Make new ones  ^{c}\n  - [ ] Tell the team  ^{kid}\n"
        ),
        "with its text and its label"
    );
    assert_eq!(entries(&dir), n + 1);
    ok(&dir, &["undo"]);
    assert_eq!(list(&dir), before, "all of it");
}

#[test]
fn what_others_did_meanwhile_is_not_turned_back() {
    let dir = desk();
    let a = add(&dir, "Rotate tokens", &[]);
    let b = add(&dir, "Write docs", &[]);
    let c = add(&dir, "Tell the team", &[]);
    let d = add(&dir, "Old idea", &[]);
    let e = add(&dir, "Deploy", &[]);
    let f = add(&dir, "Clean up", &[]);
    let given = checklist(&dir);
    let bot = |args: &[&str]| ok(&dir, &[&["--as", "auth/bot"], args].concat());
    bot(&["edit", &a, "Rotate all tokens"]);
    bot(&["edit", &d, "--text", "Still good"]);
    bot(&["start", &c]);
    bot(&["rm", &e]);
    bot(&["move", &f, "--under", &a]);
    let logs = add(&dir, "Check the logs", &[]);

    // Each of these, on the text from before.
    let new = given
        .replace("Rotate tokens", "Rotate the tokens")
        .replace("Write docs", "Write the docs")
        .replace("- [ ] Tell", "- [x] Tell")
        .replace(&line_of(&given, &d), "")
        .replace("Deploy", "Deploy it")
        .replace("- [ ] Clean up", "  - [ ] Clean up");
    let done = saving(&dir, "--apply", &given, &new);
    assert_eq!(
        done_to(&done),
        ["renamed: “Write docs” becomes “Write the docs”"]
    );
    let notes = said_in(&done, "notes").join("\n");
    for said in [
        "“Rotate all tokens” was renamed meanwhile, and keeps that name",
        "“Tell the team” was changed meanwhile, and keeps its mark",
        "“Old idea” was changed meanwhile, so it stays",
        "“Deploy” was removed meanwhile, so your change to it is left out",
        "“Clean up” was moved meanwhile, and stays there",
    ] {
        assert!(notes.contains(said), "{said}: {notes}");
    }
    let now = list(&dir);
    for line in [
        format!("- [ ] Rotate all tokens  ^{a}\n  - [ ] Clean up  ^{f}\n"),
        format!("- [ ] Write the docs  ^{b}\n"),
        format!("- [/] Tell the team  ^{c}\n"),
        format!("- [ ] Old idea  …  ^{d}\n"),
        format!("- [ ] Check the logs  ^{logs}\n"),
    ] {
        assert!(now.contains(&line), "{line}: {now}");
    }
    assert!(!now.contains("Deploy"), "{now}");
}

#[test]
fn every_task_that_goes_is_named() {
    let dir = desk();
    let a = add(&dir, "Release", &[]);
    let b = add(&dir, "Tag it", &["--under", &a]);
    add(&dir, "Sign the tag", &["--under", &b]);
    ok(&dir, &["done", &b]);
    let c = add(&dir, "Announce", &["--under", &a]);
    add(&dir, "Draft it", &["--under", &c]);
    let asked = ok(
        &dir,
        &["--json", "ask", "Which day", "--under", &a, "-o", "Monday"],
    );
    let asked: Value = serde_json::from_str(&asked).unwrap();
    for i in 0..8 {
        add(&dir, &format!("Step {i}"), &["--under", &c]);
    }
    let before = list(&dir);
    let given = ok(&dir, &["--space", "auth", "edit", "--print", "--hide-done"]);
    let notes = add(&dir, "Write the notes", &["--under", &a]);
    let keep = add(&dir, "Keep", &[]);
    // Release and all that is under it in the text.
    let new = format!("{}\n", given.lines().next().unwrap());
    let new = new + "- [ ] Something else\n";
    let preview = saving(&dir, "--preview", &given, &new);
    let changes = done_to(&preview);
    let gone: Vec<_> = changes
        .iter()
        .filter(|c| c.starts_with("removed"))
        .collect();
    let mut want = vec![
        "removed: Release".to_string(),
        "removed: Tag it (finished, and not in the text)".into(),
        "removed: Sign the tag (finished, and not in the text)".into(),
        "removed: Announce".into(),
        "removed: Draft it".into(),
    ];
    want.extend((0..8).map(|i| format!("removed: Step {i}")));
    want.push("removed: Which day (a question nobody answered)".into());
    // In the order of the list.
    let at = |name: &str| want.iter().position(|w| w.contains(name)).unwrap();
    assert!(at("Release") == 0 && want.len() == 14);
    assert_eq!(gone.len(), 14, "{changes:#?}");
    for name in &want {
        assert!(gone.contains(&name), "{name}: {changes:#?}");
    }
    assert!(
        changes.contains(&"moved: Write the notes, to the top level".to_string()),
        "{changes:#?}"
    );
    let said = said_in(&preview, "notes").join("\n");
    assert!(
        said.contains("“Write the notes” was added or changed under “Release” meanwhile"),
        "{said}"
    );
    assert_eq!(preview["hidden"], 2);
    // In words too, each by itself.
    let (base, text) = (file(&dir, "base", &given), file(&dir, "new", &new));
    let words = ok(&dir, &["edit", "--preview", &text, "--base", &base]);
    for name in &want {
        assert!(words.contains(&format!("  {name}\n")), "{name}: {words}");
    }

    ok(&dir, &["edit", "--apply", &text, "--base", &base]);
    let now = list(&dir);
    for line in [
        format!("- [ ] Write the notes  ^{notes}\n"),
        format!("- [ ] Keep  ^{keep}\n"),
    ] {
        assert!(now.contains(&line), "{now}");
    }
    assert_eq!(now.lines().count(), 4, "{now}");
    assert!(fails(&dir, &["show", asked["id"].as_str().unwrap()]).contains("no task"));
    ok(&dir, &["undo"]);
    for line in before.lines().skip(1) {
        assert!(list(&dir).contains(line), "{line}");
    }
}

#[test]
fn a_tick_finishes_what_is_under_it_and_no_more() {
    let dir = desk();
    let a = add(&dir, "Release", &[]);
    let b = add(&dir, "Announce", &["--under", &a]);
    let given = checklist(&dir);
    let tick = given.replace("- [ ] Release", "- [x] Release");

    let done = saving(&dir, "--preview", &given, &tick);
    assert_eq!(done_to(&done), ["finished: Release", "finished: Announce"]);

    // What was added under it since wasn't known of.
    let c = add(&dir, "Write the notes", &["--under", &a]);
    let done = saving(&dir, "--apply", &given, &tick);
    assert_eq!(done["summary"], "Nothing changed");
    assert_eq!(
        said_in(&done, "notes"),
        ["“Release” stays open, as “Write the notes” was added or changed under it meanwhile"]
    );
    assert!(list(&dir).contains("- [ ] Release"), "{}", list(&dir));

    // Nor what somebody started since.
    let given = checklist(&dir);
    let tick = given.replace("- [ ] Release", "- [x] Release");
    ok(&dir, &["start", &b]);
    let done = saving(&dir, "--apply", &given, &tick);
    assert_eq!(done["summary"], "Nothing changed");
    assert!(said_in(&done, "notes")[0].contains("“Announce”"));

    // A task moved into it is new to it too.
    let d = add(&dir, "Elsewhere", &[]);
    ok(&dir, &["done", &b]);
    ok(&dir, &["done", &c]);
    let given = checklist(&dir);
    ok(&dir, &["move", &d, "--under", &a]);
    let tick = given.replace("- [ ] Release", "- [x] Release");
    let done = saving(&dir, "--apply", &given, &tick);
    assert!(said_in(&done, "notes")[0].contains("“Elsewhere”"), "{done}");

    // Once it is known, the tick takes.
    let given = checklist(&dir);
    let tick = given.replace("- [ ] Release", "- [x] Release");
    let done = saving(&dir, "--apply", &given, &tick);
    assert_eq!(done_to(&done), ["finished: Release", "finished: Elsewhere"]);

    // Something left to do under a finished task opens it, as anywhere.
    let given = checklist(&dir);
    let under = format!("{given}  - [x] Already done\n");
    let done = saving(&dir, "--preview", &given, &under);
    assert_eq!(done_to(&done), ["added: Already done (done)"]);
    let under = format!("{given}  - One more\n");
    let done = saving(&dir, "--preview", &given, &under);
    assert_eq!(done_to(&done), ["added: One more", "reopened: Release"]);
    assert_eq!(said_in(&done, "notes"), Vec::<String>::new());

    // Finished by somebody else meanwhile, it opens again all the same, which
    // is said.
    ok(&dir, &["reopen", &a]);
    let given = checklist(&dir);
    ok(&dir, &["done", &a]);
    let under = format!("{given}  - One more\n");
    let done = saving(&dir, "--preview", &given, &under);
    assert_eq!(done_to(&done), ["added: One more", "reopened: Release"]);
    assert_eq!(
        said_in(&done, "notes"),
        ["“Release” was finished meanwhile, and is open again"]
    );
}

#[test]
fn a_question_is_only_dropped() {
    let dir = desk();
    let asked = ok(
        &dir,
        &["--space", "auth", "--json", "ask", "Which db", "-o", "a"],
    );
    let asked: Value = serde_json::from_str(&asked).unwrap();
    let id = asked["id"].as_str().unwrap();
    let given = checklist(&dir);
    for mark in ["x", "/", "!", ">", "|"] {
        let new = given.replace("[?]", &format!("[{mark}]"));
        let said = saving(&dir, "--preview", &given, &new);
        assert_eq!(
            said["errors"][0]["why"],
            "“Which db” is a question: [-] drops it, and only an answer finishes it",
            "{mark}"
        );
    }
    let said = saving(&dir, "--apply", &given, &given.replace("[?]", "[ ]"));
    assert_eq!(said["summary"], "Nothing changed");
    assert!(said_in(&said, "notes")[0].contains("stays a question"));
    let said = saving(&dir, "--apply", &given, &given.replace("[?]", "[~]"));
    assert_eq!(said["summary"], "Nothing changed");
    // Answered meanwhile, it isn't dropped.
    ok(&dir, &["answer", id, "-o", "1"]);
    let said = saving(&dir, "--apply", &given, &given.replace("[?]", "[-]"));
    assert_eq!(said["summary"], "Nothing changed");
    assert!(
        said_in(&said, "notes")[0].contains("changed meanwhile"),
        "{said}"
    );
    // Unticked, it is asked anew, which is said.
    let given = checklist(&dir);
    let said = saving(&dir, "--preview", &given, &given.replace("[x]", "[ ]"));
    assert_eq!(done_to(&said), ["reopened: Which db"]);
    assert_eq!(
        said_in(&said, "notes"),
        ["“Which db” is asked anew, and its answer goes"]
    );

    ok(&dir, &["undo"]);
    let given = checklist(&dir);
    let said = saving(&dir, "--apply", &given, &given.replace("[?]", "[-]"));
    assert_eq!(
        done_to(&said),
        ["dropped: Which db (a question nobody answered)"]
    );
    assert!(list(&dir).contains("- [-]"));
}

#[test]
fn what_a_checklist_cant_say_saves_nothing() {
    let dir = desk();
    let a = add(&dir, "Rotate tokens", &[]);
    ok(&dir, &["spaces", "--add", "docs"]);
    let other = ok(&dir, &["--space", "docs", "--json", "add", "Write"]);
    let other: Value = serde_json::from_str(&other).unwrap();
    let other = other["id"].as_str().unwrap();
    let given = checklist(&dir);
    let later = add(&dir, "Added since", &[]);
    let (before, n) = (list(&dir), entries(&dir));
    for (text, line, why) in [
        ("- New\nand more\n", 2, "it isn't a task"),
        ("- New\n\n---\n", 3, "it isn't a task"),
        ("- [y] New\n", 1, "[y] is no mark"),
        ("- [ ]\n", 1, "a task needs a title"),
        ("- [?] New\n", 1, "only a question shows as [?]"),
        (
            "- [x] New\n  - and this\n",
            2,
            "it is open, under what line 1 ticks off",
        ),
        (
            "- [-] New\n\t- [/] this\n",
            2,
            "it is open, under what line 1 ticks off",
        ),
        (
            &format!("- One  ^{a}\n- Two  ^{a}\n"),
            2,
            &format!("^{a} is on line 1 too"),
        ),
        ("- A typo  ^zzz\n", 1, "there is no task ^zzz"),
        (
            &format!("- Mine now  ^{other}\n"),
            1,
            &format!("^{other} is a task of “docs”"),
        ),
        (
            &format!("- Seen elsewhere  ^{later}\n"),
            1,
            &format!("^{later} wasn't in the text you were given"),
        ),
        ("", 0, "there is no task in it"),
        ("\n# Only a heading\n", 0, "there is no task in it"),
    ] {
        let said = saving(&dir, "--preview", &given, text);
        assert_eq!(said["errors"][0]["line"], line, "{text:?}: {said}");
        let told = said["errors"][0]["why"].as_str().unwrap();
        assert!(told.starts_with(why), "{text:?}: {told}");
        assert_eq!(done_to(&said), Vec::<String>::new());
        let (base, new) = (file(&dir, "base", &given), file(&dir, "new", text));
        let said = fails(&dir, &["edit", "--apply", &new, "--base", &base]);
        assert!(said.contains(why), "{text:?}: {said}");
    }
    // Every one of them at once, and not only the first.
    let said = saving(&dir, "--preview", &given, "plain\n- [q] x  ^zzz\n");
    assert_eq!(said["errors"].as_array().unwrap().len(), 3, "{said}");
    // A base that isn't one.
    let base = file(&dir, "base", "- [ ] Rotate tokens\n");
    let new = file(&dir, "new", "- New\n");
    let said = fails(&dir, &["edit", "--apply", &new, "--base", &base]);
    assert!(
        said.contains("the base isn't a text Herdbook gave"),
        "{said}"
    );
    assert!(fails(&dir, &["edit", "--apply", &new]).contains("--base"));
    assert_eq!((list(&dir), entries(&dir)), (before, n));

    // A heading is no task, and is said to be left out.
    let headed = format!("## Later\n{given}- New\n");
    let said = saving(&dir, "--preview", &given, &headed);
    assert_eq!(done_to(&said), ["added: New"]);
    assert_eq!(
        said_in(&said, "notes"),
        ["1 heading is left out: a heading isn't a task"]
    );
}

#[test]
fn saving_only_does_what_the_preview_said() {
    let dir = desk();
    let a = add(&dir, "Rotate tokens", &[]);
    let b = add(&dir, "Write docs", &[]);
    let c = add(&dir, "Tell the team", &[]);
    let given = checklist(&dir);
    // Tasks under new ones: their IDs are others in the preview than when saved.
    let new = format!(
        "- Before\n  - [ ] Write docs  ^{b}\n- [ ] Rotate tokens  ^{a}\n\
         - After\n  - [ ] Tell the team  ^{c}\n  - New too\n"
    );
    let preview = saving(&dir, "--preview", &given, &new);
    let stamp = preview["stamp"].as_str().unwrap().to_string();
    let (base, text) = (file(&dir, "base", &given), file(&dir, "new", &new));
    let apply = |dir: &TempDir| {
        let args = [
            "edit", "--apply", &text, "--base", &base, "--expect", &stamp,
        ];
        raw(dir, &args)
    };
    ok(&dir, &["rm", &c]);
    let n = entries(&dir);
    let out = apply(&dir);
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("changed since the preview"),
        "{out:?}"
    );
    assert_eq!(entries(&dir), n);
    ok(&dir, &["undo"]);
    let out = apply(&dir);
    assert!(out.status.success(), "{out:?}");
    assert!(list(&dir).contains("- [ ] Before"), "{}", list(&dir));
}

/// `herdbook edit` with this for an editor.
fn in_editor(dir: &TempDir, script: &str) -> Output {
    let editor = file(dir, "editor.sh", script);
    command(dir, &["--space", "auth", "edit"])
        .env_remove("VISUAL")
        .env("EDITOR", format!("sh {editor}"))
        .env("TMPDIR", dir.path())
        // The tests have no terminal, which an editor otherwise needs.
        .env("HERDBOOK_EDITOR_WITHOUT_TERMINAL", "1")
        .output()
        .unwrap()
}

fn left_in(dir: &TempDir) -> usize {
    let files = std::fs::read_dir(dir.path()).unwrap().flatten();
    let kept = |name: &str| name.starts_with("herdbook-");
    files
        .filter(|f| kept(&f.file_name().to_string_lossy()))
        .count()
}

#[test]
fn a_checklist_opens_in_an_editor() {
    let dir = desk();
    add(&dir, "Rotate tokens", &[]);
    let n = entries(&dir);
    let out = in_editor(&dir, "echo '- [ ] From the editor' >> \"$1\"\n");
    assert!(out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout).starts_with("1 added\n"),
        "{out:?}"
    );
    assert!(list(&dir).contains("From the editor"));
    assert_eq!((entries(&dir), left_in(&dir)), (n + 1, 0));

    let out = in_editor(&dir, "exit 0\n");
    assert_eq!(String::from_utf8_lossy(&out.stdout), "Nothing changed\n");
    assert_eq!((entries(&dir), left_in(&dir)), (n + 1, 0));

    // It failed: nothing is saved, and the text is kept.
    let out = in_editor(&dir, "echo '- More' >> \"$1\"; exit 1\n");
    assert!(!out.status.success());
    assert_eq!((entries(&dir), left_in(&dir)), (n + 1, 1));

    let out = in_editor(&dir, "echo 'no task' >> \"$1\"\n");
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success());
    assert!(said.contains("line 4: it isn't a task"), "{said}");
    // As it says, it can be fixed and saved.
    let how = said.lines().last().unwrap().split(' ').collect::<Vec<_>>();
    assert_eq!(how[..3], ["herdbook", "edit", "--apply"], "{said}");
    let text = std::fs::read_to_string(how[3]).unwrap();
    std::fs::write(how[3], text.replace("no task", "- A task")).unwrap();
    ok(&dir, &how[1..]);
    assert!(list(&dir).contains("A task"));

    let none = command(&dir, &["--space", "auth", "edit"])
        .env_remove("VISUAL")
        .env_remove("EDITOR")
        .env("HERDBOOK_EDITOR_WITHOUT_TERMINAL", "1")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&none.stderr).contains("VISUAL or EDITOR"));
}

// An agent's shell would be stuck in it.
#[test]
fn no_editor_starts_without_a_terminal() {
    let dir = desk();
    add(&dir, "Rotate tokens", &[]);
    let n = entries(&dir);
    let started = dir.path().join("started");
    let out = command(&dir, &["--space", "auth", "edit"])
        .env_remove("VISUAL")
        .env("EDITOR", format!("touch '{}'", started.display()))
        .env_remove("HERDBOOK_EDITOR_WITHOUT_TERMINAL")
        .env("TMPDIR", dir.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{out:?}");
    assert!(!started.exists(), "the editor was started");
    assert!(said.contains("needs a terminal"), "{said}");
    assert!(
        said.contains("herdbook edit --print") && said.contains("--apply"),
        "{said}"
    );
    assert_eq!((entries(&dir), left_in(&dir)), (n, 0));
}

#[test]
fn an_unsaved_text_of_the_panel_stays_until_it_is_saved_or_thrown_away() {
    let dir = desk();
    add(&dir, "Rotate tokens", &[]);
    let open = || {
        let out = ok(&dir, &["--space", "auth", "--json", "edit", "--open"]);
        serde_json::from_str::<Value>(&out).unwrap()
    };
    let unsaved = || {
        let out = ok(&dir, &["--space", "auth", "--json", "list"]);
        let read: Value = serde_json::from_str(&out).unwrap();
        read["spaces"][0]["draft"] == true
    };
    let first = open();
    let draft = first["draft"].as_str().unwrap().to_string();
    let base = first["base"].as_str().unwrap().to_string();
    assert_eq!(first["resumed"], false);
    assert!(
        first["text"]
            .as_str()
            .unwrap()
            .starts_with("- [ ] Rotate tokens  ^")
    );
    assert!(!unsaved(), "nothing is changed yet");
    // Nothing that looks for Markdown or for tasks by their name finds it.
    assert!(
        draft.ends_with(".draft") && base.ends_with(".base"),
        "{draft}"
    );
    assert!(draft.contains("/herdbook/drafts/"), "{draft}");

    // While it is as it was given, a newer list is given instead.
    add(&dir, "Write it down", &[]);
    assert!(open()["text"].as_str().unwrap().contains("Write it down"));

    std::fs::write(&draft, "- [ ] Half a th\n").unwrap();
    assert!(unsaved());
    add(&dir, "From an agent", &[]);
    let again = open();
    assert_eq!(again["resumed"], true);
    assert_eq!(again["text"], "- [ ] Half a th\n");

    ok(&dir, &["--space", "auth", "edit", "--discard"]);
    assert!(!unsaved());
    assert!(!std::path::Path::new(&draft).exists() && !std::path::Path::new(&base).exists());
    ok(&dir, &["--space", "auth", "edit", "--discard"]);

    // Saved, it is gone too.
    let first = open();
    let text = first["text"].as_str().unwrap();
    std::fs::write(&draft, format!("{text}- [ ] One more\n")).unwrap();
    ok(&dir, &["edit", "--apply", &draft, "--base", &base]);
    assert!(list(&dir).contains("One more"));
    assert!(!unsaved());
    assert!(!std::path::Path::new(&draft).exists() && !std::path::Path::new(&base).exists());

    // A file of your own that is applied stays.
    let given = checklist(&dir);
    let (base, new) = (
        file(&dir, "list.base", &given),
        file(&dir, "list.draft", &given),
    );
    ok(&dir, &["edit", "--apply", &new, "--base", &base]);
    assert!(std::path::Path::new(&base).exists() && std::path::Path::new(&new).exists());
}

#[test]
fn a_long_checklist_can_be_pasted_and_changed() {
    let dir = desk();
    let given = checklist(&dir);
    let pasted: String = (0..1_000)
        .map(|i| {
            let indent = "  ".repeat(usize::from(i % 10 != 0));
            format!("{indent}- Task {i}\n")
        })
        .collect();
    let start = std::time::Instant::now();
    let done = saving(&dir, "--apply", &given, &pasted);
    assert_eq!(done["summary"], "1000 added");
    let given = checklist(&dir);
    assert_eq!(given.lines().count(), 1_001);
    // Turned around, every third one ticked off, and a tenth of them gone.
    let mut groups: Vec<Vec<&str>> = Vec::new();
    for line in given.lines().skip(1) {
        if line.starts_with('-') {
            groups.push(Vec::new());
        }
        groups.last_mut().unwrap().push(line);
    }
    let new: String = (groups.iter().rev().skip(10))
        .flat_map(|g| g.iter().enumerate())
        .map(|(i, line)| match i % 3 {
            1 => line.replace("[ ]", "[x]") + "\n",
            _ => format!("{line}\n"),
        })
        .collect();
    let done = saving(&dir, "--apply", &given, &new);
    let changes = done_to(&done);
    let count = |kind: &str| changes.iter().filter(|c| c.starts_with(kind)).count();
    assert_eq!((count("removed"), count("finished")), (100, 270));
    assert_eq!(checklist(&dir).lines().count(), 901);
    // Far from what a person would notice, even on a busy computer.
    assert!(start.elapsed() < std::time::Duration::from_secs(60));
}

// ---- agents that listen

/// The program of an agent: a process of its own, as `hc get` names it.
#[cfg(unix)]
struct Program(std::process::Child);

#[cfg(unix)]
impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[cfg(unix)]
impl Herdr {
    /// Herdr with agents in t2 and t4, called builder and lead, and a shell in
    /// t3. `hc` says which program is in front in a terminal, and each thing it
    /// is told to type is kept.
    fn with_listeners() -> Self {
        let it = Self::new();
        it.program(
            "hc",
            r#"cd "$(dirname "$0")"
if [ "$1" = get ]; then echo "$4" >> asked; cat "get-$4" 2>/dev/null || exit 3
else printf '%s\001' "$*" >> sent; fi"#,
        );
        it.sees(&[("t2", "builder"), ("t4", "lead")]);
        ok(&it.dir, &["spaces", "--add", "auth"]);
        it
    }

    /// Who Herdr sees in the space, by terminal and pane name.
    fn sees(&self, agents: &[(&str, &str)]) {
        let all: Vec<_> = agents
            .iter()
            .map(|(t, name)| json!({ "terminal": t, "app": "codex", "name": name }))
            .chain([json!({ "terminal": "t3", "app": null, "name": null })])
            .collect();
        let ls =
            json!({ "spaces": [{ "id": "sp2", "name": "auth", "tabs": [{ "terminals": all }] }] });
        self.program("herdr-app", &format!("cat <<'LS'\n{ls}\nLS"));
    }

    fn front(&self, terminal: &str, pid: u32) {
        let said = json!({ "state": "live", "foreground": { "pid": pid } });
        std::fs::write(
            self.bin.path().join(format!("get-{terminal}")),
            said.to_string(),
        )
        .unwrap();
    }

    /// Starts an agent's program in a terminal.
    fn runs(&self, terminal: &str) -> Program {
        let child = Command::new("sleep").arg("600").spawn().unwrap();
        self.front(terminal, child.id());
        Program(child)
    }

    /// Who Herdr sees in the space, by terminal and the name of its tab: nobody
    /// has named their pane.
    fn sees_tabs(&self, agents: &[(&str, &str)]) {
        let tabs: Vec<_> = agents
            .iter()
            .map(|(t, tab)| json!({ "name": tab, "terminals": [{ "terminal": t, "app": "codex", "name": null }] }))
            .collect();
        let ls = json!({ "spaces": [{ "id": "sp2", "name": "auth", "tabs": tabs }] });
        self.program("herdr-app", &format!("cat <<'LS'\n{ls}\nLS"));
    }

    /// What was typed, one message each.
    fn messages(&self) -> Vec<String> {
        self.sent()
            .split_terminator('\u{1}')
            .map(String::from)
            .collect()
    }

    fn heard(&self, count: usize) -> Vec<String> {
        self.until("a message", |h| h.messages().len() >= count);
        self.messages()
    }

    /// How often `hc` has been asked who is in a terminal.
    fn asked(&self) -> usize {
        let asked = std::fs::read_to_string(self.bin.path().join("asked"));
        asked.unwrap_or_default().lines().count()
    }

    /// Does something after which nothing may be typed. Long enough for the
    /// courier to have decided, if it was going to look at all.
    fn silent(&self, what: impl FnOnce()) {
        let before = self.messages();
        what();
        std::thread::sleep(std::time::Duration::from_millis(2_500));
        assert_eq!(self.messages(), before);
    }

    fn task(&self, title: &str) -> String {
        let made: Value = serde_json::from_str(&self.you(&["--json", "add", title])).unwrap();
        made["id"].as_str().unwrap().to_string()
    }

    fn assign(&self, id: &str, name: &str) {
        self.you(&["assign", id, name]);
    }

    fn listeners(&self) -> Vec<Value> {
        let who: Value =
            serde_json::from_str(&self.run(None, &["--json", "listen", "who"])).unwrap();
        who["listeners"].as_array().unwrap().clone()
    }
}

#[cfg(unix)]
fn message(terminal: &str, tasks: &[(&str, &str)]) -> String {
    let tags: Vec<_> = (tasks.iter())
        .map(|(id, words)| format!("<herdbook task=\"{id}\">{words}</herdbook>"))
        .collect();
    format!("send -- {terminal} {}", tags.join("\n"))
}

#[cfg(unix)]
#[test]
fn assigning_alone_sends_nothing() {
    let herdr = Herdr::with_listeners();
    let _builder = herdr.runs("t2");
    let id = herdr.task("Rotate tokens");
    herdr.silent(|| herdr.assign(&id, "auth/builder"));
    assert_eq!(herdr.asked(), 0, "nobody listens, so Herdr isn't asked");
}

#[cfg(unix)]
#[test]
fn an_agent_that_listens_hears_what_is_assigned_and_taken_away() {
    let herdr = Herdr::with_listeners();
    let _builder = herdr.runs("t2");
    let old = herdr.task("Read the old code");
    herdr.assign(&old, "auth/builder");
    let finished = herdr.task("Set it up");
    herdr.assign(&finished, "auth/builder");
    herdr.you(&["done", &finished]);

    let said = herdr.run(Some("t2"), &["listen"]);
    assert!(
        said.starts_with("You are listening as auth/builder:"),
        "{said}"
    );
    // Also what was its before, so that it knows where it starts.
    assert!(said.contains("Read the old code"), "{said}");
    assert!(!said.contains("Set it up"), "{said}");
    assert_eq!(herdr.listeners()[0]["name"], "auth/builder");

    let id = herdr.task("Rotate tokens");
    herdr.silent(|| {
        herdr.you(&["start", &id]);
    });
    herdr.assign(&id, "auth/builder");
    let heard = herdr.heard(1);
    assert_eq!(
        heard,
        [message(
            "t2",
            &[(&id, "Assigned to you: “Rotate tokens” (in progress)")]
        )]
    );

    // Undo takes it back, and it hears that.
    herdr.you(&["undo"]);
    assert_eq!(
        herdr.heard(2)[1],
        message("t2", &[(&id, "Taken from you: “Rotate tokens”")])
    );
    herdr.you(&["redo"]);
    herdr.heard(3);
    // Another agent's word is told apart from the person's.
    herdr.run(Some("t4"), &["assign", &id, "auth/lead"]);
    assert_eq!(
        herdr.heard(4)[3],
        message(
            "t2",
            &[(
                &id,
                "Taken from you by the agent auth/lead: “Rotate tokens”"
            )]
        )
    );
    herdr.you(&["rm", &old]);
    assert_eq!(
        herdr.heard(5)[4],
        message(
            "t2",
            &[(&old, "Deleted, so no longer yours: “Read the old code”")]
        )
    );
}

/// Two assignments that nobody could be told of at once are told together, and
/// so is what one command takes back.
#[cfg(unix)]
#[test]
fn what_happened_meanwhile_is_one_message() {
    let herdr = Herdr::with_listeners();
    let _builder = herdr.runs("t2");
    herdr.run(Some("t2"), &["listen"]);
    let (a, b) = (herdr.task("Rotate tokens"), herdr.task("Write it down"));

    // Busy: a dialog is open, say.
    herdr.program(
        "hc",
        r#"cd "$(dirname "$0")"
if [ "$1" = get ]; then echo "$4" >> asked; cat "get-$4"; else exit 9; fi"#,
    );
    herdr.assign(&a, "auth/builder");
    herdr.until("tried", |h| h.asked() > 1);
    herdr.assign(&b, "auth/builder");
    herdr.program(
        "hc",
        r#"cd "$(dirname "$0")"
if [ "$1" = get ]; then echo "$4" >> asked; cat "get-$4"; else printf '%s\001' "$*" >> sent; fi"#,
    );
    let both = message(
        "t2",
        &[
            (&a, "Assigned to you: “Rotate tokens”"),
            (&b, "Assigned to you: “Write it down”"),
        ],
    );
    assert_eq!(herdr.heard(1), [both]);

    herdr.you(&["undo", "--run"]);
    let heard = herdr.heard(2);
    assert_eq!(heard.len(), 2);
    assert!(
        heard[1].contains("Deleted, so no longer yours: “Rotate tokens”"),
        "{heard:?}"
    );
    assert!(heard[1].contains("“Write it down”"), "{heard:?}");
}

#[cfg(unix)]
#[test]
fn nobody_hears_of_what_they_did_themselves() {
    let herdr = Herdr::with_listeners();
    let _builder = herdr.runs("t2");
    herdr.run(Some("t2"), &["listen"]);
    let (a, b) = (herdr.task("Rotate tokens"), herdr.task("Write it down"));
    herdr.silent(|| {
        herdr.run(Some("t2"), &["assign", &a, "auth/builder"]);
        // Also under another name, from its own terminal.
        herdr.run(
            Some("t2"),
            &["--as", "auth/other", "assign", &b, "auth/builder"],
        );
        herdr.run(Some("t2"), &["assign", &b]);
    });
    // It does know that the first is its own.
    herdr.assign(&a, "you");
    assert_eq!(
        herdr.heard(1),
        [message("t2", &[(&a, "Taken from you: “Rotate tokens”")])]
    );
}

#[cfg(unix)]
#[test]
fn a_task_that_waited_can_start() {
    let herdr = Herdr::with_listeners();
    let _builder = herdr.runs("t2");
    herdr.run(Some("t2"), &["listen"]);
    let (deploy, review) = (herdr.task("Deploy"), herdr.task("Review"));
    herdr.you(&["wait-for", &deploy, &review]);
    herdr.assign(&deploy, "auth/builder");
    let waits = format!("It waits for “Review” ^{review}.");
    assert_eq!(
        herdr.heard(1),
        [message(
            "t2",
            &[(&deploy, &format!("Assigned to you: “Deploy”\n{waits}"))]
        )]
    );
    herdr.you(&["done", &review]);
    assert_eq!(
        herdr.heard(2)[1],
        message("t2", &[(&deploy, "Can start now: “Deploy”")])
    );
    // Reopened by mistake, or undone: the agent may have started on it.
    herdr.you(&["undo"]);
    assert_eq!(
        herdr.heard(3)[2],
        message(
            "t2",
            &[(&deploy, &format!("Has to wait again: “Deploy”\n{waits}"))]
        )
    );
    // What it finishes itself it needn't hear about.
    herdr.silent(|| {
        herdr.run(Some("t2"), &["done", &review]);
    });
    // Parked while it waits, it has nothing to start.
    herdr.you(&["reopen", &review]);
    herdr.heard(4);
    herdr.you(&["status", &deploy, "parked"]);
    herdr.silent(|| {
        herdr.you(&["done", &review]);
    });
    herdr.you(&["status", &deploy, "todo"]);
    assert_eq!(
        herdr.heard(5)[4],
        message("t2", &[(&deploy, "Can start now: “Deploy”")])
    );
}

/// Typed into a shell, a message would run as a command. And another agent in
/// the same terminal didn't ask.
#[cfg(unix)]
#[test]
fn nothing_goes_to_an_agent_that_has_ended() {
    let herdr = Herdr::with_listeners();
    let builder = herdr.runs("t2");
    herdr.run(Some("t2"), &["listen"]);
    drop(builder);
    // The next one is started in the same terminal, under the same name.
    let _next = herdr.runs("t2");
    let id = herdr.task("Rotate tokens");
    herdr.silent(|| herdr.assign(&id, "auth/builder"));
    assert_eq!(herdr.listeners(), Vec::<Value>::new());

    // Ended with nothing after it, or with its terminal.
    let builder = herdr.runs("t2");
    herdr.run(Some("t2"), &["listen"]);
    drop(builder);
    assert_eq!(herdr.listeners(), Vec::<Value>::new());
    let _builder = herdr.runs("t2");
    herdr.run(Some("t2"), &["listen"]);
    std::fs::remove_file(herdr.bin.path().join("get-t2")).unwrap();
    herdr.silent(|| herdr.assign(&id, "you"));
    assert_eq!(herdr.listeners(), Vec::<Value>::new());
}

/// An editor the agent opened, or a shell while it is put aside.
#[cfg(unix)]
#[test]
fn a_message_waits_while_something_else_is_in_front() {
    let herdr = Herdr::with_listeners();
    let builder = herdr.runs("t2");
    herdr.run(Some("t2"), &["listen"]);
    let id = herdr.task("Rotate tokens");
    let other = Command::new("sleep").arg("600").spawn().unwrap();
    let other = Program(other);
    herdr.front("t2", other.0.id());
    herdr.silent(|| herdr.assign(&id, "auth/builder"));
    assert_eq!(herdr.listeners().len(), 1);
    herdr.front("t2", builder.0.id());
    assert_eq!(
        herdr.heard(1),
        [message("t2", &[(&id, "Assigned to you: “Rotate tokens”")])]
    );
}

#[cfg(unix)]
#[test]
fn nothing_is_sent_where_it_is_not_certain_who_is_meant() {
    let herdr = Herdr::with_listeners();
    let _builder = herdr.runs("t2");
    let _lead = herdr.runs("t4");
    herdr.run(Some("t2"), &["listen"]);
    let id = herdr.task("Rotate tokens");

    // Two go by the same name, and only one of them listens.
    herdr.sees(&[("t2", "builder"), ("t4", "builder")]);
    herdr.silent(|| herdr.assign(&id, "auth/builder"));
    let who = herdr.listeners();
    assert_eq!(who[0]["reachable"], false);
    assert_eq!(
        who[0]["why"],
        "another agent is called auth/builder too. It takes a pane name of its own, and then `herdbook listen` again"
    );
    let said = herdr.run(Some("t2"), &["listen"]);
    assert!(said.contains("But nothing can be sent for now"), "{said}");

    // Both listen.
    herdr.run(Some("t4"), &["listen"]);
    herdr.silent(|| herdr.assign(&id, "you"));
    herdr.run(Some("t4"), &["listen", "off"]);

    // Its pane was renamed. Nobody else has the old name, so that is certain,
    // and it knows that the task is its.
    herdr.sees(&[("t2", "reviewer"), ("t4", "lead")]);
    herdr.silent(|| herdr.assign(&id, "auth/builder"));
    let who = herdr.listeners();
    assert_eq!(who[0]["name"], "auth/reviewer");
    assert_eq!(who[0]["reachable"], true);

    // And back.
    herdr.sees(&[("t2", "builder"), ("t4", "lead")]);
    assert_eq!(herdr.listeners()[0]["name"], "auth/builder");
    // It was listed as its own when it listened again, so it hears that it
    // isn't any more, with the next thing.
    herdr.silent(|| {
        herdr.you(&["importance", &id, "high"]);
    });
    herdr.assign(&id, "you");
    assert_eq!(
        herdr.heard(1),
        [message("t2", &[(&id, "Taken from you: “Rotate tokens”")])]
    );
}

#[cfg(unix)]
#[test]
fn an_agent_can_stop_listening() {
    let herdr = Herdr::with_listeners();
    let _builder = herdr.runs("t2");
    let said = herdr.run(Some("t2"), &["--json", "listen"]);
    let said: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(said["listening"], true);
    assert_eq!(said["as"], "auth/builder");
    assert_eq!(said["tasks"], json!([]));
    let who = herdr.run(None, &["listen", "who"]);
    assert_eq!(who, "auth/builder  in t2\n");

    assert_eq!(
        herdr.run(Some("t2"), &["listen", "off"]),
        "You don't listen any more\n"
    );
    assert_eq!(
        herdr.run(Some("t2"), &["listen", "off"]),
        "You weren't listening\n"
    );
    assert_eq!(herdr.run(None, &["listen", "who"]), "Nobody is listening\n");
    let id = herdr.task("Rotate tokens");
    herdr.silent(|| herdr.assign(&id, "auth/builder"));
}

#[cfg(unix)]
#[test]
fn only_an_agent_in_a_herdr_terminal_can_listen() {
    let herdr = Herdr::with_listeners();
    let _builder = herdr.runs("t2");
    let no = |terminal: Option<&str>, args: &[&str]| {
        let out = herdr.command(terminal, args).output().unwrap();
        assert!(!out.status.success(), "{out:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    assert!(no(None, &["listen"]).contains("in a Herdr terminal"));
    assert!(no(None, &["listen", "off"]).contains("in a Herdr terminal"));
    // A shell, whatever it calls itself.
    let shell = no(Some("t3"), &["--as", "auth/script", "listen"]);
    assert!(shell.contains("no agent in this terminal"), "{shell}");
    assert!(no(Some("t2"), &["--as", "you", "listen"]).contains("for agents"));
    // Herdr doesn't say what runs there.
    std::fs::write(herdr.bin.path().join("get-t2"), r#"{"state":"live"}"#).unwrap();
    assert!(no(Some("t2"), &["listen"]).contains("doesn't say what runs"));
    assert_eq!(herdr.listeners(), Vec::<Value>::new());

    // A name of its own choosing is one that Herdr doesn't know.
    let _builder = herdr.runs("t2");
    herdr.run(Some("t2"), &["--as", "auth/reviewer", "listen"]);
    let id = herdr.task("Rotate tokens");
    herdr.assign(&id, "auth/reviewer");
    assert_eq!(
        herdr.heard(1),
        [message("t2", &[(&id, "Assigned to you: “Rotate tokens”")])]
    );
}

/// Who listens isn't part of the list, so going back to a backup keeps it, and
/// says what that changed.
#[cfg(unix)]
#[test]
fn a_backup_leaves_listening_as_it_is() {
    let herdr = Herdr::with_listeners();
    let _builder = herdr.runs("t2");
    // Copied by the first change of the day, before anything was in it.
    let id = herdr.task("Rotate tokens");
    herdr.run(Some("t2"), &["listen"]);
    herdr.assign(&id, "auth/builder");
    herdr.heard(1);
    let days: Value = serde_json::from_str(&herdr.you(&["--json", "backups"])).unwrap();
    let day = days["backups"][0]["day"].as_str().unwrap().to_string();
    herdr.you(&["restore", &day, "--yes"]);
    assert_eq!(
        herdr.heard(2)[1],
        message(
            "t2",
            &[(&id, "Deleted, so no longer yours: “Rotate tokens”")]
        )
    );
    assert_eq!(herdr.listeners().len(), 1);
}

// ---- the copy as Markdown

/// A file in the list's folder, or nothing.
fn read(dir: &TempDir, file: &str) -> Option<String> {
    std::fs::read_to_string(dir.path().join(file)).ok()
}

fn copy(dir: &TempDir, file: &str) -> String {
    read(dir, file).unwrap_or_else(|| panic!("there is no {file}"))
}

/// The same, without the line that says what it is.
fn under(dir: &TempDir, file: &str) -> String {
    let text = copy(dir, file);
    let (first, rest) = text.split_once('\n').unwrap();
    assert!(first.starts_with("<!-- herdbook copy of "), "{first}");
    assert!(first.contains("Edits here are not picked up"), "{first}");
    rest.to_string()
}

/// Which file is at this name: another one after it was written.
fn file_id(dir: &TempDir, file: &str) -> u64 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(dir.path().join(file)).unwrap().ino()
}

fn space_id(dir: &TempDir, name: &str) -> String {
    let all: Value = serde_json::from_str(&ok(dir, &["--json", "spaces"])).unwrap();
    let mut all = all.as_array().unwrap().iter();
    let space = all.find(|s| s["name"] == name).unwrap();
    space["id"].as_str().unwrap().to_string()
}

fn add_in(dir: &TempDir, space: &str, title: &str, more: &[&str]) -> String {
    let args = [&["--space", space, "--json", "add", title], more].concat();
    let made: Value = serde_json::from_str(&ok(dir, &args)).unwrap();
    made["id"].as_str().unwrap().to_string()
}

/// What the change said, if it said that something is wrong.
fn warned(dir: &TempDir, args: &[&str]) -> String {
    let args = [&["--json"], args].concat();
    let done: Value = serde_json::from_str(&ok(dir, &args)).unwrap();
    done["warning"].as_str().unwrap_or_default().to_string()
}

#[test]
fn each_project_has_a_copy_of_its_list_as_markdown() {
    use std::os::unix::fs::PermissionsExt;
    let dir = desk();
    ok(&dir, &["spaces", "--add", "api", "--under", "auth"]);
    ok(&dir, &["spaces", "--add", "web"]);
    let a = add_in(&dir, "auth", "Rotate tokens", &["--text", "Why\n\n- so"]);
    let b = add_in(&dir, "auth", "Keep the old one", &["--under", &a]);
    let c = add_in(&dir, "api", "Refresh route", &["--label", "docs"]);
    add_in(&dir, "web", "Sign-in page", &[]);
    let asked = ok(
        &dir,
        &[
            "--space",
            "api",
            "--as",
            "api/builder",
            "--json",
            "ask",
            "How long may it live?",
            "-o",
            "A week: simple",
            "-o",
            "A day",
            "--recommend",
            "2",
        ],
    );
    let asked: Value = serde_json::from_str(&asked).unwrap();
    let q = asked["id"].as_str().unwrap();
    ok(&dir, &["assign", &b, "auth/builder"]);
    ok(&dir, &["status", &b, "waiting"]);
    ok(&dir, &["wait-for", &c, &a]);

    // As `list` prints them, and each space under its name. The project's own
    // space is first.
    let listed = |space: &str| ok(&dir, &["--space", space, "list"]);
    let want = format!("\n{}\n{}", listed("auth"), listed("api"));
    assert_eq!(under(&dir, "auth/tasks.md"), want);
    assert_eq!(under(&dir, "web/tasks.md"), format!("\n{}", listed("web")));
    assert!(copy(&dir, "auth/tasks.md").contains(&format!("waits:{a}")));
    // What a task says, and what a question asks, as `show` prints it.
    for id in [&a, q] {
        let shown = ok(&dir, &["show", id]);
        assert_eq!(
            under(&dir, &format!("auth/notes/{id}.md")),
            format!("\n{shown}")
        );
    }
    assert!(copy(&dir, &format!("auth/notes/{a}.md")).contains("Holds up:"));
    assert!(copy(&dir, &format!("auth/notes/{q}.md")).contains("2. A day (recommended)"));
    ok(&dir, &["answer", q, "-o", "1", "Longer later"]);
    let answered = copy(&dir, &format!("auth/notes/{q}.md"));
    assert!(answered.contains("Note: Longer later"), "{answered}");
    // A line says it all of one without a text.
    assert_eq!(read(&dir, &format!("auth/notes/{b}.md")), None);
    assert_eq!(read(&dir, &format!("auth/notes/{c}.md")), None);

    // Only you read it, as the backups.
    let mode = |path: &str| {
        let of = std::fs::metadata(dir.path().join(path)).unwrap();
        of.permissions().mode() & 0o777
    };
    assert_eq!(mode("auth"), 0o700);
    assert_eq!(mode("auth/notes"), 0o700);
    assert_eq!(mode("auth/tasks.md"), 0o600);
    assert_eq!(mode(&format!("auth/notes/{a}.md")), 0o600);
    // Nothing half done is left.
    let names: Vec<_> = (std::fs::read_dir(dir.path().join("auth")).unwrap())
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
}

#[test]
fn only_what_reads_otherwise_is_written() {
    let dir = desk();
    ok(&dir, &["spaces", "--add", "web"]);
    let a = add_in(&dir, "auth", "Rotate tokens", &["--text", "One"]);
    let b = add_in(&dir, "auth", "Write it down", &["--text", "Two"]);
    add_in(&dir, "web", "Sign-in page", &[]);
    let note = |id: &str| format!("auth/notes/{id}.md");
    let now = |dir: &TempDir| {
        ["auth/tasks.md", "web/tasks.md", &note(&a), &note(&b)].map(|f| file_id(dir, f))
    };

    // A text changes, and no line: only its note.
    let was = now(&dir);
    ok(&dir, &["edit", &a, "--text", "Another"]);
    let is = now(&dir);
    assert_eq!([is[0], is[1], is[3]], [was[0], was[1], was[3]]);
    assert_ne!(is[2], was[2]);
    assert!(copy(&dir, &note(&a)).ends_with("Another\n"));

    // A status is on the line, and on the line in the note.
    let was = now(&dir);
    ok(&dir, &["start", &b]);
    let is = now(&dir);
    assert_eq!([is[1], is[2]], [was[1], was[2]]);
    assert_ne!([is[0], is[3]], [was[0], was[3]]);

    // Nothing else is even looked at, or a list of thousands would be written
    // with every change. What is lost there stays lost until its task changes.
    std::fs::remove_file(dir.path().join("web/tasks.md")).unwrap();
    std::fs::remove_file(dir.path().join(note(&a))).unwrap();
    ok(&dir, &["done", &b]);
    assert_eq!(read(&dir, "web/tasks.md"), None);
    assert_eq!(read(&dir, &note(&a)), None);
    ok(&dir, &["undo"]);
    add_in(&dir, "web", "Another page", &[]);
    ok(&dir, &["start", &a]);
    assert!(read(&dir, "web/tasks.md").is_some() && read(&dir, &note(&a)).is_some());

    // What isn't in the list isn't in the copy.
    let was = now(&dir);
    ok(&dir, &["seen", "--all"]);
    ok(&dir, &["spaces", "--add", "empty"]);
    assert_eq!(now(&dir), was);
    assert_eq!(read(&dir, "empty/tasks.md"), None);
}

#[test]
fn the_copy_follows_what_a_change_does_elsewhere() {
    let dir = desk();
    ok(&dir, &["spaces", "--add", "web"]);
    let a = add_in(&dir, "auth", "Rotate tokens", &[]);
    let b = add_in(&dir, "web", "Sign-in page", &["--text", "Later"]);
    ok(&dir, &["wait-for", &b, &a]);
    let web = |dir: &TempDir| copy(dir, "web/tasks.md");
    let note = |dir: &TempDir| copy(dir, &format!("web/notes/{b}.md"));
    assert!(web(&dir).contains("waits:"));
    assert!(note(&dir).contains("Waits for:\n- [ ] Rotate"));

    // Finishing it in the other project lets this one go, and a new title is on
    // the line that this one's note has of it.
    ok(&dir, &["edit", &a, "Rotate all tokens"]);
    assert!(
        note(&dir).contains("Waits for:\n- [ ] Rotate all"),
        "{}",
        note(&dir)
    );
    // A note has the lines of others, and they say what those wait for.
    let c = add_in(&dir, "auth", "Ship it", &["--text", "Last"]);
    ok(&dir, &["wait-for", &c, &b]);
    let of_b = |dir: &TempDir| {
        let note = copy(dir, &format!("auth/notes/{c}.md"));
        let line = note.lines().find(|l| l.ends_with(&format!("^{b}")));
        line.unwrap().to_string()
    };
    assert!(of_b(&dir).contains(&format!("waits:{a}")), "{}", of_b(&dir));

    ok(&dir, &["done", &a]);
    assert!(!web(&dir).contains("waits:") && !note(&dir).contains("Waits for"));
    assert!(!of_b(&dir).contains("waits:"), "{}", of_b(&dir));
    ok(&dir, &["undo"]);
    ok(&dir, &["undo"]);
    ok(&dir, &["undo"]);
    assert!(web(&dir).contains("waits:") && note(&dir).contains("Waits for"));
    ok(&dir, &["rm", &a]);
    assert!(!note(&dir).contains("Waits for"));
    assert_eq!(read(&dir, "auth/tasks.md"), None, "it has no tasks now");
    assert!(!dir.path().join("auth").exists());
    ok(&dir, &["undo"]);
    assert!(web(&dir).contains("waits:"));
    assert!(copy(&dir, "auth/tasks.md").contains("Rotate all tokens"));

    // One that moves to another project takes its note along, and what is under
    // it too.
    let kid = add_in(&dir, "web", "The form", &["--under", &b, "--text", "Small"]);
    ok(&dir, &["--space", "auth", "move", &b]);
    for id in [&b, &kid] {
        assert!(read(&dir, &format!("auth/notes/{id}.md")).is_some(), "{id}");
        assert_eq!(read(&dir, &format!("web/notes/{id}.md")), None, "{id}");
    }
    assert!(copy(&dir, "auth/tasks.md").contains("  - [ ] The form"));
    assert!(!dir.path().join("web").exists());
    ok(&dir, &["undo"]);
    assert!(read(&dir, &format!("web/notes/{kid}.md")).is_some());
    assert_eq!(read(&dir, &format!("auth/notes/{kid}.md")), None);
}

/// Spaces as Herdr says they are, by its ids: name and parent.
fn sync(dir: &TempDir, spaces: &[(&str, &str, &str)]) {
    let all: Vec<_> = (spaces.iter())
        .map(|(id, name, parent)| json!({ "id": id, "name": name, "parent": parent }))
        .collect();
    ok(dir, &["spaces", "--sync", &json!(all).to_string()]);
}

#[test]
fn a_copy_goes_where_its_project_goes() {
    let dir = TempDir::new().unwrap();
    sync(&dir, &[("h1", "tide", ""), ("h2", "quay", "")]);
    let a = add_in(&dir, "h1", "Rotate tokens", &["--text", "One"]);
    add_in(&dir, "h2", "Paint it", &[]);
    assert!(read(&dir, "tide/tasks.md").is_some());

    // Another name, and the folder has another one. What isn't ours stays.
    std::fs::write(dir.path().join("tide/keep.txt"), "mine").unwrap();
    std::fs::write(dir.path().join("tide/notes/mine.md"), "mine").unwrap();
    let kept = file_id(&dir, "quay/tasks.md");
    sync(&dir, &[("h1", "ebb", "")]);
    assert!(copy(&dir, "ebb/tasks.md").contains("# ebb\n- [ ] Rotate"));
    assert!(copy(&dir, &format!("ebb/notes/{a}.md")).contains("One"));
    assert_eq!(read(&dir, "tide/tasks.md"), None);
    assert_eq!(read(&dir, &format!("tide/notes/{a}.md")), None);
    assert_eq!(copy(&dir, "tide/keep.txt"), "mine");
    assert_eq!(copy(&dir, "tide/notes/mine.md"), "mine");
    assert_eq!(file_id(&dir, "quay/tasks.md"), kept, "it didn't change");

    // A project that becomes a part of another has no copy of its own.
    sync(&dir, &[("h1", "ebb", "h2")]);
    assert!(!dir.path().join("ebb").exists());
    let quay = copy(&dir, "quay/tasks.md");
    assert!(
        quay.contains("# quay\n") && quay.contains("\n# ebb\n"),
        "{quay}"
    );
    assert!(read(&dir, &format!("quay/notes/{a}.md")).is_some());
    // And back out it has one again, and the other one none of its notes.
    sync(&dir, &[("h1", "ebb", "")]);
    assert!(read(&dir, &format!("ebb/notes/{a}.md")).is_some());
    assert_eq!(read(&dir, &format!("quay/notes/{a}.md")), None);
    assert!(!copy(&dir, "quay/tasks.md").contains("# ebb"));

    // The spaces as before write nothing.
    let was = ["ebb/tasks.md", "quay/tasks.md"].map(|f| file_id(&dir, f));
    sync(&dir, &[("h1", "ebb", ""), ("h2", "quay", "")]);
    assert_eq!(
        ["ebb/tasks.md", "quay/tasks.md"].map(|f| file_id(&dir, f)),
        was
    );
}

#[test]
fn somebody_elses_files_are_left_as_they_are() {
    let dir = desk();
    ok(&dir, &["spaces", "--add", "web"]);
    let auth = space_id(&dir, "auth");
    let outside = TempDir::new().unwrap();
    std::fs::create_dir_all(dir.path().join("auth")).unwrap();
    std::fs::write(dir.path().join("auth/tasks.md"), "# Mine\n- [ ] by hand\n").unwrap();
    // A link leads out of the folder, so nothing goes through it.
    std::os::unix::fs::symlink(outside.path(), dir.path().join("web")).unwrap();

    let args = ["--space", "auth", "add", "Rotate tokens", "--text", "One"];
    let said = warned(&dir, &args);
    assert!(said.contains("auth/tasks.md isn't Herdbook's"), "{said}");
    assert_eq!(copy(&dir, "auth/tasks.md"), "# Mine\n- [ ] by hand\n");
    let ours = format!("auth-{auth}");
    assert!(said.contains(&ours), "{said}");
    assert!(copy(&dir, &format!("{ours}/tasks.md")).contains("Rotate tokens"));
    assert!(!dir.path().join("auth/notes").exists());
    // Said when it happens, and not with every change after.
    assert_eq!(warned(&dir, &["--space", "auth", "add", "Another"]), "");

    let said = warned(&dir, &["--space", "web", "add", "Page"]);
    assert!(said.contains("web isn't Herdbook's"), "{said}");
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);

    // Nor in place of a note: one that isn't ours stays, also when its task's
    // text is gone.
    let id = add_in(&dir, "auth", "Third", &[]);
    std::fs::write(dir.path().join(format!("{ours}/notes/{id}.md")), "mine").unwrap();
    let said = warned(&dir, &["edit", &id, "--text", "Ours"]);
    assert!(
        said.contains(&format!("{id}.md isn't Herdbook's")),
        "{said}"
    );
    assert_eq!(copy(&dir, &format!("{ours}/notes/{id}.md")), "mine");
    ok(&dir, &["edit", &id, "--text", ""]);
    assert_eq!(copy(&dir, &format!("{ours}/notes/{id}.md")), "mine");

    // Nor through a link where the notes would be.
    let notes = dir.path().join(format!("{ours}/notes"));
    std::fs::rename(&notes, dir.path().join("set-aside")).unwrap();
    std::os::unix::fs::symlink(outside.path(), &notes).unwrap();
    let said = warned(&dir, &["--space", "auth", "add", "Fourth", "--text", "x"]);
    assert!(said.contains("notes isn't Herdbook's"), "{said}");
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
    std::fs::remove_file(&notes).unwrap();
    std::fs::rename(dir.path().join("set-aside"), &notes).unwrap();

    // All tasks gone: what is ours goes, theirs stays.
    ok(&dir, &["undo", "--run"]);
    assert_eq!(read(&dir, &format!("{ours}/tasks.md")), None);
    assert_eq!(copy(&dir, "auth/tasks.md"), "# Mine\n- [ ] by hand\n");
    assert_eq!(copy(&dir, &format!("{ours}/notes/{id}.md")), "mine");
}

#[test]
fn a_folder_has_a_name_whatever_the_project_is_called() {
    let dir = TempDir::new().unwrap();
    let long = "\u{5de}".repeat(200);
    let names = [
        "Sign in / out",
        "../..",
        "herdbook",
        "Herdbook.db",
        "auth",
        "AUTH",
        "auth",
        "a.b c",
        "\u{5de}\u{5e9}\u{5d9}\u{5de}\u{5d4}",
        &long,
    ];
    let mut all = Vec::new();
    for name in names {
        let said = ok(&dir, &["--json", "spaces", "--add", name]);
        let said: Value = serde_json::from_str(&said).unwrap();
        let id = (said.as_array().unwrap().iter())
            .map(|s| s["id"].as_str().unwrap().to_string())
            .find(|id| !all.contains(id))
            .unwrap();
        add_in(&dir, &id, &format!("Task of {id}"), &[]);
        all.push(id);
    }
    let report: Value = serde_json::from_str(&ok(&dir, &["--json", "markdown"])).unwrap();
    let copies = report["copies"].as_array().unwrap();
    assert_eq!(copies.len(), names.len(), "{report}");
    let mut folders = std::collections::HashSet::new();
    for copy in copies {
        let file = std::path::PathBuf::from(copy["file"].as_str().unwrap());
        let folder = file.parent().unwrap();
        assert_eq!(folder.parent().unwrap(), dir.path(), "{copy}");
        let low = folder.file_name().unwrap().to_string_lossy().to_lowercase();
        assert!(folders.insert(low), "two in one: {copy}");
        let id = copy["project"].as_str().unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains(&format!("Task of {id}")), "{text}");
    }
    // Nothing of ours is in Herdbook's own folder.
    assert_eq!(read(&dir, "herdbook/tasks.md"), None);
}

#[test]
fn a_copy_that_cannot_be_written_never_stops_a_change() {
    use std::os::unix::fs::PermissionsExt;
    let dir = desk();
    let a = add(&dir, "Rotate tokens", &["--text", "One"]);
    let lock = |mode| {
        let of = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(dir.path().join("auth/notes"), of).unwrap();
    };
    lock(0o500);
    let said = warned(&dir, &["edit", &a, "--text", "Two"]);
    assert!(said.contains("no copy of the list as Markdown"), "{said}");
    assert!(
        ok(&dir, &["show", &a]).contains("Two"),
        "the change is made"
    );
    // The panel hears it with the list, whoever made the change.
    let read = |dir: &TempDir| -> Value {
        serde_json::from_str(&ok(dir, &["--json", "list", "--all"])).unwrap()
    };
    let warning = read(&dir)["warning"].as_str().unwrap().to_string();
    assert!(warning.contains("no copy of the list"), "{warning}");

    // Once it can be written, all of it is, and nothing more is said.
    lock(0o700);
    assert_eq!(warned(&dir, &["--space", "auth", "add", "Another"]), "");
    assert!(copy(&dir, &format!("auth/notes/{a}.md")).contains("Two"));
    assert_eq!(read(&dir)["warning"], Value::Null);
}

#[test]
fn a_copy_is_never_older_than_the_list() {
    let dir = desk();
    let a = add(&dir, "Rotate tokens", &[]);
    // Another command is writing it, so the next one has to wait with its own.
    let turn = std::fs::File::create(dir.path().join("herdbook/markdown.lock")).unwrap();
    turn.lock().unwrap();
    let mut late = (command(&dir, &["--space", "auth", "add", "Late"]))
        // However busy the computer is, it must not give up here.
        .env("HERDBOOK_TURN_MS", "60000")
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    while !list(&dir).contains("Late") {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // And meanwhile the list changes again.
    let db = rusqlite::Connection::open(dir.path().join("herdbook.db")).unwrap();
    db.execute("update task set title = 'Renamed' where id = ?", [&a])
        .unwrap();
    drop(turn);
    assert!(late.wait().unwrap().success());
    assert_eq!(under(&dir, "auth/tasks.md"), format!("\n{}", list(&dir)));

    // Many at once leave the newest.
    let all: Vec<_> = (0..12)
        .map(|i| {
            let title = format!("Task {i}");
            (command(&dir, &["--space", "auth", "add", &title, "--text", "x"]))
                .env("HERDBOOK_TURN_MS", "60000")
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in all {
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), "");
    }
    assert_eq!(under(&dir, "auth/tasks.md"), format!("\n{}", list(&dir)));
}

#[test]
fn the_copy_can_be_written_anew() {
    let dir = TempDir::new().unwrap();
    assert_eq!(
        ok(&dir, &["markdown"]),
        "No project has a task, so there is nothing to copy\n"
    );
    sync(&dir, &[("h1", "tide", "")]);
    let a = add_in(&dir, "h1", "Rotate tokens", &["--text", "One"]);
    // All of it gets lost, and what was noted about where it was.
    std::fs::remove_dir_all(dir.path().join("tide")).unwrap();
    let said = ok(&dir, &["markdown"]);
    assert_eq!(
        said,
        format!("{}\n", dir.path().join("tide/tasks.md").display())
    );
    assert!(copy(&dir, &format!("tide/notes/{a}.md")).contains("One"));

    // A note that went astray, and a copy that was left behind.
    std::fs::remove_file(dir.path().join(format!("tide/notes/{a}.md"))).unwrap();
    std::fs::write(
        dir.path().join("tide/notes/gone.md"),
        "<!-- herdbook copy of task gone. -->\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("old/notes")).unwrap();
    let old = copy(&dir, "tide/tasks.md");
    std::fs::write(dir.path().join("old/tasks.md"), &old).unwrap();
    std::fs::write(dir.path().join("old/notes/gone.md"), "mine").unwrap();
    std::fs::create_dir_all(dir.path().join("mine")).unwrap();
    std::fs::write(dir.path().join("mine/tasks.md"), "mine").unwrap();
    ok(&dir, &["markdown"]);
    assert!(copy(&dir, &format!("tide/notes/{a}.md")).contains("One"));
    assert_eq!(read(&dir, "tide/notes/gone.md"), None);
    assert_eq!(read(&dir, "old/tasks.md"), None);
    assert_eq!(copy(&dir, "old/notes/gone.md"), "mine");
    assert_eq!(copy(&dir, "mine/tasks.md"), "mine");

    // The first change of a list that has no copy yet writes every project's.
    std::fs::remove_dir_all(dir.path().join("tide")).unwrap();
    std::fs::remove_file(dir.path().join("herdbook/markdown.json")).unwrap();
    sync(&dir, &[("h2", "quay", "")]);
    add_in(&dir, "h2", "Paint it", &[]);
    assert!(read(&dir, &format!("tide/notes/{a}.md")).is_some());
    assert!(read(&dir, "quay/tasks.md").is_some());
}

// ---- files that no text uses

use std::path::Path;
use std::time::{Duration, SystemTime};

/// Attaches a file that says `content`, and gives the name of its copy.
fn attached(dir: &TempDir, name: &str, content: &[u8]) -> String {
    let from = TempDir::new().unwrap();
    let file = from.path().join(name);
    std::fs::write(&file, content).unwrap();
    let text = ok(dir, &["attach", file.to_str().unwrap()]);
    let name = text.rsplit_once('(').unwrap().1.split_once(')').unwrap().0;
    assert!(dir.path().join("herdbook").join(name).is_file(), "{text}");
    name.to_string()
}

/// Runs `files`, as if it were this many days later.
fn later(dir: &TempDir, days: u32, args: &[&str]) -> Output {
    let mut c = command(dir, args);
    c.env("HERDBOOK_DAYS_LATER", days.to_string());
    c.output().unwrap()
}

fn files_after(dir: &TempDir, days: u32, clean: bool) -> Value {
    let args: &[&str] = if clean {
        &["--json", "files", "--clean"]
    } else {
        &["--json", "files"]
    };
    let out = later(dir, days, args);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    serde_json::from_slice(&out.stdout).unwrap()
}

fn names(found: &Value, what: &str) -> Vec<String> {
    let all = found[what].as_array().unwrap().iter();
    all.map(|f| f["name"].as_str().unwrap().to_string())
        .collect()
}

/// A week has passed, somebody asks to clean up, and the file is still there.
fn stays(dir: &TempDir, name: &str, why: &str) {
    let found = files_after(dir, 8, false);
    assert_eq!(names(&found, "unused"), [""; 0], "{why}: {found}");
    let found = files_after(dir, 8, true);
    assert_eq!(names(&found, "removed"), [""; 0], "{why}: {found}");
    assert!(dir.path().join("herdbook").join(name).is_file(), "{why}");
}

/// Nothing names it any more.
fn could_go(dir: &TempDir, name: &str) {
    let found = files_after(dir, 8, false);
    assert_eq!(names(&found, "unused"), [name], "{found}");
}

fn database(dir: &TempDir) -> rusqlite::Connection {
    rusqlite::Connection::open(dir.path().join("herdbook.db")).unwrap()
}

#[test]
fn a_file_that_nothing_names_can_go_but_only_on_request() {
    let dir = desk();
    let none = ok(&dir, &["files"]);
    assert_eq!(none, "No files are copied beside the list\n");
    let name = attached(&dir, "a.pdf", b"dropped, and never saved");
    let path = dir.path().join("herdbook").join(&name);

    let found = files_after(&dir, 0, false);
    assert_eq!((&found["files"], &found["new"]), (&json!(1), &json!(1)));
    assert_eq!(names(&found, "unused"), [""; 0]);
    let found = files_after(&dir, 8, false);
    assert_eq!(names(&found, "unused"), std::slice::from_ref(&name));
    assert_eq!(found["unused"][0]["bytes"], 24);
    let said = String::from_utf8(later(&dir, 8, &["files"]).stdout).unwrap();
    for part in ["1 file beside", "Could go: 1, 24 B", &name, "files --clean"] {
        assert!(said.contains(part), "{part}: {said}");
    }
    assert!(path.is_file(), "only on request");

    let said = String::from_utf8(later(&dir, 8, &["files", "--clean"]).stdout).unwrap();
    assert!(
        said.contains("Removed 1, 24 B") && said.contains(&name),
        "{said}"
    );
    assert!(!path.exists());
    assert_eq!(ok(&dir, &["files"]), none);
}

#[test]
fn what_the_list_names_stays() {
    let dir = desk();
    let name = attached(&dir, "a.pdf", b"in a text");
    add(
        &dir,
        "Read it",
        &["--text", &format!("See [a.pdf]({name}).")],
    );
    let found = files_after(&dir, 8, false);
    assert_eq!(found["named"], 1, "{found}");
    stays(&dir, &name, "a text names it");

    // And what an option of a question shows.
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x08\0\0\0\x04";
    let shot = dir.path().join("shot.png");
    std::fs::write(&shot, png).unwrap();
    let picture = format!("1={}", shot.display());
    let ask = [
        "--space",
        "auth",
        "ask",
        "Which?",
        "-o",
        "A",
        "-o",
        "B",
        "--picture",
        &picture,
    ];
    ok(&dir, &ask);
    let found = files_after(&dir, 8, true);
    assert_eq!((&found["files"], &found["named"]), (&json!(2), &json!(2)));
}

#[test]
fn what_only_the_history_names_stays() {
    let dir = desk();
    let name = attached(&dir, "a.pdf", b"taken out again");
    let id = add(&dir, "Read it", &["--text", &format!("[a.pdf]({name})")]);
    ok(&dir, &["edit", &id, "--text", "Never mind"]);
    stays(&dir, &name, "undo brings the text back");
    ok(&dir, &["remove", &id]);
    stays(&dir, &name, "undo brings the task back");
    ok(&dir, &["undo"]);
    ok(&dir, &["undo"]);
    assert!(ok(&dir, &["show", &id]).contains(&name));

    // Without the history it could go, so that is what kept it.
    ok(&dir, &["redo"]);
    database(&dir).execute("delete from change", []).unwrap();
    ok(&dir, &["markdown"]);
    could_go(&dir, &name);
}

#[test]
fn what_only_a_backup_names_stays() {
    let dir = desk();
    let name = attached(&dir, "a.pdf", b"as it was yesterday");
    add(&dir, "Read it", &["--text", &format!("[a.pdf]({name})")]);
    let old = dir.path().join("herdbook/backups/2000-01-01.db");
    std::fs::copy(dir.path().join("herdbook.db"), &old).unwrap();
    let db = database(&dir);
    db.execute_batch("delete from change; update task set body = null")
        .unwrap();
    ok(&dir, &["markdown"]);
    stays(&dir, &name, "a backup has it");

    std::fs::remove_file(old).unwrap();
    could_go(&dir, &name);
}

#[test]
fn what_an_unsaved_text_of_the_panel_names_stays() {
    let dir = desk();
    let name = attached(&dir, "a.pdf", b"being written");
    let drafts = dir.path().join("herdbook/drafts");
    std::fs::create_dir_all(&drafts).unwrap();
    let draft = drafts.join("s1.draft");
    std::fs::write(&draft, format!("- [ ] Read [a.pdf]({name})\n")).unwrap();
    stays(&dir, &name, "a draft has it");

    std::fs::remove_file(draft).unwrap();
    could_go(&dir, &name);
}

#[test]
fn what_came_in_the_last_week_stays() {
    let dir = desk();
    // A panel's text may still be unsaved, and the command can't see it. The
    // original was written long ago, which its copy may say too.
    let from = TempDir::new().unwrap();
    let file = from.path().join("old.pdf");
    std::fs::write(&file, "written long ago").unwrap();
    let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(946_684_800);
    let set = |path: &Path| {
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(long_ago).unwrap();
    };
    set(&file);
    ok(&dir, &["attach", file.to_str().unwrap()]);
    for days in [0, 6] {
        let found = files_after(&dir, days, true);
        assert_eq!((&found["files"], &found["new"]), (&json!(1), &json!(1)));
    }
    assert_eq!(names(&files_after(&dir, 8, false), "unused").len(), 1);
}

#[test]
fn a_file_that_is_dropped_again_is_new_again() {
    let dir = desk();
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x08\0\0\0\x04";
    for (name, content) in [("a.pdf", &b"the same file"[..]), ("a.png", png)] {
        let copy = dir
            .path()
            .join("herdbook")
            .join(attached(&dir, name, content));
        let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(946_684_800);
        let file = std::fs::File::options().write(true).open(&copy).unwrap();
        file.set_modified(long_ago).unwrap();
        // As a file from a place that only lets you read.
        let mut may = file.metadata().unwrap().permissions();
        may.set_readonly(true);
        std::fs::set_permissions(&copy, may).unwrap();
        attached(&dir, name, content);
        let now = copy.metadata().unwrap().modified().unwrap();
        assert!(now.elapsed().unwrap() < Duration::from_secs(60), "{name}");
    }
}

#[test]
fn what_anything_else_in_the_folder_names_stays() {
    let dir = desk();
    let name = attached(&dir, "a.pdf", b"named from elsewhere");
    for place in [
        "herdbook/links/0.json",
        "herdbook/play/k3f.html",
        "herdbook/tasks/k3f-read-it.md",
        "auth/somebodys notes.md",
        "a/b/c/notes.txt",
    ] {
        let file = dir.path().join(place);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, format!("\"picture\":\"../{name}\"")).unwrap();
        stays(&dir, &name, place);
        std::fs::remove_file(file).unwrap();
        could_go(&dir, &name);
    }
    // In a database of anybody's too.
    let other = rusqlite::Connection::open(dir.path().join("auth/other.sqlite")).unwrap();
    other
        .execute_batch(&format!(
            "create table t (x); insert into t values ('{name}')"
        ))
        .unwrap();
    stays(&dir, &name, "another database");
}

#[test]
fn a_name_that_the_database_has_split_up_is_found() {
    let dir = desk();
    let name = attached(&dir, "a.pdf", b"at the end of a page");
    add(&dir, "Read it", &[]);
    let db = database(&dir);
    // SQLite keeps the start of a long row on one page, and cuts the rest into
    // pages from its end. So what comes after the name moves it across a cut.
    let split = (3500..9000).step_by(7).any(|after| {
        let body = format!("{}{name}{}", ".".repeat(5000), ".".repeat(after));
        db.execute("update task set body = ?", [&body]).unwrap();
        db.execute_batch("delete from change; vacuum").unwrap();
        let file = std::fs::read(dir.path().join("herdbook.db")).unwrap();
        !file.windows(name.len()).any(|w| w == name.as_bytes())
    });
    assert!(split, "no length splits it, so this tests nothing");
    stays(&dir, &name, "it is in a text");
}

#[test]
fn a_text_saved_while_cleaning_keeps_its_file() {
    let dir = desk();
    let name = attached(&dir, "a.pdf", b"saved just in time");
    add(&dir, "Read it", &[]);
    // Somebody is saving. Cleaning reads the folder, and waits for its turn.
    let db = database(&dir);
    db.execute_batch("begin immediate").unwrap();
    let mut c = command(&dir, &["--json", "files", "--clean"]);
    c.env("HERDBOOK_DAYS_LATER", "8").stdout(Stdio::piped());
    let cleaning = c.spawn().unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    db.execute("update task set body = ?", [&name]).unwrap();
    db.execute_batch("commit").unwrap();
    let out = cleaning.wait_with_output().unwrap();
    assert!(out.status.success());
    let found: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(names(&found, "removed"), [""; 0], "{found}");
    assert!(dir.path().join("herdbook").join(name).is_file());
}

#[test]
fn only_copies_are_removed() {
    let dir = desk();
    let shelf = dir.path().join("herdbook");
    std::fs::create_dir_all(shelf.join("0123456789abcdef_a folder")).unwrap();
    let others = [
        "notes.txt",
        "focus.json",
        ".copy.1.ThreadId(1)",
        "0123456789abcde_short.pdf",
        "0123456789abcdef.txt",
        "0123456789abcdef-8x4.gif",
    ];
    for other in others {
        std::fs::write(shelf.join(other), "stays").unwrap();
    }
    // A movie and a page are copies too.
    let copies = ["fedcba9876543210.mp4", "0011223344556677.page"];
    for copy in copies {
        std::fs::write(shelf.join(copy), "goes").unwrap();
    }
    let found = files_after(&dir, 8, true);
    let mut removed = names(&found, "removed");
    removed.sort();
    assert_eq!(removed, [copies[1], copies[0]]);
    for other in others {
        assert!(shelf.join(other).is_file(), "{other}");
    }
    assert!(shelf.join("0123456789abcdef_a folder").is_dir());
}

#[test]
fn links_are_not_followed_out_of_the_folder() {
    let dir = desk();
    let outside = TempDir::new().unwrap();
    let target = outside.path().join("kept.pdf");
    std::fs::write(&target, "somebody's").unwrap();
    let shelf = dir.path().join("herdbook");
    std::fs::create_dir_all(&shelf).unwrap();
    // It has the name of a copy, and leads elsewhere.
    let link = shelf.join("0123456789abcdef_kept.pdf");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("elsewhere")).unwrap();
    let found = files_after(&dir, 8, true);
    assert_eq!(
        (&found["files"], names(&found, "removed").len()),
        (&json!(0), 0)
    );
    assert!(target.is_file() && link.is_symlink());

    // But backups on another disk are read, as `restore` reads them there.
    let name = attached(&dir, "a.pdf", b"in a backup elsewhere");
    let backups = outside.path().join("backups");
    std::fs::create_dir(&backups).unwrap();
    let db = rusqlite::Connection::open(backups.join("2000-01-01.db")).unwrap();
    db.execute_batch(&format!(
        "create table t (x); insert into t values ('{name}')"
    ))
    .unwrap();
    std::os::unix::fs::symlink(&backups, shelf.join("backups")).unwrap();
    stays(&dir, &name, "a backup behind a link");

    // While it isn't there, nothing goes.
    std::fs::rename(&backups, outside.path().join("away")).unwrap();
    let out = later(&dir, 8, &["files", "--clean"]);
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(!out.status.success() && err.contains("backups"), "{err}");
    assert!(shelf.join(&name).is_file());
}

#[test]
fn nothing_is_removed_through_a_link_to_the_copies() {
    let dir = desk();
    let name = attached(&dir, "a.pdf", b"on another disk");
    let outside = TempDir::new().unwrap();
    let moved = outside.path().join("herdbook");
    std::fs::rename(dir.path().join("herdbook"), &moved).unwrap();
    std::os::unix::fs::symlink(&moved, dir.path().join("herdbook")).unwrap();
    let found = files_after(&dir, 8, false);
    assert_eq!(names(&found, "unused"), std::slice::from_ref(&name));
    assert_eq!(found["doubts"].as_array().unwrap().len(), 1, "{found}");
    let out = later(&dir, 8, &["files", "--clean"]);
    assert!(!out.status.success() && moved.join(name).is_file());
}

#[test]
fn nothing_is_removed_when_something_cannot_be_read() {
    use std::os::unix::fs::PermissionsExt;
    let dir = desk();
    let name = attached(&dir, "a.pdf", b"who knows");
    let shelf = dir.path().join("herdbook");
    let no = |why: &str, about: &str| {
        let said = String::from_utf8(later(&dir, 8, &["files"]).stdout).unwrap();
        assert!(
            said.contains("Nothing is removed") && said.contains(about),
            "{said}"
        );
        let out = later(&dir, 8, &["files", "--clean"]);
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success() && err.contains(about), "{why}: {err}");
        assert!(shelf.join(&name).is_file(), "{why}");
    };

    let backups = shelf.join("backups");
    std::fs::create_dir_all(&backups).unwrap();
    let broken = backups.join("2000-01-01.db");
    std::fs::write(&broken, "no database").unwrap();
    no("a broken backup", "2000-01-01.db");
    std::fs::remove_file(broken).unwrap();

    let secret = dir.path().join("secret");
    std::fs::write(&secret, "x").unwrap();
    let may = |mode| std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(mode));
    may(0).unwrap();
    no("a file that is locked", "secret");
    may(0o600).unwrap();
    could_go(&dir, &name);
}

// ---- nobody waits long for a turn

/// Runs a command that has to end by itself, whatever the test holds.
fn soon(dir: &TempDir, args: &[&str]) -> Output {
    let mut c = command(dir, args);
    let mut child = (c.stdout(Stdio::piped()).stderr(Stdio::piped()))
        .spawn()
        .unwrap();
    let since = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if since.elapsed() > Duration::from_secs(30) {
            child.kill().unwrap();
            panic!("{args:?} hangs");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

/// The turn at a file, as a command has it that was stopped with it.
fn taken(dir: &TempDir, lock: &str) -> std::fs::File {
    let file = std::fs::File::create(dir.path().join(lock)).unwrap();
    file.lock().unwrap();
    file
}

fn warning(dir: &TempDir) -> Value {
    let list: Value = serde_json::from_str(&ok(dir, &["--json", "list", "--all"])).unwrap();
    list["warning"].clone()
}

#[test]
fn a_change_never_waits_long_for_the_copy() {
    let dir = desk();
    add(&dir, "Rotate tokens", &[]);
    ok(&dir, &["spaces", "--add", "web"]);
    let turn = taken(&dir, "herdbook/markdown.lock");

    let out = soon(&dir, &["--space", "auth", "add", "Late"]);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    assert!(said.contains("no copy of the list as Markdown"), "{said}");
    assert!(list(&dir).contains("Late"));
    assert!(!copy(&dir, "auth/tasks.md").contains("Late"));
    // The panel hears it with the list.
    let said = warning(&dir);
    assert!(
        said.as_str().is_some_and(|w| w.contains("no copy")),
        "{said}"
    );
    assert!(!soon(&dir, &["markdown"]).status.success());

    // The next change that has its turn writes all of it, not only what it
    // touched itself.
    drop(turn);
    add_in(&dir, "web", "A page", &[]);
    assert!(copy(&dir, "auth/tasks.md").contains("Late"));
    assert_eq!(warning(&dir), Value::Null);
}

#[test]
fn a_change_never_waits_long_for_the_daily_backup() {
    let dir = desk();
    std::fs::create_dir_all(backups(&dir)).unwrap();
    let turn = taken(&dir, "herdbook/backups/.lock");

    let out = soon(&dir, &["--space", "auth", "add", "Late"]);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    assert!(said.contains("no backup of the list"), "{said}");
    assert!(said.contains("still at it"), "{said}");
    assert!(list(&dir).contains("Late"));
    assert_eq!(copies(&dir).len(), 0);

    drop(turn);
    add(&dir, "Next", &[]);
    assert_eq!(copies(&dir).len(), 1);
    assert_eq!(warning(&dir), Value::Null);

    // One that only takes long and gets there is no failure.
    forget(&dir);
    std::fs::create_dir_all(backups(&dir)).unwrap();
    let turn = taken(&dir, "herdbook/backups/.lock");
    let mut c = command(&dir, &["--space", "auth", "add", "Meanwhile"]);
    c.env("HERDBOOK_TURN_MS", "3000");
    let child = (c.stdout(Stdio::piped()).stderr(Stdio::piped()))
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let day: String = database(&dir)
        .query_row("select date('now', 'localtime')", [], |r| r.get(0))
        .unwrap();
    std::fs::write(backups(&dir).join(format!("{day}.db")), "").unwrap();
    let out = child.wait_with_output().unwrap();
    drop(turn);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
    assert_eq!(warning(&dir), Value::Null);
}

// ---- what the panel keeps unsaved

/// The app's folder with the list in it, and the app's usual folder, for when
/// the list is somewhere else.
struct App {
    own: TempDir,
    usual: TempDir,
}

impl App {
    fn new() -> Self {
        let app = Self {
            own: TempDir::new().unwrap(),
            usual: TempDir::new().unwrap(),
        };
        app.ok(&["spaces", "--add", "auth"]);
        app
    }

    fn list(&self) -> std::path::PathBuf {
        self.own.path().join("memory")
    }

    /// As if it were eight days later.
    fn command(&self, args: &[&str]) -> Command {
        let mut c = command(&self.usual, args);
        c.env("HERDBOOK_DIR", self.list())
            .env("HERDR_APP_HOME", self.usual.path())
            .env("HERDBOOK_DAYS_LATER", "8");
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{args:?}: {err}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.ok(args)).unwrap()
    }

    /// A file that was dropped and never saved, as the name of its copy.
    fn dropped(&self) -> String {
        let from = TempDir::new().unwrap();
        let file = from.path().join("a.pdf");
        std::fs::write(&file, "left without saving").unwrap();
        let text = self.ok(&["attach", file.to_str().unwrap()]);
        let name = text.rsplit_once('(').unwrap().1.split_once(')').unwrap().0;
        name.to_string()
    }

    fn could_go(&self, name: &str) {
        let found = self.json(&["--json", "files"]);
        assert_eq!(names(&found, "unused"), [name], "{found}");
    }

    fn stays(&self, name: &str, why: &str) {
        let found = self.json(&["--json", "files"]);
        assert_eq!(names(&found, "unused"), [""; 0], "{why}: {found}");
        let found = self.json(&["--json", "files", "--clean"]);
        assert_eq!(names(&found, "removed"), [""; 0], "{why}: {found}");
        assert!(self.list().join("herdbook").join(name).is_file(), "{why}");
    }
}

/// What the panel writes for a text or an answer that was left.
fn unsaved(key: &str, name: &str) -> String {
    json!({ key: { "k3f": { "text": format!("See [a.pdf]({name})") } } }).to_string()
}

#[test]
fn what_the_panel_keeps_unsaved_stays() {
    let app = App::new();
    let name = app.dropped();
    app.could_go(&name);
    for key in ["herdbook.unsent", "herdbook.held"] {
        // Beside the list, and where the app usually is.
        for folder in [app.own.path(), app.usual.path()] {
            let file = folder.join("shared.json");
            std::fs::write(&file, unsaved(key, &name)).unwrap();
            app.stays(&name, key);
            std::fs::remove_file(file).unwrap();
            app.could_go(&name);
        }
    }
}

#[test]
fn nothing_is_removed_when_what_the_panel_keeps_cannot_be_read() {
    use std::os::unix::fs::PermissionsExt;
    let app = App::new();
    let name = app.dropped();
    let copy = app.list().join("herdbook").join(&name);
    let no = |why: &str| {
        let said = app.ok(&["files"]);
        let doubt = said.contains("Nothing is removed") && said.contains("shared.json");
        assert!(doubt, "{why}: {said}");
        let out = app.run(&["files", "--clean"]);
        let err = String::from_utf8(out.stderr).unwrap();
        let failed = !out.status.success() && err.contains("shared.json");
        assert!(failed && copy.is_file(), "{why}: {err}");
    };
    for folder in [app.own.path(), app.usual.path()] {
        let file = folder.join("shared.json");
        // Half written, it may lack a name.
        std::fs::write(&file, "{\"herdbook.unsent\": {").unwrap();
        no("half written");
        std::fs::write(&file, "{}").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o0)).unwrap();
        no("locked");
        std::fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(folder.join("gone"), &file).unwrap();
        no("a link that leads nowhere");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        no("no file");
        std::fs::remove_dir(&file).unwrap();
        app.could_go(&name);
    }
}

#[test]
fn a_text_left_unsaved_while_cleaning_keeps_its_file() {
    let app = App::new();
    let name = app.dropped();
    // Cleaning reads the folder, and then waits for whoever is saving.
    let db = rusqlite::Connection::open(app.list().join("herdbook.db")).unwrap();
    db.execute_batch("begin immediate").unwrap();
    let mut c = app.command(&["--json", "files", "--clean"]);
    let cleaning = c.stdout(Stdio::piped()).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    let file = app.own.path().join("shared.json");
    std::fs::write(file, unsaved("herdbook.held", &name)).unwrap();
    db.execute_batch("commit").unwrap();
    let out = cleaning.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let found: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(names(&found, "removed"), [""; 0], "{found}");
    assert!(app.list().join("herdbook").join(name).is_file());
}

#[cfg(unix)]
#[test]
fn an_agent_with_an_unnamed_pane_goes_by_the_name_of_its_tab() {
    let herdr = Herdr::with_listeners();
    let _old = herdr.runs("t2");
    let _new = herdr.runs("t4");
    herdr.sees_tabs(&[("t2", "sign-in / tests")]);
    let said = herdr.run(Some("t2"), &["listen"]);
    assert!(
        said.starts_with("You are listening as auth/sign-in / tests:"),
        "{said}"
    );
    let id = herdr.task("Rotate tokens");
    herdr.assign(&id, "auth/sign-in / tests");
    let first = message("t2", &[(&id, "Assigned to you: “Rotate tokens”")]);
    assert_eq!(herdr.heard(1), std::slice::from_ref(&first));

    // Its tab is renamed, and another one gets the name it had. It still hears
    // that the task it was given is no longer its.
    herdr.sees_tabs(&[("t2", "done with that"), ("t4", "sign-in / tests")]);
    herdr.assign(&id, "you");
    let second = message("t2", &[(&id, "Taken from you: “Rotate tokens”")]);
    assert_eq!(herdr.heard(2), [first.clone(), second.clone()]);
    let said = herdr.run(Some("t4"), &["listen"]);
    assert!(!said.contains("nothing can be sent"), "{said}");
    herdr.assign(&id, "auth/sign-in / tests");
    let third = message("t4", &[(&id, "Assigned to you: “Rotate tokens”")]);
    assert_eq!(herdr.heard(3), [first, second, third]);
}

/// Often a tab is named only once its agent is at work.
#[cfg(unix)]
#[test]
fn listening_goes_on_when_the_tab_is_named() {
    let herdr = Herdr::with_listeners();
    let _builder = herdr.runs("t2");
    herdr.sees_tabs(&[("t2", "1")]);
    herdr.run(Some("t2"), &["listen"]);
    let a = herdr.task("Rotate tokens");
    herdr.assign(&a, "auth/codex");
    herdr.heard(1);

    // As the panel does it: it asks who listens, and offers the new name. What
    // it has already is no news.
    herdr.sees_tabs(&[("t2", "sign-in")]);
    herdr.silent(|| {
        let who = herdr.listeners();
        assert_eq!(who[0]["name"], "auth/sign-in");
        assert_eq!(who[0]["reachable"], true);
    });
    let b = herdr.task("Write it down");
    herdr.assign(&b, "auth/sign-in");
    let given =
        |id: &str, title: &str| message("t2", &[(id, &format!("Assigned to you: “{title}”"))]);
    assert_eq!(herdr.heard(2)[1], given(&b, "Write it down"));

    // Its old name is still its, as nobody else has it.
    herdr.assign(&a, "you");
    assert_eq!(
        herdr.heard(3)[2],
        message("t2", &[(&a, "Taken from you: “Rotate tokens”")])
    );
    herdr.assign(&a, "auth/codex");
    assert_eq!(herdr.heard(4)[3], given(&a, "Rotate tokens"));
}

/// Nobody has asked who listens since its tab was renamed, and a command gives
/// it a task.
#[cfg(unix)]
#[test]
fn a_task_for_its_new_name_finds_an_agent_that_listens() {
    let herdr = Herdr::with_listeners();
    let _builder = herdr.runs("t2");
    herdr.sees_tabs(&[("t2", "sign-in"), ("t4", "lead")]);
    herdr.run(Some("t2"), &["listen"]);
    let id = herdr.task("Rotate tokens");
    // Nobody is called that.
    herdr.silent(|| herdr.assign(&id, "auth/tests"));

    herdr.sees_tabs(&[("t2", "tests"), ("t4", "lead")]);
    // That it had the name's task from before isn't news.
    herdr.silent(|| {
        herdr.listeners();
    });
    herdr.sees_tabs(&[("t2", "docs"), ("t4", "lead")]);
    let other = herdr.task("Write it down");
    herdr.run(Some("t4"), &["assign", &other, "auth/docs"]);
    let said = "Assigned to you by the agent auth/lead: “Write it down”";
    assert_eq!(herdr.heard(1), [message("t2", &[(&other, said)])]);
    // What it gives itself it knows.
    let own = herdr.task("Read the old code");
    herdr.sees_tabs(&[("t2", "reading"), ("t4", "lead")]);
    herdr.silent(|| {
        herdr.run(Some("t2"), &["assign", &own, "auth/reading"]);
    });
}

/// Whether a name nobody listens under is a new one of somebody who does, only
/// Herdr can say. Until it does, nobody forgets what was assigned to it.
#[cfg(unix)]
#[test]
fn a_task_for_its_new_name_waits_until_herdr_answers() {
    let herdr = Herdr::with_listeners();
    let _builder = herdr.runs("t2");
    herdr.sees_tabs(&[("t2", "sign-in")]);
    herdr.run(Some("t2"), &["listen"]);
    let (a, b) = (herdr.task("Rotate tokens"), herdr.task("Write it down"));
    // It fails, and then it answers without this terminal.
    herdr.program("herdr-app", "exit 1");
    herdr.silent(|| herdr.assign(&a, "auth/tests"));
    herdr.sees_tabs(&[("t4", "lead")]);
    herdr.silent(|| herdr.assign(&b, "auth/tests"));
    herdr.sees_tabs(&[("t2", "tests")]);
    let both = [
        (a.as_str(), "Assigned to you: “Rotate tokens”"),
        (b.as_str(), "Assigned to you: “Write it down”"),
    ];
    assert_eq!(herdr.heard(1), [message("t2", &both)]);
}

/// Another agent has the old name: what is assigned to that name is its now.
#[cfg(unix)]
#[test]
fn an_old_name_goes_to_whoever_has_it_now() {
    let herdr = Herdr::with_listeners();
    let _builder = herdr.runs("t2");
    herdr.sees_tabs(&[("t2", "sign-in")]);
    herdr.run(Some("t2"), &["listen"]);
    let id = herdr.task("Rotate tokens");
    herdr.assign(&id, "auth/sign-in");
    herdr.heard(1);
    herdr.sees_tabs(&[("t2", "tests"), ("t4", "sign-in")]);
    // Not taken away by anybody, so nobody says that it was.
    herdr.silent(|| assert_eq!(herdr.listeners()[0]["name"], "auth/tests"));
    let other = herdr.task("Write it down");
    herdr.silent(|| herdr.assign(&other, "auth/sign-in"));
    herdr.silent(|| {
        herdr.you(&["rm", &id]);
    });
}

/// An answer goes to the terminal that asked, whatever its tab is called by then.
#[cfg(unix)]
#[test]
fn an_answer_finds_an_agent_whose_tab_was_renamed() {
    let herdr = Herdr::with_listeners();
    herdr.sees_tabs(&[("t2", "builder")]);
    let asked = herdr.run(Some("t2"), &["--json", "ask", "How long?"]);
    let id = serde_json::from_str::<Value>(&asked).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    herdr.sees_tabs(&[("t2", "something else")]);
    herdr.you(&["answer", &id, "A day"]);
    let heard = herdr.heard(1);
    assert!(heard[0].starts_with("send -- t2 "), "{heard:?}");
    assert!(heard[0].contains("A day"), "{heard:?}");
}

// ---- for a window on another computer

#[test]
fn a_window_elsewhere_never_says_which_spaces_there_are() {
    let dir = TempDir::new().unwrap();
    let here = json!([{ "id": "sp1", "name": "auth", "parent": "" }, { "id": "sp2", "name": "docs", "parent": "sp1" }]);
    ok(&dir, &["spaces", "--sync", &here.to_string()]);
    add(&dir, "Rotate tokens", &[]);
    let before = ok(&dir, &["--json", "list", "--all"]);
    let there = json!([{ "id": "den/sp1", "name": "auth", "parent": "den/sp2" }, { "id": "sp1", "name": "another", "parent": "" }]);
    for args in [
        &["--far", "spaces", "--sync", &there.to_string()][..],
        &["--far", "spaces", "--add", "one more"],
        &["spaces", "--far", "--sync", "[]"],
        &["--far", "attach", "Cargo.toml"],
        &["--far", "attach", "--pasted"],
        &["--far", "reveal", "0123456789abcdef_a.pdf"],
    ] {
        let why = fails(&dir, args);
        assert!(why.contains("computer"), "{args:?}: {why}");
    }
    assert_eq!(ok(&dir, &["--json", "list", "--all"]), before);
    // What it may do, it does as at home.
    let done = ok(&dir, &["--far", "--space", "docs", "add", "Write it down"]);
    assert!(done.contains("Write it down"), "{done}");
}

#[test]
fn a_window_elsewhere_keeps_its_draft_here() {
    let dir = desk();
    add(&dir, "Rotate tokens", &[]);
    let json = |args: &[&str]| -> Value { serde_json::from_str(&ok(&dir, args)).unwrap() };
    let spaces = json(&["--json", "spaces"]);
    let space = spaces[0]["id"].as_str().unwrap();
    assert!(fails(&dir, &["far", "draft", space, "--text", "- [ ] One"]).contains("open"));
    let open = json(&["--json", "--far", "--space", space, "edit", "--open"]);
    let text = open["text"].as_str().unwrap();
    assert_eq!(json(&["far", "draft", space])["text"], *text);
    let more = format!("{text}- [ ] Write it down\n");
    ok(&dir, &["--far", "far", "draft", space, "--text", &more]);
    assert_eq!(json(&["far", "draft", space])["text"], *more);
    assert!(fails(&dir, &["far", "draft", "../../x"]).contains("gone"));
}

#[test]
fn a_long_text_is_sent_ahead_by_a_window_on_windows() {
    let dir = desk();
    let id = add(&dir, "Rotate tokens", &[]);
    let shown = || -> Value { serde_json::from_str(&ok(&dir, &["--json", "show", &id])).unwrap() };
    ok(&dir, &["--far", "far", "send", "k1", "T25lIA=="]);
    // The other parts may come in any order.
    let end = ["--far", "far", "send", "--at=7", "k1", "bXkgdGV4dA=="];
    ok(&dir, &end);
    ok(&dir, &["--far", "far", "send", "--at=4", "k1", "b2Yg"]);
    let edit = ["--far", "--long=k1", "edit", &id, "--text=k1"];
    ok(&dir, &[&edit[..], &["--", "k1 stays"]].concat());
    assert_eq!(shown()["body"], "One of my text");
    assert_eq!(shown()["title"], "k1 stays");
    // It is used once, and nothing but what was sent this way is ever read.
    assert!(fails(&dir, &edit).contains("didn't arrive"));
    let other = ["--far", "--long=../k1", "edit", &id, "--text=../k1"];
    assert!(fails(&dir, &other).contains("letters and digits"));
    assert!(fails(&dir, &edit[1..]).contains("--far"));
    assert_eq!(shown()["body"], "One of my text");
}

#[test]
fn a_page_to_open_elsewhere_names_what_it_needs() {
    let dir = desk();
    let shot = dir.path().join("shot.png");
    std::fs::write(&shot, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x04\0\0\0\x03").unwrap();
    let page = dir.path().join("try.html");
    std::fs::write(&page, "<p>Try it</p>").unwrap();
    let text = format!("![Try]({}){{still={}}}", page.display(), shot.display());
    let id = add(&dir, "Look at it", &["--text", &text]);
    let json = |args: &[&str]| -> Value { serde_json::from_str(&ok(&dir, args)).unwrap() };
    let body = json(&["--json", "show", &id])["body"]
        .as_str()
        .unwrap()
        .to_string();
    let name = &body[body.find('(').unwrap() + 1..body.find(')').unwrap()];
    let to_open = json(&["--json", "--far", "play", &id, name]);
    assert_eq!(to_open["page"], format!("play/{id}-page.html"));
    assert_eq!(to_open["files"], json!([]), "it is all in there");
    let part = json(&["far", "read", to_open["page"].as_str().unwrap()]);
    assert!(part["size"].as_u64().unwrap() > 100);
}
