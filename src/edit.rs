//! `herdbook edit` without an ID: the list of a space as a checklist, in an
//! editor, from and to files, or as the drafts that the panel keeps.
//!
//! The panel's unsaved texts are in the list's folder, two files for a space:
//! the text that was given (`.base`) and what it has become (`.draft`). Neither
//! is Markdown by its name, so nothing takes them for a list of tasks.

use crate::book::Id;
use crate::checklist::{self, Bad, Report, Saved};
use crate::pictures::Shelf;
use crate::store::{Result, Store};
use crate::{Context, lists, tell};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};

/// What was asked of the whole list. With none of it, it opens in an editor.
pub struct Whole {
    pub print: bool,
    pub preview: Option<PathBuf>,
    pub apply: Option<PathBuf>,
    pub base: Option<PathBuf>,
    pub expect: Option<String>,
    pub open: bool,
    pub hide_done: bool,
    pub discard: bool,
}

/// How the output is wanted.
#[derive(Clone, Copy)]
pub struct Output {
    pub json: bool,
    pub with_list: bool,
}

pub fn run(
    at: &Context,
    store: &mut Store,
    shelf: &Shelf,
    whole: Whole,
    now: i64,
    out: Output,
) -> Result<String> {
    if whole.base.is_some() && whole.preview.is_none() && whole.apply.is_none() {
        return Err("--base goes with --preview or --apply".into());
    }
    if let Some(text) = &whole.preview {
        let (base, text) = (read(whole.base.as_deref())?, read(Some(text))?);
        let report = preview(at, store, &base, &text, now)?;
        return Ok(match out.json {
            true => format!("{}\n", serde_json::to_string(&report)?),
            false => report.words(),
        });
    }
    if let Some(text) = &whole.apply {
        let (base, edited) = (read(whole.base.as_deref())?, read(Some(text))?);
        let done = save(at, store, &base, &edited, whole.expect.as_deref(), now, out)?;
        forget_saved(shelf, whole.base.as_deref());
        return Ok(done);
    }
    let space = at.space(store)?;
    let (draft, base) = drafts(shelf, &space);
    if whole.discard {
        forget(&draft, &base)?;
        return Ok(match out.json {
            true => format!("{}\n", json!({ "space": space })),
            false => "Threw the unsaved text away\n".into(),
        });
    }
    if whole.open {
        let resumed = changed(&draft, &base);
        if !resumed {
            let given = checklist::given(&store.book()?, &space, whole.hide_done, now);
            let file = |path: &Path| format!("drafts/{}", file_name(path));
            shelf.write(&file(&base), &given)?;
            shelf.write(&file(&draft), checklist::body(&given))?;
        }
        let open = json!({
            "space": space,
            "draft": std::path::absolute(&draft)?,
            "base": std::path::absolute(&base)?,
            "text": fs::read_to_string(&draft)?,
            "resumed": resumed,
        });
        return Ok(format!("{open}\n"));
    }
    if whole.print {
        let given = checklist::given(&store.book()?, &space, whole.hide_done, now);
        return Ok(match out.json {
            true => format!("{}\n", json!({ "space": space, "text": given })),
            false => given,
        });
    }
    in_editor(at, store, &space, now, out)
}

fn preview(at: &Context, store: &Store, base: &str, text: &str, now: i64) -> Result<Report> {
    let (mut book, spaces, by) = (store.book()?, store.spaces()?, at.by());
    let saved = Saved {
        base,
        text,
        by: &by,
        now,
    };
    // Nothing is saved, so the new ones get IDs that no task can have.
    let mut new = 0;
    checklist::apply(&mut book, &spaces, &saved, || {
        new += 1;
        Ok(format!("new{new}"))
    })
}

/// Saves a text as one change. `expect` is the stamp of a preview.
fn save(
    at: &Context,
    store: &mut Store,
    base: &str,
    text: &str,
    expect: Option<&str>,
    now: i64,
    out: Output,
) -> Result<String> {
    let (spaces, by) = (store.spaces()?, at.by());
    let mut done = Report::default();
    let entry = store.change(&by, now, |book, fresh| {
        let saved = Saved {
            base,
            text,
            by: &by,
            now,
        };
        let report = checklist::apply(book, &spaces, &saved, || fresh.id())?;
        if !report.errors.is_empty() {
            let errors: Vec<_> = report.errors.iter().map(Bad::to_string).collect();
            return Err(errors.join("\n").into());
        }
        if expect.is_some_and(|stamp| stamp != report.stamp) {
            return Err(
                "the list has changed since the preview, so nothing is saved. Look at it again"
                    .into(),
            );
        }
        let label = format!("Edit the list as text: {}", report.summary);
        done = report;
        Ok(label)
    })?;
    if out.json {
        let (change, label) = entry.unzip();
        let mut json = json!({
            "change": change,
            "label": label,
            "summary": done.summary,
            "changes": done.changes,
            "notes": done.notes,
        });
        if out.with_list {
            json["spaces"] = lists(store, None, None)?.into();
        }
        if let Some(why) = &store.warning {
            json["warning"] = why.clone().into();
        }
        return Ok(format!("{json}\n"));
    }
    Ok(done.words())
}

fn in_editor(
    at: &Context,
    store: &mut Store,
    space: &str,
    now: i64,
    out: Output,
) -> Result<String> {
    // Without a terminal an editor hangs, and with it whoever ran this, such as
    // an agent's shell. The tests have none, and say so.
    let terminal = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if !terminal && std::env::var_os("HERDBOOK_EDITOR_WITHOUT_TERMINAL").is_none() {
        return Err(
            "`edit` without an ID opens an editor, and that needs a terminal. `herdbook edit \
             --print` gives the list as text, and `herdbook edit --apply FILE --base BASE` saves a \
             changed one. `herdbook edit ID TITLE` changes one task"
                .into(),
        );
    }
    let editor = ["VISUAL", "EDITOR"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|editor| !editor.trim().is_empty())
        .ok_or(
            "no editor is set in VISUAL or EDITOR. `herdbook edit --print` gives the text, \
             and `--apply` saves it",
        )?;
    let given = checklist::given(&store.book()?, space, false, now);
    let file = std::env::temp_dir().join(format!("herdbook-{space}-{}.md", std::process::id()));
    write_private(&file, &given)?;
    let kept = file.display();
    // Through a shell, as the variable may hold options too.
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("{editor} \"$@\""))
        .arg("sh")
        .arg(&file)
        .status()?;
    if !status.success() {
        return Err(format!(
            "the editor said it failed, so nothing is saved. Your text is in {kept}"
        )
        .into());
    }
    let text = fs::read_to_string(&file)?;
    if text == given {
        fs::remove_file(&file)?;
        return Ok(match out.json {
            true => format!(
                "{}\n",
                json!({ "change": null, "summary": "Nothing changed" })
            ),
            false => "Nothing changed\n".into(),
        });
    }
    // The change is made now, not when the editor opened.
    let later = tell::now()?;
    match save(at, store, &given, &text, None, later, out) {
        Ok(done) => {
            fs::remove_file(&file)?;
            Ok(done)
        }
        Err(e) => {
            let base = file.with_extension("base");
            write_private(&base, &given)?;
            Err(format!(
                "{e}\nNothing is saved. Your text is in {kept}. Fix it, then:\n\
                 herdbook edit --apply {kept} --base {}",
                base.display()
            )
            .into())
        }
    }
}

/// A file that only you can read.
fn write_private(path: &Path, text: &str) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let _ = fs::remove_file(path);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true).mode(0o600);
    options.open(path)?.write_all(text.as_bytes())?;
    Ok(())
}

/// A text from a file, or what is piped in.
fn read(from: Option<&Path>) -> Result<String> {
    let from = from.ok_or("say which text it was made from, with --base")?;
    if from.as_os_str() != "-" {
        return fs::read_to_string(from).map_err(|e| format!("{}: {e}", from.display()).into());
    }
    let mut stdin = std::io::stdin();
    if stdin.is_terminal() {
        return Err("pipe the text in, for example with < list.md".into());
    }
    let mut text = String::new();
    stdin.read_to_string(&mut text)?;
    Ok(text)
}

// ---- the panel's unsaved texts

fn drafts(shelf: &Shelf, space: &str) -> (PathBuf, PathBuf) {
    let folder = shelf.folder().join("drafts");
    (
        folder.join(format!("{space}.draft")),
        folder.join(format!("{space}.base")),
    )
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Whether a draft says something that the text it was made from didn't.
fn changed(draft: &Path, base: &Path) -> bool {
    match (fs::read_to_string(draft), fs::read_to_string(base)) {
        (Ok(draft), Ok(base)) => draft.trim_end() != checklist::body(&base).trim_end(),
        _ => false,
    }
}

/// The spaces that have an unsaved text.
pub fn unsaved(shelf: &Shelf) -> HashSet<Id> {
    let files = fs::read_dir(shelf.folder().join("drafts"));
    (files.into_iter().flatten().flatten())
        .filter_map(|file| {
            let draft = file.path();
            if draft.extension()? != "draft" || !changed(&draft, &draft.with_extension("base")) {
                return None;
            }
            Some(draft.file_stem()?.to_str()?.to_string())
        })
        .collect()
}

/// The draft of a panel whose window is on another computer, which can't read or
/// write the file by itself. There is none any more once somebody has saved it.
pub fn far_draft(shelf: &Shelf, space: &str, text: Option<&str>) -> Result<Value> {
    let (draft, base) = drafts(shelf, space);
    if let Some(text) = text {
        if !base.exists() {
            return Err("this list isn't open as a text any more".into());
        }
        shelf.write(&format!("drafts/{}", file_name(&draft)), text)?;
    }
    Ok(json!({ "text": fs::read_to_string(&draft).ok() }))
}

fn forget(draft: &Path, base: &Path) -> Result<()> {
    for file in [draft, base] {
        match fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}

/// After saving a draft of the panel, it isn't one any more.
fn forget_saved(shelf: &Shelf, base: Option<&Path>) {
    let Some(base) = base.and_then(|b| fs::canonicalize(b).ok()) else {
        return;
    };
    let folder = fs::canonicalize(shelf.folder().join("drafts"));
    let ours = folder.is_ok_and(|folder| base.parent() == Some(&folder));
    if ours && base.extension().is_some_and(|e| e == "base") {
        // The change is made: a file that can't be removed doesn't undo that.
        let _ = forget(&base.with_extension("draft"), &base);
    }
}
