// A temporary test, not the panel: do the keys arrive, does dragging work, and
// how long does one action take? It writes what it finds to a file.

import { View, div } from "gpui-kit";
import { v_flex, h_flex, InputState, Input, ScrollHandle } from "gpui-base";
import { exec, theme, settings, keys, checking, watchFolder, readTextFile, writeTextFile, closeOverlay, props } from "herdr";
import { BIN, DIR, RESULTS } from "./config.js";

const ROW = 28;
const KEYS = [
  ["tab", "⇥", "nest"], ["shift-tab", "⇧⇥", "un-nest"], ["alt-up", "⌥↑", "move up"], ["alt-down", "⌥↓", "move down"],
  ["cmd-z", "⌘Z", "undo"], ["cmd-shift-z", "⇧⌘Z", "redo"], ["alt-cmd-z", "⌥⌘Z", "undo a run"], ["cmd-backspace", "⌘⌫", "delete"],
  ["cmd-enter", "⌘↩", "send"], ["space", "space", "finish"], [".", ".", "zoom out"], ["escape", "esc", "back"],
];
const FIELD = ["tab", "shift-tab", "cmd-z", "cmd-enter", "enter", "escape"];
const DRAGS = [["inside", "Drop a row between two others"], ["edge", "Drag to the bottom edge: does it scroll?"], ["panel", "Drop outside this window, still in Herdr"], ["app", "Drop past the left or top edge of Herdr (not if full screen)"]];

// "alt-cmd-z" and "cmd-alt-z" are the same key.
const norm = (chord) => {
  const parts = chord.split(/-(?=.)/);
  const key = parts.pop();
  return [...parts.sort(), key].join("-");
};
const middle = (list) => [...list].sort((a, b) => a - b)[Math.floor(list.length / 2)];

export default class Spike extends View {
  init(_props, cx) {
    this.rows = Array.from({ length: 60 }, (_, i) => ({ id: i, depth: i % 4 === 0 ? 0 : 1 }));
    this.at = 0;
    this.list = cx.focus_handle();
    this.scroll = ScrollHandle.new();
    this.input = InputState.new({ placeholder: "Click here, type, then press the keys on the right" });
    this.seen = { list: {}, field: {}, drags: {} };
    this.times = null;
    this.bounds = null;
    this.drag = null;
    if (checking()) return;
    const mine = new Set(KEYS.map(([k]) => norm(k)));
    this.taken = keys().filter((k) => mine.has(norm(String(k.keys)))).map((k) => `${k.keys}: ${k.action}`);
    cx.spawn((cx) => this.measure(cx));
  }

  async measure(cx) {
    const call = async (...args) => {
      const start = Date.now();
      const r = await exec(BIN, ["--dir", DIR, "--space", "test", "--as", "you", "--json", ...args]);
      if (r.code !== 0) throw new Error(r.stdout || r.stderr);
      return Date.now() - start;
    };
    try {
      const known = await exec(BIN, ["--dir", DIR, "--space", "test", "list"]);
      if (known.code !== 0) await call("spaces", "--add", "test");
      const add = [], list = [], undo = [], heard = [];
      for (let i = 0; i < 20; i++) add.push(await call("add", `Task ${i}`));
      for (let i = 0; i < 20; i++) list.push(await call("list"));
      for (let i = 0; i < 10; i++) undo.push(await call("undo"));
      // How long after starting to write do we hear of it, and how often?
      let at = [];
      const listen = async () => { for (;;) { await watchFolder(DIR); at.push(Date.now()); } };
      cx.spawn(listen);
      await exec("sleep", ["0.5"]);
      const times = [];
      for (let i = 0; i < 10; i++) {
        at = [];
        const start = Date.now();
        await call("add", `Heard ${i}`);
        await exec("sleep", ["0.6"]);
        if (at.length) heard.push(at[0] - start);
        times.push(at.length);
      }
      const sum = (l) => ({ middle: middle(l), slowest: Math.max(...l) });
      this.times = { add: sum(add), list: sum(list), undo: sum(undo), heard: sum(heard), heard_times_per_add: times };
    } catch (e) {
      this.times = { error: String(e?.message ?? e) };
    }
    await this.save();
    cx.notify();
  }

  // One write at a time: each replaces the text the one before it left.
  save() {
    const { seen, times, taken } = this;
    const text = JSON.stringify({ times, taken, zoom: settings().zoom, seen }, null, 2);
    this.saving = (this.saving ?? Promise.resolve())
      .then(async () => writeTextFile(RESULTS, text, await readTextFile(RESULTS)))
      .catch((e) => (this.failed = String(e?.message ?? e)));
    return this.saving;
  }

  note(cx, group, name, value = true) {
    this.seen[group][name] = value;
    cx.spawn(() => this.save());
    cx.notify();
  }

  key(e, cx) {
    const where = this.list.is_focused() ? "list" : "field";
    const chord = norm(e.keystroke);
    const known = KEYS.find(([k]) => norm(k) === chord) ?? (where === "field" && FIELD.includes(chord) ? [chord] : null);
    this.last = `${e.keystroke} (${where})`;
    if (known) this.note(cx, where, known[0]);
    else cx.notify();
    if (where === "field") {
      if (chord === "escape") this.list.focus();
      return;
    }
    if (chord === "escape" && this.drag) this.drag = null;
    if (chord === "down") this.at = Math.min(this.rows.length - 1, this.at + 1);
    if (chord === "up") this.at = Math.max(0, this.at - 1);
    if (chord === "tab") this.rows[this.at].depth = Math.min(3, this.rows[this.at].depth + 1);
    if (chord === norm("shift-tab")) this.rows[this.at].depth = Math.max(0, this.rows[this.at].depth - 1);
    if (chord === norm("alt-down")) this.move(this.at, this.at + 2);
    if (chord === norm("alt-up")) this.move(this.at, this.at - 1);
    this.scroll.scroll_to_item(this.at);
    cx.stop_propagation();
  }

  move(from, to) {
    if (to < 0 || to > this.rows.length) return;
    const [row] = this.rows.splice(from, 1);
    this.at = to > from ? to - 1 : to;
    this.rows.splice(this.at, 0, row);
  }

  dragTo(e, cx) {
    if (!this.drag) return;
    if (e.pressed_button !== "left") {
      // The button came up where nobody told us.
      this.note(cx, "drags", "lost", true);
      this.drag = null;
      return;
    }
    const zoom = settings().zoom || 1;
    const d = this.drag;
    d.bounds = e.bounds ?? d.bounds;
    d.x = e.position.x / zoom;
    d.y = e.position.y / zoom;
    d.moves++;
    if (!d.on && Math.hypot(d.x - d.x0, d.y - d.y0) < 5) return;
    d.on ??= Date.now();
    const b = d.bounds;
    if (b) {
      const y = d.y - b.y / zoom;
      const height = b.height / zoom;
      d.inside = y >= 0 && y <= height && d.x >= b.x / zoom && d.x <= (b.x + b.width) / zoom;
      d.to = Math.max(0, Math.min(this.rows.length, Math.round((y - this.scroll.offset().y) / ROW)));
      d.edge = y > height - 24 ? 1 : y < 24 ? -1 : 0;
    }
    cx.notify();
  }

  drop(e, cx) {
    const d = this.drag;
    this.drag = null;
    if (!d?.on) return cx.notify();
    const rate = Math.round((d.moves * 1000) / Math.max(1, Date.now() - d.on));
    const out = e.position.x < 0 || e.position.y < 0;
    if (d.inside) this.move(d.from, d.to);
    this.note(cx, "drags", d.inside ? "inside" : out ? "app" : "panel", { at: [Math.round(e.position.x), Math.round(e.position.y)], moves_per_second: rate });
  }

  row(t, r, i) {
    const here = i === this.at;
    return h_flex().id(`row-${r.id}`).h(ROW).flex_none().items_center().gap(8).pl(10 + r.depth * 18).rounded(6)
      .when(here, (el) => el.bg(this.list.is_focused() ? t.accent : t.selected).text_color(this.list.is_focused() ? t.accent_foreground : t.foreground))
      .when(this.drag?.on && this.drag.from === i, (el) => el.opacity(0.4))
      .when(!here, (el) => el.hover((s) => s.bg(t.hover)))
      .on_mouse_down("left", (e, cx) => {
        const zoom = settings().zoom || 1;
        this.at = i;
        this.list.focus();
        this.drag = { from: i, x0: e.position.x / zoom, y0: e.position.y / zoom, moves: 0 };
        cx.stop_propagation();
        cx.notify();
      })
      .child(div().size(13).rounded(3).border(1).border_color(here ? t.foreground : t.dim))
      .child(`Task ${r.id + 1}`);
  }

  tick(t, done, label, hint) {
    return h_flex().gap(8).items_center().h(20)
      .child(div().w(14).text_color(done ? t.done : t.dim).child(done ? "✓" : "○"))
      .child(div().text_color(done ? t.foreground : t.muted).child(label))
      .child(div().text_color(t.dim).child(hint));
  }

  render() {
    const t = theme();
    const d = this.drag;
    const heading = (text) => div().pt(8).text_size(11).text_color(t.dim).child(text);
    const ms = (x) => (x ? `${x.middle} ms, slowest ${x.slowest}` : "…");
    return h_flex().id("spike").size_full().bg(t.popover).text_size(12.5).text_color(t.foreground)
      .on_key_down((e, cx) => this.key(e, cx))
      .child(v_flex().id("spike-list").track_focus(this.list).relative().w(240).h_full().p(8).border_r(1).border_color(this.list.is_focused() ? t.accent : t.border)
        .child(v_flex().id("spike-rows").flex_1().min_h(0).relative().overflow_y_scrollbar().track_scroll(this.scroll)
          .on_window_mouse_move((e, cx) => this.dragTo(e, cx))
          .on_window_mouse_up("left", (e, cx) => this.drop(e, cx))
          .children(this.rows.map((r, i) => this.row(t, r, i))))
        .when(d?.on && d.inside, (el) => el.child(div().absolute().left(8).right(8).h(2).bg(t.accent).top(8 + d.to * ROW + this.scroll.offset().y))))
      .child(v_flex().id("spike-side").flex_1().h_full().p(12).gap(2).overflow_y_scrollbar()
        .on_mouse_down("left", (_e, cx) => cx.stop_propagation())
        .child(h_flex().justify_between().child(div().font_semibold().child("Herdbook: key and drag test"))
          .child(div().id("spike-close").text_color(t.dim).hover((s) => s.text_color(t.foreground)).cursor_pointer().on_click(() => closeOverlay(props().overlay)).child("Close")))
        .child(div().text_color(t.muted).child("Click a task, then press each of these:"))
        .children(KEYS.map(([k, label, hint]) => this.tick(t, this.seen.list[k], label, hint)))
        .child(heading("IN THE TEXT FIELD"))
        .child(Input.new(this.input).h(28).px(8).rounded(6).border(1).border_color(t.input).bg(t.background))
        .child(h_flex().gap(12).flex_wrap().children(FIELD.map((k) => div().text_color(this.seen.field[k] ? t.done : t.dim).child(`${this.seen.field[k] ? "✓" : "○"} ${k}`))))
        .child(heading("DRAGGING"))
        .children(DRAGS.map(([k, label]) => this.tick(t, this.seen.drags[k], label, "")))
        .child(heading("TIME PER ACTION"))
        .children(this.times?.error ? [div().text_color(t.blocked).child(this.times.error)] : [["Add", "add"], ["Read the list", "list"], ["Undo", "undo"], ["Hear of a change", "heard"]].map(([label, k]) => h_flex().justify_between().child(div().text_color(t.muted).child(label)).child(ms(this.times?.[k]))))
        .child(div().pt(8).text_color(t.dim).child(this.failed ?? `Last key: ${this.last ?? "none yet"}`)));
  }
}
