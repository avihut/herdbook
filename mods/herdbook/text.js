// A space's list as a checklist to change, and so also to paste one into. It
// takes the place of the list. The rules are in `herdbook edit`: here are the
// editor, the draft that keeps what you typed, and what the command says a save
// would do. No drawing goes through the whole text or list.
import { div } from "gpui-kit";
import { v_flex, h_flex, Editor, EditorState } from "gpui-base";
import { GONE, previewOf, titleEnd } from "./lib.js";

const KEEP = 500; // ms: what is typed is in the draft's file at most this much later
const REST = 250; // ms: typing has rested, so the preview is asked for
const TEXT_KEYS = ["escape", "cmd-enter", "cmd-s"]; // what the panel takes from the editor

// Herdr's Markdown editor, as a list and a task's text are written in it. The
// colors are part of it.
export const markdownEditor = (host) => {
  const t = host.theme();
  return EditorState.new({
    language: "markdown", soft_wrap: true, line_numbers: false, folding: false, font_family: host.settings().font_family,
    syntax: { heading: t.muted, strong: t.foreground, emphasis: t.foreground, code: t.ansi5, quote: t.muted, list: t.muted, link: t.ansi4 },
  });
};

// `host`: what of Herdr's the text needs, as only main.js imports from there.
export const textState = (host) => ({
  host,
  editor: null, dark: null,
  doc: null, // the text that is open: what is known of it
  unsaved: new Set(), // the spaces that have a draft
  restore: null, // what was open when the panel went away
});

// Does it say something that the text it was made from didn't? Of a draft that
// was there before, only the preview knows.
const dirty = (doc) => {
  if (doc.given !== null) return doc.value.trimEnd() !== doc.given.trimEnd();
  return !(doc.of === doc.version && doc.report && !doc.report.n && !doc.report.errors.length);
};

export const textMethods = {
  // ---- opening and leaving

  // `⇧E`: the space on screen, and where several are, that of the selected task.
  editText(cx) {
    if (!this.spaces) return;
    const at = this.get(this.place.open ?? this.place.task);
    const row = at || this.place.open ? null : this.rows().find((r) => r.id === this.place.task);
    const space = this.place.scope === "space" ? this.place.space : at?.space ?? row?.space ?? this.place.space;
    this.openText(cx, space, { task: at?.space === space ? at.task.id : null });
  },

  textShown() {
    const { doc } = this.txt;
    return Boolean(doc) && doc.at === this.place.space && !this.place.open && this.place.scope !== "plan";
  },

  // `quiet`: nobody asked for it just now, so the keyboard stays where it is.
  openText(cx, space, { at = this.place.space, task = null, quiet = false } = {}) {
    if (this.txt.doc?.space === space && this.textShown()) return this.txt.editor.focus();
    if (!quiet && !this.openTo(cx, space)) return;
    this.commit(cx, false);
    this.leaveText(cx);
    if (this.place.open) this.go(cx, {});
    const doc = { space, at, loading: true, value: "", saved: "", given: null, version: 0, written: 0, of: -1, chain: Promise.resolve() };
    this.txt.doc = doc;
    this.menu = this.note = null;
    localStorage.setItem("text", JSON.stringify({ space, at }));
    this.queue(cx, async (cx, wait) => {
      try {
        const r = await this.call(cx, ["--space", space, "edit", "--open", ...(this.hideDone ? ["--hide-done"] : [])], wait);
        if (this.txt.doc !== doc) return;
        Object.assign(doc, { draft: r.draft, base: r.base, value: r.text, saved: r.text, given: r.resumed ? null : r.text, loading: false });
        const editor = this.editorFor();
        editor.set_value(r.text);
        const cursor = titleEnd(r.text, task);
        editor.set_selected_range({ start: cursor, end: cursor });
        if (!quiet && this.list.is_focused()) editor.focus();
        this.askText(cx);
      } catch (e) {
        if (this.txt.doc === doc) this.forgetText();
        this.tell(cx, e.message, { bad: true });
      }
    });
    cx.notify();
  },

  // Made anew when the colors have changed, as they are part of it.
  editorFor() {
    const { host } = this.txt;
    const t = host.theme();
    if (this.txt.editor && this.txt.dark === t.is_dark) return this.txt.editor;
    this.txt.editor?.release();
    const editor = (this.txt.editor = markdownEditor(host));
    this.txt.dark = t.is_dark;
    editor.on("change", (_e, cx) => this.textChanged(cx));
    editor.on("submit", (e, cx) => { if (e.secondary) this.saveText(cx); });
    editor.on("focus", (_e, cx) => { this.inField(cx, editor, true); this.askText(cx); });
    editor.on("blur", (_e, cx) => { this.inField(cx, editor, false); this.keepText(cx); });
    return editor;
  },

  forgetText() {
    this.txt.doc = null;
    localStorage.setItem("text", "null");
  },

  // Back to the list. What was changed stays as a draft, and the foot of the
  // list says so, with a way to throw it away.
  leaveText(cx) {
    const { doc, editor } = this.txt;
    if (!doc) return;
    this.forgetText();
    if (this.writing === editor) this.list.focus();
    this.note = null; // it was about the text
    cx.notify();
    if (doc.loading || doc.saving) return;
    const keep = dirty(doc);
    if (keep) this.txt.unsaved.add(doc.space);
    this.queue(cx, async (cx, wait) => {
      try {
        await wait(this.writeDraft(doc));
        if (keep) return this.txt.unsaved.add(doc.space);
        doc.gone = true;
        await this.call(cx, ["--space", doc.space, "edit", "--discard"], wait);
      } catch (e) {
        if (!e.away) this.tell(cx, `The text can't be kept: ${e.message}`, { bad: true });
      }
    });
  },

  dropText(cx, space, said = true) {
    const { doc, editor } = this.txt;
    const open = doc?.space === space ? doc : null;
    if (open) {
      open.gone = true;
      this.forgetText();
      if (this.writing === editor) this.list.focus();
    }
    this.txt.unsaved.delete(space);
    this.queue(cx, async (cx, wait) => {
      try {
        await wait(open?.chain); // or a write on its way would bring the draft back
        await this.call(cx, ["--space", space, "edit", "--discard"], wait);
        if (said) this.tell(cx, "Threw the unsaved text away");
      } catch (e) {
        this.tell(cx, e.message, { bad: true });
      }
    });
    cx.notify();
  },

  // ---- what is typed

  // Typed or pasted. The file is written soon, also while the typing goes on,
  // and the preview is asked for once it has rested.
  textChanged(cx) {
    const { doc, editor } = this.txt;
    if (!doc || doc.loading) return;
    const value = editor.value();
    if (value === doc.value) return;
    doc.value = value;
    const version = ++doc.version;
    if (!doc.keeping) {
      doc.keeping = true;
      cx.timer.after(KEEP, (cx) => { doc.keeping = false; this.keepText(cx, doc); });
    }
    cx.timer.after(REST, (cx) => { if (this.txt.doc === doc && doc.version === version) this.askText(cx); });
    cx.notify();
  },

  // Puts what was typed into the draft's file, one write at a time.
  writeDraft(doc = this.txt.doc) {
    if (!doc || doc.loading) return Promise.resolve();
    const run = doc.chain.then(async () => {
      const { value, version } = doc;
      if (value !== doc.saved && !doc.gone) {
        const { write, read } = this.txt.host;
        // Another panel may have written it. The last one to type wins.
        const wrote = write(doc, value, doc.saved).catch(async (e) => { if (e?.away) throw e; await write(doc, value, await read(doc)); });
        try { await this.heard(wrote); } catch (e) {
          if (e.away) this.keepWritten({ kind: "draft", space: doc.space, draft: doc.draft, text: value });
          throw e;
        }
        this.forgetDraft(doc.space);
        doc.saved = value;
      }
      doc.written = version;
    });
    doc.chain = run.catch(() => {});
    return run;
  },

  // Every Herdr tab can have a panel, and they share the draft. One that has
  // nothing unwritten takes what another has made of it, or is through with it.
  async catchUp(doc) {
    await doc.chain;
    if (doc.value !== doc.saved) return;
    const file = await this.heard(this.txt.host.read(doc));
    if (this.txt.doc !== doc || file === doc.saved || doc.value !== doc.saved) return;
    if (file === null) return this.forgetText(); // saved, or thrown away
    Object.assign(doc, { value: file, saved: file, given: null, version: doc.version + 1 });
    this.txt.editor.set_value(file);
  },

  keepText(cx, doc = this.txt.doc) {
    const kept = this.writeDraft(doc);
    cx.spawn(async (cx) => {
      await kept.catch((e) => { if (!e.away) this.tell(cx, `The text can't be kept: ${e.message}`, { bad: true }); });
      cx.notify();
    });
  },

  // What a save would do, as the command says it. An answer about an older text
  // is dropped.
  askText(cx) {
    const { doc } = this.txt;
    if (!doc || doc.loading) return;
    if (doc.asking && Date.now() - doc.asked < GONE) return (doc.again = true);
    doc.asking = true;
    doc.asked = Date.now();
    cx.spawn(async (cx) => {
      await null; // a draw may have started this
      try {
        do {
          doc.again = false;
          await this.catchUp(doc);
          if (this.txt.doc !== doc) return;
          await this.writeDraft(doc);
          const of = doc.written;
          const report = await this.call(cx, ["edit", "--preview", doc.draft, "--base", doc.base]);
          if (this.txt.doc !== doc) return;
          if (of === doc.version) Object.assign(doc, { of, report: previewOf(report), failed: null });
        } while (doc.again && this.txt.doc === doc);
      } catch (e) {
        doc.failed = e.message;
      } finally {
        doc.asking = false;
        cx.notify();
      }
    });
  },

  // Saves what the preview shows, and nothing else: with its stamp, the command
  // refuses if it would do something different by now.
  saveText(cx) {
    const { doc, editor } = this.txt;
    if (!doc || doc.loading || doc.saving || !this.textShown()) return;
    const { report } = doc;
    const not = (why) => { editor.focus(); this.tell(cx, why, { bad: true }); };
    if (!report || doc.of !== doc.version) {
      this.askText(cx);
      return not("Not saved yet. Look at what it changes, then save again");
    }
    if (report.errors.length) return not("Nothing is saved until every line can be read");
    if (!report.n) return this.dropText(cx, doc.space, false);
    doc.saving = true;
    this.list.focus(); // nothing more is typed into it
    this.act(cx, () => ["edit", "--apply", doc.draft, "--base", doc.base, "--expect", report.stamp], {
      id: "text",
      done: () => {
        doc.gone = true;
        this.txt.unsaved.delete(doc.space);
        if (this.txt.doc === doc) this.forgetText();
      },
      fail: () => {
        doc.saving = false;
        doc.stale = true;
        if (this.txt.doc === doc && this.list.is_focused()) editor.focus();
      },
    });
  },

  // ---- the keyboard

  // The list is out of sight, so its keys do nothing.
  textKeys(cx) {
    const save = () => this.saveText(cx);
    return { escape: () => this.leaveText(cx), "cmd-enter": save, "cmd-s": save, enter: () => this.txt.editor.focus() };
  },

  textKey(k, cx) {
    const { doc, editor } = this.txt;
    if (doc.saving) return true;
    if (this.writing === editor && !TEXT_KEYS.includes(k)) return false;
    const run = this.textKeys(cx)[k];
    run?.();
    return Boolean(run);
  },

  // ---- drawing

  // Called by render, through tick: nothing here puts anything into a field.
  textTick(cx) {
    const { restore, doc, editor } = this.txt;
    if (restore && this.spaces && this.place.space && !this.error) {
      this.txt.restore = null;
      if (this.spaces.some((s) => s.id === restore.space)) cx.spawn(async (cx) => { await null; this.openText(cx, restore.space, { at: restore.at, quiet: true }); });
    }
    if (doc?.stale) { doc.stale = false; this.askText(cx); }
    // Out of sight, it may not keep the keyboard, or installs would wait for it.
    if (this.writing === editor && !this.textShown()) {
      this.writing = null;
      cx.spawn(async () => { await null; editor.blur(); });
    }
  },

  textHead(t) {
    const { space } = this.txt.doc;
    const name = this.keep("text of", [this.spaces, space], () => this.spaces.find((s) => s.id === space)?.name);
    return h_flex().h(42).flex_none().pl(16).pr(8).gap(6).items_center().border_b(1).border_color(t.border).text_size(14)
      .child(div().flex_none().font_semibold().child("Edit as text"))
      .child(div().flex_1().min_w(0).truncate().text_size(12).text_color(t.muted).child(name ?? ""))
      .child(this.iconButton("close", "close", "Keep as a draft  esc", t, (cx) => this.leaveText(cx)));
  },

  textBody(t) {
    const { doc, editor, host } = this.txt;
    if (doc.loading) return v_flex().id("text").flex_1().px(16).py(16).gap(12).accessibility_label("Loading the text").children([250, 130, 330].map((w) => this.bar(w, t, 11)));
    const late = !doc.report || doc.of !== doc.version;
    return v_flex().id("text").flex_1().min_h(0)
      .child(div().id("text-hint").flex_none().px(12).py(6).text_size(11.5).line_height("16px").text_color(t.muted).child("One task a line, two spaces more for a subtask. A pasted checklist fits in."))
      .child(v_flex().flex_1().min_h(0).pl(6).child(Editor.new(editor).font_family(host.settings().font_family).text_size(12).flex_1().min_h(0))) // in line with the words above
      .child(v_flex().id("preview").flex_none().max_h(Math.max(96, Math.round((this.height || 600) / this.zoom() * 0.35))).overflow_y_scrollbar().px(12).py(6).gap(1).border_t(1).border_color(t.border).text_size(11.5).line_height("17px").children(this.textPreview(t)))
      .child(h_flex().min_h(44).flex_none().px(10).gap(8).items_center().justify_end().border_t(1).border_color(t.border)
        .child(this.button("text-close", "Close", "esc", t, (cx) => this.leaveText(cx)))
        .child(this.button("text-save", "Save", "⌘↩", t, (cx) => this.saveText(cx)).when(late || Boolean(doc.report.errors.length), (el) => el.opacity(0.5))));
  },

  textPreview(t) {
    const { doc } = this.txt;
    const { report } = doc;
    const line = (id, text, color) => div().id(id).w_full().min_w(0).flex_none().text_color(color).child(text);
    if (doc.failed) return [line("text-failed", doc.failed, t.blocked)];
    if (!report) return [line("text-sum", "Reading", t.muted)];
    const late = doc.of !== doc.version; // it shows what an older text would do
    return [
      line("text-sum", report.errors.length ? "Nothing can be saved yet" : `${report.summary}${late ? " …" : ""}`, late ? t.muted : t.foreground).font_semibold(),
      ...report.errors.map((text, i) => line(`text-error-${i}`, text, t.blocked)),
      ...report.gone.map((text, i) => line(`text-gone-${i}`, text, t.blocked)),
      ...report.lines.map((text, i) => line(`text-change-${i}`, text, t.muted)),
      ...report.notes.map((text, i) => line(`text-note-${i}`, text, t.foreground)),
      ...(report.hidden ? [line("text-hidden", report.hidden, t.muted)] : []),
    ];
  },

  // For the foot of the list: a text that was left unsaved.
  draftStrip(t) {
    const { unsaved } = this.txt;
    if (!unsaved.size || this.place.open || this.place.scope === "plan") return null;
    const near = this.place.scope === "space" ? null : this.get(this.place.task)?.space;
    const space = [near, this.place.space].find((id) => unsaved.has(id));
    if (!space) return null;
    return [
      div().flex_1().min_w(0).truncate().text_color(t.foreground).child("A draft is kept"),
      this.link("text-resume", "Go on", t, (cx) => this.openText(cx, space)),
      this.link("text-drop", "Throw away", t, (cx) => this.dropText(cx, space)),
    ];
  },
};
