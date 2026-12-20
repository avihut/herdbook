//! The command as people and agents use it. Every test has a folder of its
//! own, so none of them touches the real list.

use serde_json::Value;
use std::io::Write;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

fn command(dir: &TempDir, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_herdbook"));
    c.args(args).env("HERDBOOK_DIR", dir.path());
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
