// All of a task's text, written in the place of the text: in Herdr's Markdown
// editor, with its colors, as a list is in text.js. It has no chips, so a file
// in it is a line of Markdown. It shows no hint while empty and doesn't grow by
// itself, so both are done here. Its text is asked for when it changes and when
// something happens to it, never while drawing.
import { div } from "gpui-kit";
import { v_flex, h_flex, Editor } from "gpui-base";
import { placed, rowsIn, unbroken } from "./lib.js";
import { markdownEditor } from "./text.js";

const LINE = 20; // px: a row of it
const LEAST = 6; // rows, where the page has room for them
const BESIDE = 100; // px of the panel's width that the editor doesn't get
const LETTER = 7.3; // px: a letter of it, in a font where all are as wide

// `host`: what of Herdr's the text needs, as only main.js imports from there.
export const wholeState = (host) => ({ host, editor: null, dark: null, value: "", version: 0, wrote: ["", ""], size: null });

export const wholeMethods = {
  // Made anew when the colors have changed, as they are part of it.
  wholeEditor() {
    const w = this.wholeText;
    const t = w.host.theme();
    if (w.editor && w.dark === t.is_dark) return w.editor;
    w.editor?.release();
    const editor = (w.editor = markdownEditor(w.host));
    w.dark = t.is_dark;
    editor.on("change", (_e, cx) => this.wholeChanged(cx));
    editor.on("submit", (e, cx) => { if (e.secondary) this.wholeSubmit(cx); });
    editor.on("paste_other", (_e, cx) => { if (this.edit?.whole) this.attach(cx, this.edit.id, [w.host.pasted]); });
    editor.on("focus", (_e, cx) => this.inField(cx, editor, true));
    // Leaving saves. What was refused once stays where it is.
    editor.on("blur", (_e, cx) => { this.inField(cx, editor, false); if (this.edit?.whole && !this.edit.refused && !this.browsing) this.commit(cx, false); });
    return editor;
  },

  // ---- opening, and what is typed

  // What `compose` made of `this.edit` goes into the editor. `given`: with that
  // in it, nothing is saved.
  wholeOpen(cx) {
    const { edit } = this;
    this.note = this.menu = null;
    const editor = this.wholeEditor();
    edit.shown = this.wholeFill(edit.value);
    if (edit.fresh) edit.given = edit.shown;
    editor.focus();
    this.target = edit.id;
    this.grown = true;
    cx.notify();
  },

  // Says what the editor makes of it, which is what it is compared with later.
  wholeFill(text, at = { start: 0, end: 0 }) {
    const w = this.wholeText;
    w.editor.set_value(text);
    w.editor.set_selected_range(at);
    const value = w.editor.value();
    Object.assign(w, { value, version: w.version + 1, wrote: [value, value] });
    return value;
  },

  wholeChanged(cx) {
    const w = this.wholeText;
    const value = w.editor.value();
    if (value === w.value) return;
    Object.assign(w, { value, version: w.version + 1, wrote: [value, w.wrote[0]] });
    this.keepUp(cx);
  },

  // ⌘↩, which has started a line on its way.
  wholeSubmit(cx) {
    if (!this.edit?.whole) return;
    const { editor, wrote } = this.wholeText;
    const value = editor.value();
    const { start } = editor.selected_range();
    const text = unbroken(value, start, wrote);
    const at = start - (value.length - text.length);
    if (text !== value) this.wholeFill(text, { start: at, end: at });
    this.commit(cx, true);
  },

  // Puts what was dropped or pasted where the cursor is, as typing would.
  wholePut(cx, items) {
    const { editor } = this.wholeText;
    const value = editor.value();
    const chosen = editor.selected_range();
    // An opened text has its cursor at the start, and nobody put it there.
    const at = value !== this.edit.shown || chosen.end > 0 ? chosen : { start: value.length, end: value.length };
    const next = placed(value, at, items);
    editor.set_selected_range(at);
    editor.replace(next.text.slice(at.start, next.at));
    this.wholeChanged(cx);
  },

  // ---- leaving

  // Leaving saves. `explicit`: with ⌘↩ or the button.
  wholeCommit(cx, entered, explicit) {
    const { edit } = this;
    const { editor } = this.wholeText;
    const end = () => {
      this.edit = null;
      if (entered) this.list.focus();
      cx.notify();
    };
    // Refused once, only saving puts it in the place of the newer one. Left any
    // other way, it is kept.
    if (edit.refused && !explicit) {
      this.holdWhole();
      return end();
    }
    const value = editor.value();
    const at = editor.selected_range();
    const text = value.replace(/^(\s*\n)+|\s+$/g, "");
    const untouched = value === edit.given; // then not a byte of it changes
    this.parted = { id: edit.id, value, at, text: untouched ? edit.text : text, when: Date.now() };
    end();
    if (untouched || text === edit.text) return this.holdText(edit.id, null);
    this.sending.set(edit.id, text);
    const saved = () => {
      this.textSaved(edit.id, text);
      this.holdText(edit.id, null);
    };
    this.act(cx, async (cx) => {
      // Asked now: what is in the list here may be a moment behind.
      const theirs = (await this.call(cx, ["show", this.real(edit.id)])).body ?? "";
      if (theirs === text) return saved();
      if (theirs !== edit.text) {
        Object.assign(edit, { refused: true, text: theirs });
        throw new Error("Not saved, as the text has changed");
      }
      return ["edit", edit.id, `--text=${text}`];
    }, { id: edit.id, done: saved, fail: () => this.wholeBack(edit, value, at) });
  },

  // Something else is shown next: it is saved or kept, and the list takes the
  // keyboard back.
  wholeLeave(cx) {
    if (this.writing === this.wholeText.editor) this.list.focus();
    if (this.edit?.whole) this.commit(cx, false);
  },

  // It wasn't saved. It is there again, or kept where that can't be.
  wholeBack(edit, value, at) {
    this.sending.delete(edit.id);
    if (this.edit || this.real(this.place.open) !== this.real(edit.id)) return this.holdText(edit.id, { value, base: edit.text, refused: edit.refused });
    this.edit = Object.assign(edit, { given: null });
    this.wholeFill(value, at);
    if (this.list.is_focused()) this.wholeText.editor.focus();
  },

  // A change to a task's text has landed.
  textSaved(id, text) {
    if (this.sending.get(id) === text) this.sending.delete(id);
    // What was opened while it was on its way is made from it.
    if (this.edit?.whole && this.edit.id === id && this.edit.after) this.edit.text = this.get(id)?.task.body ?? "";
  },

  // ---- what wasn't saved. Every panel sees it, as with a note

  textHeld(id) {
    const { shared, key } = this.wholeText.host;
    return shared(key)?.[this.real(id)] ?? null;
  },

  // `draft`: { value, base, refused }. Null: there is none any more. That of a
  // task that is gone stays, as undo may bring it back.
  holdText(id, draft) {
    const { shared, setShared, key } = this.wholeText.host;
    const had = shared(key) ?? {};
    const all = { ...had };
    delete all[this.real(id)];
    if (draft) all[this.real(id)] = draft;
    if (JSON.stringify(all) !== JSON.stringify(had)) setShared(key, all);
  },

  holdWhole() {
    const { edit } = this;
    const value = this.wholeText.editor.value();
    if (value !== edit.given) this.holdText(edit.id, { value, base: edit.text, refused: edit.refused });
  },

  // ---- what happens around it

  // The list was read again. What nobody has touched shows what it says now.
  wholeTaken() {
    const { edit } = this;
    if (!edit?.whole) return;
    const at = this.get(edit.id);
    if (!at) return this.holdWhole(); // it is gone, and may come back with undo
    const body = at.task.body ?? "";
    const { editor } = this.wholeText;
    if (body === edit.text || editor.value() !== edit.given) return;
    const { start, end } = editor.selected_range();
    const value = this.wholeFill(body, { start: Math.min(start, body.length), end: Math.min(end, body.length) });
    Object.assign(edit, { text: body, given: value, shown: value });
  },

  // Called by render, through tick. Out of sight, it is saved or kept, and may
  // not hold the keyboard.
  wholeTick(cx) {
    const { editor } = this.wholeText;
    const { edit } = this;
    if (edit?.whole && this.spaces && this.real(this.place.open) === this.real(edit.id)) return;
    if (this.writing === editor) {
      this.writing = null;
      cx.spawn(async () => { await null; editor.blur(); });
    }
    if (edit?.whole && this.spaces && !this.browsing) cx.spawn(async (cx) => { await null; if (this.edit === edit) { this.commit(cx, false); cx.notify(); } });
  },

  // ---- drawing

  // The editor doesn't grow by itself: as high as its text, at least a few rows,
  // at most what the page has. Worked out anew only when one of those changes.
  wholeHeight() {
    const w = this.wholeText;
    const { height } = this.page.viewport_size();
    const width = this.width / this.zoom();
    const key = `${w.version} ${width} ${height}`;
    if (w.size?.key !== key) {
      const most = this.fits(LINE, 1000, w.value);
      const rows = rowsIn(w.value, Math.max(10, Math.floor((width - BESIDE) / LETTER)), most);
      w.size = { key, h: Math.min(most, Math.max(LEAST, rows + 1)) * LINE };
    }
    return w.size.h;
  },

  // In the place of the text.
  whole(t) {
    const w = this.wholeText;
    const { editor, value } = w;
    const { id } = this.edit;
    const h = this.wholeHeight();
    return v_flex().id("whole").w_full().gap(7).pl(10).pr(6).py(7).rounded(9).border_1().border_color(t.input).cursor_text().on_mouse_down("left", (_e, cx) => { cx.stop_propagation(); editor.focus(); })
      .child(h_flex().w_full().gap(6).items_end()
        .child(v_flex().relative().flex_1().min_w(0).h(h)
          .child(Editor.new(editor).font_family(w.host.settings().font_family).text_size(12).line_height(`${LINE}px`).flex_1().min_h(0))
          // On top, as the editor may paint what is behind it, and where its first letter goes.
          .when(!value, (el) => el.child(div().id("whole-hint").absolute().left(6).top(0).right(0).truncate().text_size(12).line_height(`${LINE}px`).text_color(t.muted).child("Add a description"))))
        .child(this.clip(id, editor, t)))
      .children([this.thumbs(value, t)].filter(Boolean));
  },

  saveRow(t) {
    const { refused } = this.edit;
    return h_flex().min_h(46).flex_none().pl(16).pr(10).gap(8).items_center().border_t(1).border_color(t.border)
      .child(div().flex_1().min_w(0).truncate().text_size(12).text_color(refused ? t.blocked : t.muted).child(refused ? "Saving replaces a newer text" : "Markdown works here"))
      .child(this.button("save", "Save", "⌘↩", t, (cx) => this.commit(cx, false, true)));
  },

  // On a task's page: what was written there and isn't saved.
  heldStrip(task, t) {
    if (!this.textHeld(task.id)) return null;
    return h_flex().id("held").w_full().flex_none().pt(4).gap(10).items_center().text_size(12)
      .child(div().flex_1().min_w(0).truncate().child("A draft is kept"))
      .child(this.link("held-open", "Go on", t, (cx) => this.compose(cx, task.id)))
      .child(this.link("held-drop", "Throw away", t, () => this.holdText(task.id, null)));
  },
};
