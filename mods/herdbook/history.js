// The history: every change to the list, newest first, with the days as
// headings, a run as one block that opens, and each day's backup. It is shown as
// a task's text is, in the pane or in place of the list.
import { div } from "gpui-kit";
import { v_flex, h_flex, ScrollHandle } from "gpui-base";
import { GONE, initial, spaceIn } from "./lib.js";

export const HISTORY = "history"; // where a task's id goes, for what is open

const PAGE = 200; // changes read at once
const RUN = 10_000; // ms: shorter pauses than this make a run, as in store.rs
const MANY = 4; // from so many on, a run is a block
const HEIGHT = { day: 30, run: 32, change: 30, backup: 30 };
const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const KEYS = [
  ["Move between changes", "↑ ↓  or  j k"], ["Open a run, or close it", "→  ←"], ["What can be done with one", "↩"],
  ["Undo and redo", "⌘Z  ⇧⌘Z"], ["Undo everything since you last paused", "⌥⌘Z"], ["Back and forward", "[  ]"], ["Close the history", "z  or  esc"],
];

const two = (n) => String(n).padStart(2, "0");
export const dayOf = (at) => { const d = new Date(at); return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`; };
const clock = (at) => { const d = new Date(at); return `${two(d.getHours())}:${two(d.getMinutes())}`; };
const stop = (_e, cx) => cx.stop_propagation();

export function dayName(day, now) {
  if (day === dayOf(now)) return "Today";
  const before = new Date(now);
  before.setDate(before.getDate() - 1);
  if (day === dayOf(before)) return "Yesterday";
  const [year, month, date] = day.split("-").map(Number);
  return `${DAYS[new Date(year, month - 1, date).getDay()]} ${date} ${MONTHS[month - 1]}${year === new Date(now).getFullYear() ? "" : ` ${year}`}`;
}

// What there is to draw, top to bottom. `open`: the runs that are open, each by
// the number of its oldest change. `done`: nothing older is left to read.
export function historyRows(entries, backups, open, done) {
  const rows = [];
  const left = [...backups].sort((a, b) => (a.day < b.day ? 1 : -1));
  let day = null;
  const head = (next) => { if (next !== day) rows.push({ kind: "day", key: `day-${(day = next)}`, day }); };
  // A day's backup is from before its first change, so it ends that day.
  const copies = (after) => {
    while (left.length && left[0].day > after) {
      const backup = left.shift();
      head(backup.day);
      rows.push({ kind: "backup", key: `backup-${backup.day}`, backup });
    }
  };
  const line = (entry, inRun) => ({ kind: "change", key: `change-${entry.n}`, entry, inRun });
  for (let i = 0, j; i < entries.length; i = j) {
    const on = dayOf(entries[i].at);
    for (j = i + 1; j < entries.length && entries[j].by === entries[i].by && entries[j - 1].at - entries[j].at <= RUN && dayOf(entries[j].at) === on; j++);
    copies(on);
    head(on);
    const run = entries.slice(i, j);
    if (run.length < MANY) {
      rows.push(...run.map((entry) => line(entry, false)));
      continue;
    }
    const id = run.at(-1).n;
    rows.push({ kind: "run", key: `run-${id}`, id, entries: run, open: open.has(id) });
    if (open.has(id)) rows.push(...run.map((entry) => line(entry, true)));
  }
  if (done) copies("");
  return rows;
}

// Where each row starts, and last where they all end.
export function topsOf(rows) {
  const tops = [0];
  for (const row of rows) tops.push(tops.at(-1) + HEIGHT[row.kind]);
  return tops;
}

// The rows in view, and `extra` px on either side of them: from, and up to.
export function between(tops, offset, view, extra) {
  const at = (y) => { // the row that is at this height
    let low = 0, high = tops.length - 1;
    while (low < high) {
      const mid = (low + high) >> 1;
      if (tops[mid + 1] <= y) low = mid + 1;
      else high = mid;
    }
    return low;
  };
  return { from: at(offset - extra), to: Math.min(tops.length - 1, at(offset + view + extra) + 1) };
}

// What `undo --run` would take back, as far as it is read here.
export function latestRun(entries) {
  const out = [];
  for (const e of entries) {
    if (!e.from) continue; // somebody else's, or undone
    if (out.length && out.at(-1).at - e.at > RUN) break;
    out.push(e);
  }
  return out.map((e) => e.n);
}

export const historyState = () => ({
  entries: null, backups: [], done: false, stale: true, reading: false, error: null,
  open: new Set(), opened: 0, // the runs that are open, and how often that changed
  at: null, target: null, // the row the keys are on, and the one to bring into view
  scroll: ScrollHandle.new(), range: null, seen: null,
  pane: null, // the pane shows it: { tab, came: it opened for this, seen }
});

// Methods of the list, and with it of the pane.
export const historyMethods = {
  // ---- where it is shown

  // `z`, and the button with the clock.
  toggleHistory(cx) {
    this.menu = null;
    const h = this.hist;
    if (this.place.open === HISTORY || (h.pane && h.pane.tab === this.tab())) return this.closeHistory(cx);
    Object.assign(h, { stale: true, at: null });
    h.scroll.scroll_to_item(0);
    if (this.beside()) h.pane = { tab: this.tab(), came: false, seen: true };
    else {
      const agent = this.roomBeside();
      if (!agent) return this.go(cx, { open: HISTORY });
      h.pane = { tab: this.tab(), came: true, seen: false };
      this.openBeside(agent, HISTORY);
      this.back();
    }
    cx.notify();
  },

  closeHistory(cx) {
    this.menu = null;
    const { pane } = this.hist;
    this.hist.pane = null;
    if (this.place.open === HISTORY) {
      if (this.trail.past.length) this.travel(cx, "back");
      else this.go(cx, {});
    } else if (pane?.came) this.shut();
    cx.notify();
  },

  // Forgets that the pane shows it, once the pane is gone.
  keptBeside() {
    const { pane } = this.hist;
    if (!pane || pane.tab !== this.tab()) return false; // without a terminal there is no tab
    if (this.beside()) pane.seen = true;
    else if (pane.seen) this.hist.pane = null;
    return Boolean(this.hist.pane);
  },

  showFromHistory(cx, id) {
    if (this.place.open === HISTORY) this.closeHistory(cx);
    this.list.focus();
    this.reveal(id, true);
    if (this.rows().some((r) => r.id === id)) return;
    this.toList(cx, "space", id);
    this.reveal(id, true);
  },

  // ---- reading

  historyTick(cx) {
    const h = this.hist;
    if (h.reading) {
      if (Date.now() - h.asked < GONE) return;
      h.stale = true;
    }
    if (h.stale) return this.readHistory(cx);
    if (h.done || h.error || !h.entries) return;
    // The older ones are read before the end is reached.
    const { tops } = this.historyLines();
    if (h.scroll.offset().y + (h.scroll.viewport_size().height || 600) + 600 >= tops.at(-1)) this.readHistory(cx, true);
  },

  // All that is on screen anew, or with `more` the next page.
  readHistory(cx, more = false) {
    const h = this.hist;
    h.reading = true;
    h.asked = Date.now();
    if (!more) h.stale = false;
    cx.spawn(async (cx) => {
      try {
        const count = more ? PAGE : Math.max(PAGE, h.entries?.length ?? 0);
        const page = await this.call(cx, ["history", "-n", String(count), ...(more ? ["--before", String(h.entries.at(-1).n)] : [])]);
        if (!more) h.backups = (await this.call(cx, ["backups"])).backups;
        h.entries = more ? [...h.entries, ...page] : page;
        h.done = page.length < count;
        h.error = null;
      } catch (e) {
        h.error = e.message;
      }
      h.reading = false;
      cx.notify();
    });
  },

  // Worked out once for what was read, however often it is drawn.
  historyLines() {
    const h = this.hist;
    return this.keep("history", [h.entries, h.backups, h.done, h.opened], () => {
      const entries = h.entries ?? [];
      const rows = historyRows(entries, h.backups, h.open, h.done);
      return { rows, tops: topsOf(rows), undo: entries.some((e) => e.from), redo: entries.some((e) => e.to), latest: latestRun(entries) };
    });
  },

  // ---- what can be done

  openRun(id) {
    const h = this.hist;
    if (!h.open.delete(id)) h.open.add(id);
    h.opened++;
  },

  // `what` was asked for, if that says more than what the command answers.
  historyStep(cx, args, what) {
    this.act(cx, () => args, {
      done: (r, cx) => {
        const [verb, how] = args;
        const word = verb === "undo" ? "Undid" : "Redid";
        const n = r.labels.length;
        const text = !n ? (r.outcome?.kept ? "Nothing left to take back: it has changed since" : `Nothing to ${verb}`)
          : what ? `${word} ${what}` : n > 1 ? `${word} ${n} changes` : `${word}: ${r.labels[0].replace(/^(Undo|Redo): /, "")}`;
        this.streak = { n: 0, at: 0 };
        this.tell(cx, text, how === "--only" ? { undo: true } : {}); // taking back by number is a change itself
      },
    });
  },

  // The button of a block: all of it that is in effect, or if none is, back.
  runStep(cx, { entries }, back) {
    const some = entries.filter((e) => e.on === back);
    const { latest } = this.historyLines();
    // Your latest run is undone the way ⌥⌘Z does it.
    const run = back && some.length === latest.length && some.every((e) => latest.includes(e.n));
    this.historyStep(cx, run ? ["undo", "--run"] : [back ? "undo" : "redo", "--only", some.map((e) => e.n).join(",")], some.length > 1 ? `${some.length} changes` : null);
  },

  entryMenu(by, { n, on, from, to, stuck, task }) {
    const step = (...args) => (cx) => this.historyStep(cx, args.map(String));
    const items = [];
    if (from > 1) items.push({ label: "Undo everything from here on", about: `${from} changes`, run: step("undo", "--from", n) });
    if (to > 1) items.push({ label: "Redo everything up to here", about: `${to} changes`, run: step("redo", "--to", n) });
    if (stuck) items.push({ label: `Can't be ${on ? "undone" : "redone"}: ${stuck}`, off: true });
    else items.push({ label: on ? "Undo only this" : "Redo only this", run: step(on ? "undo" : "redo", "--only", n) });
    if (task && this.get(task)) items.push({ label: "Show the task", gap: true, run: (cx) => this.showFromHistory(cx, task) });
    this.historyMenu(by, items);
  },

  historyMenu(by, items) {
    let key = 0;
    this.menu = { by, at: Math.max(0, items.findIndex((item) => !item.off)), quick: true, items: items.map((item) => (item.off ? item : { ...item, key: String(++key) })) };
  },

  // What going back would change is asked for when the menu opens.
  backupMenu(cx, by, { day, open }) {
    this.historyMenu(by, [{ label: open === null ? "This backup can't be read" : "Looking what it would change…", off: true }]);
    if (open === null) return;
    const { menu } = this;
    menu.loading = true;
    cx.spawn(async (cx) => {
      let items;
      try {
        const { tally, answers } = await this.call(cx, ["restore", day]);
        items = tally
          ? [{ label: "Go back to this list", run: (cx) => this.act(cx, () => ["restore", day, "--yes"]) }, { label: tally, off: true },
            ...(answers.length ? [{ label: `Changes the answer${answers.length > 1 ? "s" : ""} of ${answers.map((n) => `#${n}`).join(", ")}`, off: true }] : [])]
          : [{ label: "The list reads as it did then", off: true }];
      } catch (e) {
        items = [{ label: e.message, off: true }];
      }
      menu.loading = false;
      if (this.menu !== menu) return; // closed by now
      this.historyMenu(by, items);
      cx.notify();
    });
  },

  // ---- the keyboard

  historyKeys(cx) {
    const h = this.hist;
    const rows = this.historyLines().rows.filter((r) => r.kind !== "day");
    const i = rows.findIndex((r) => r.key === h.at);
    const row = rows[i];
    const to = (j) => {
      const next = rows[Math.max(0, Math.min(rows.length - 1, j))];
      if (next) h.at = h.target = next.key;
    };
    const enter = () => {
      if (!row) return to(0);
      if (row.kind === "run") return this.openRun(row.id);
      h.target = row.key; // its menu is beside it, so it has to be in view
      if (row.kind === "change") this.entryMenu(row.key, row.entry);
      else this.backupMenu(cx, row.key, row.backup);
    };
    const turn = (open) => () => { if (row?.kind === "run" && row.open !== open) this.openRun(row.id); };
    const close = () => this.closeHistory(cx);
    return {
      down: () => to(i + 1), j: () => to(i + 1), up: () => to(i - 1), k: () => to(i - 1),
      home: () => to(0), end: () => to(rows.length - 1), enter, space: enter,
      right: turn(true), l: turn(true), left: turn(false), h: turn(false),
      "cmd-z": () => this.step(cx, "undo"), "cmd-shift-z": () => this.step(cx, "redo"), "alt-cmd-z": () => this.step(cx, "undo", true),
      z: close, escape: close,
      "?": () => (this.menu = { title: "Keys", at: 0, keys: true, items: KEYS.map(([label, key]) => ({ label, key })) }),
    };
  },

  // ---- drawing

  historyHead(t, ...buttons) {
    const { undo, redo } = this.historyLines();
    const text = (id, label, key, on, go) => div().id(id).flex_none().h(24).px(7).flex().items_center().rounded(6).text_size(12).font_medium().accessibility_label(label).tooltip(key)
      .text_color(on ? t.foreground : t.muted)
      .when(on, (el) => el.cursor_pointer().hover((s) => s.bg(t.hover)).on_click((_e, cx) => { this.menu = null; go(cx); cx.notify(); }))
      .child(label);
    return h_flex().h(42).flex_none().pl(16).pr(8).gap(2).items_center().border_b(1).border_color(t.border)
      .child(div().flex_1().min_w(0).truncate().text_size(14).font_semibold().child("History"))
      .child(text("history-undo", "Undo", "⌘Z", undo, (cx) => this.step(cx, "undo")))
      .child(text("history-redo", "Redo", "⇧⌘Z", redo, (cx) => this.step(cx, "redo")))
      .children(buttons);
  },

  historyView(t) {
    const h = this.hist;
    if (!h.entries) {
      if (h.error) return this.message(t, "The history can't be read", [h.error], ["Try again", () => (h.stale = true)]);
      return v_flex().id("past-loading").flex_1().px(16).py(16).gap(16).accessibility_label("Loading the history").children([250, 190, 230, 160].map((w) => this.bar(w, t, 11)));
    }
    const { rows, tops } = this.historyLines();
    const view = h.scroll.viewport_size().height || 600;
    let range = between(tops, h.scroll.offset().y, view, 300);
    const target = h.target ? rows.findIndex((r) => r.key === h.target) : -1;
    h.target = null;
    if (target >= 0) {
      if (target < range.from || target >= range.to) range = between(tops, Math.max(0, target >= range.to ? tops[target + 1] - view : tops[target]), view, 120);
      h.scroll.scroll_to_item(target - range.from + 1);
    }
    h.range = range;
    const kinds = { day: (row) => this.dayRow(row, t), run: (row) => this.runRow(row, t), change: (row) => this.changeRow(row, t), backup: (row) => this.backupRow(row, t) };
    const list = v_flex().id("past-rows").flex_1().min_h(0).overflow_y_scrollbar().track_scroll(h.scroll)
      .on_scroll_wheel((e, cx) => this.historyScrolled(cx, e.delta.y))
      .on_window_mouse_move((e, cx) => { if (e.pressed_button === "left") this.historyScrolled(cx); })
      .on_window_mouse_up("left", (_e, cx) => this.historyScrolled(cx))
      .child(div().h(tops[range.from]).flex_none())
      .children(rows.slice(range.from, range.to).map((row) => kinds[row.kind](row)))
      .child(div().h(tops.at(-1) - tops[range.to]).flex_none())
      .when(!rows.length, (el) => el.child(div().px(16).py(12).line_height("19px").text_color(t.muted).child("Nothing yet. Every change to the list shows up here, yours and the agents’.")))
      .when(!h.done, (el) => el.child(div().px(16).py(9).flex_none().child(this.bar(180, t, 11))));
    return v_flex().id("past").flex_1().min_h(0).child(list)
      .child(div().flex_none().px(16).py(8).border_t(1).border_color(t.border).text_size(11.5).line_height("16px").text_color(t.muted)
        .child("⌘Z takes back your own changes only. A backup is kept for each of the last 14 days."));
  },

  historyScrolled(cx, by = 0) {
    const h = this.hist;
    const { y } = h.scroll.offset();
    if (!h.range || (!by && y === h.seen)) return;
    h.seen = y;
    const { tops } = this.historyLines();
    const view = h.scroll.viewport_size().height || 600;
    const at = Math.max(0, y - by);
    const { from, to } = between(tops, at, view, 100);
    if (from < h.range.from || to > h.range.to || (!h.done && at + view + 600 >= tops.at(-1))) cx.notify();
  },

  dayRow({ key, day }, t) {
    return h_flex().id(key).h(HEIGHT.day).flex_none().px(16).items_center().text_size(11.5).font_semibold().text_color(t.muted).child(dayName(day, Date.now()));
  },

  historyRow(key, height, t) {
    return h_flex().id(key).h(height).flex_none().mx(8).px(8).gap(8).items_center().rounded(6).cursor_pointer().text_size(12.5)
      .when(this.hist.at === key && this.list.is_focused(), (el) => el.bg(t.selected)).hover((s) => s.bg(t.hover));
  },

  // Who made it, in the color of the agent's space.
  chip(who, t) {
    const spaces = this.keep("spaceNames", [this.spaces], () => new Map((this.spaces ?? []).map((s) => [s.name, s])));
    const color = who === "you" ? t.muted : this.color(spaces.get(spaceIn(who))) ?? t.muted;
    return div().id("who").size(16).flex_none().flex().items_center().justify_center().rounded(8).border_1().border_color(color).text_size(9.5).font_semibold().text_color(t.foreground)
      .tooltip(who === "you" ? "You" : who).child(initial(who));
  },

  changeRow({ key, entry, inRun }, t) {
    const { by, label, at, on } = entry;
    const row = this.historyRow(key, HEIGHT.change, t)
      .when(Boolean(inRun), (el) => el.pl(29))
      .when(this.menu?.by !== key, (el) => el.tooltip(label))
      .child(this.chip(by, t))
      .child(div().flex_1().min_w(0).truncate().text_color(on ? t.foreground : t.muted).child(label))
      .when(!on, (el) => el.child(div().flex_none().text_size(11).text_color(t.muted).child("undone")))
      .child(div().flex_none().text_size(11).text_color(t.muted).child(clock(at)));
    return this.popover(key, row, t, () => { this.hist.at = key; this.entryMenu(key, entry); }).flex_none();
  },

  runRow(run, t) {
    const { key, id, entries, open } = run;
    const on = entries.filter((e) => e.on).length;
    const seconds = Math.max(1, Math.round((entries[0].at - entries.at(-1).at) / 1000));
    const button = h_flex().id(`all-${id}`).flex_none().h(22).px(6).items_center().rounded(5).text_size(11.5).font_semibold().cursor_pointer().hover((s) => s.bg(t.selected))
      .on_mouse_down("left", stop).on_click((_e, cx) => { cx.stop_propagation(); this.menu = null; this.runStep(cx, run, on > 0); cx.notify(); })
      .child(on ? `Undo all ${on}` : `Redo all ${entries.length}`);
    return this.historyRow(key, HEIGHT.run, t).tooltip(`Made within ${seconds} second${seconds > 1 ? "s" : ""}`)
      .on_click((_e, cx) => { this.hist.at = key; this.menu = null; this.openRun(id); cx.notify(); })
      .child(this.glyph(open ? "chevron-down" : "chevron-right", 11, t.muted))
      .child(this.chip(entries[0].by, t))
      .child(div().flex_1().min_w(0).truncate().font_medium().child(`${entries.length} changes`))
      .child(div().flex_none().text_size(11).text_color(t.muted).child(clock(entries[0].at)))
      .child(button);
  },

  backupRow({ key, backup }, t) {
    const row = this.historyRow(key, HEIGHT.backup, t)
      .when(this.menu?.by !== key, (el) => el.tooltip("The list as it was before the first change of this day"))
      .child(div().w(16).flex_none().flex().justify_center().child(this.glyph("history", 12, t.muted)))
      .child(div().flex_1().min_w(0).truncate().text_color(t.muted).child("Daily backup"))
      .child(div().flex_none().text_size(11).text_color(t.muted).child(backup.open === null ? "can't be read" : `${backup.open} open`));
    return this.popover(key, row, t, (cx) => { this.hist.at = key; this.backupMenu(cx, key, backup); }).flex_none();
  },
};
