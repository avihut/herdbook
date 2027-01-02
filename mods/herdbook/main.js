// The side panel: a nested list of tasks that follows the space you are in.
// Every rule about tasks is in the `herdbook` command; what the panel works out
// by itself is in lib.js.

import { View, div, image, svg } from "gpui-kit";
import { v_flex, h_flex, Button, InputState, Input, TextareaState, Textarea, TextView, HoverCard, Popup, ScrollHandle } from "gpui-base";
import { checking, focused, keys, nextCommand, openOverlay, panes, pickFiles, props, readTextFile, run, setShared, settings, shared, terminals, theme, watchFolder, writeTextFile } from "herdr";
import { awayMethods, awayState } from "./away.js";
import { HISTORY, historyMethods, historyState } from "./history.js";
import { agents, ask, attach, bring, copyAt, FAR, folder, here, isHere, link, machines, play, readDraft, reveal, shelf, spaces, there, writeDraft } from "./host.js";
import { textMethods, textState } from "./text.js";
import { wholeMethods, wholeState } from "./whole.js";
import { checkAt, addArgs, address, advised, age, agentName, ago, allLabels, answerArgs, answerLabel, answerOf, ASIDE, ASKS, assumed, asTyped, blocked, brief, byId, byUse, canStart, chipped, closedSpaces, couldWait, cut, DONE, each, fade, find, fitLabels, fitted, gist, GONE, groupOf, guess, hasLabel, HELD, herdrSpaces, initial, INTO, inView, isAsked, isDone, isDark, isFile, isHead, isMention, keyMove, kindOf, labelChoices, landing, left, linksIn, local, LOST, marked, mentioned, moveArgs, nearest, nestDraft, newTasks, nextAsk, nextGroup, numberWidth, opening, over, past, pictureOf, pieces, PILL, placed, planCount, planFolders, planFrom, planId, planKey, planNews, planRows, portions, progress, project, projects, prose, putTask, readable, ringed, rowsOf, sameLabel, short, SORTS, spaceIn, STATUSES, statusRows, STOPPED, taskChoices, TODO, travel, unbroken, visit, waits, waitsFor, whereabouts, withDraft, withoutImages } from "./lib.js";

const MOD = "mods/herdbook";
export const NAME = MOD.split("/")[1]; // a development copy has another one, and shares nothing with the real panel
export const READER = `${NAME}-read`; // the pane beside an agent that shows one task: mods/herdbook-read
export const LOOK = `${NAME}-look`; // a task's pictures, large: mods/herdbook-look
export { HISTORY };
const STEP = 24; // how far each level moves in
const EDGE = 5; // beside a row
const LEAD = 30; // where the first level starts, after its arrow and the dot of something new
const BOX = 14; // a checkbox
const GAP = 8; // from one part of a row to the next
const TOOLS = 42; // the buttons of a task's row
const TIGHT = 150; // a title with less room than this may send the facts beside it to the line below
const WIDTH = 368; // what a pane of its own needs
const COLUMNS = 145; // what a terminal needs, so that 80 are left beside the pane
const TALL = 420; // a picture in a text is no higher than this
const FADE = { duration: 140, easing: "ease-out" };
const GLOW = { in: { duration: 450, easing: "ease-out" }, out: { duration: 250, easing: "ease-out" } };
const PAINT = 50; // ms: by then, what was described has been drawn
const NARROW = 350; // below this, four tabs move closer together
const SLOW = 200; // ms: what takes longer shows that it is going on
const RECENT = 600_000; // ms: for so long, what is dropped lands where the cursor was
const RETRY = 3000; // ms: until what failed is tried again
const MANY = 30; // tasks in the menu of `w`: beyond that, type to find them
const UNHEARD = 60_000; // ms: until the list is read again, should Herdr have forgotten to tell of a change
const SIGHT = 60_000; // ms: a panel that wasn't drawn for this long is out of sight
const RUN = 10_000; // ms: changes with shorter pauses than this are undone together
const LATE = 3_600_000; // ms: after this, nobody wonders any more which task an agent meant
const FRESH = 10_000; // ms: how often a plan on screen is looked at for changes
const PASTED = "--pasted"; // instead of a file: what was copied
const attaching = ({ n, at }) => (n > 1 ? `Attaching ${Math.min(at + 1, n)} of ${n}` : "Attaching");
const gutter = (depth) => LEAD + depth * STEP; // where a row's checkbox starts
const center = (depth) => gutter(depth) + BOX / 2; // its middle, which is where the arrows of the next level are
const SCOPES = { space: "This space", project: "Project", all: "All", plan: "Plan" };
const COLORS = { ansi6: "#22a99a", ansi3: "#e3814f", ansi4: "#5b8def", ansi5: "#8b7cf6", ansi2: "#3fae6a", ansi1: "#d9649a" };

const KEYS = [
  ["Move between tasks", "↑ ↓  or  j k"], ["Previous and next group", "{  }"], ["Fold, or go to the parent", "←  or  h"], ["Unfold, or go inside", "→  or  l"],
  ["New task below", "↩"], ["New subtask", "⇧↩"], ["Finish or reopen", "space"], ["In progress, or not", "s"], ["Every status", "⇧S"], ["Edit the title, or the text you are reading", "e"], ["Go to the checks in a text, tick one, and leave them", "→  space  ←"], ["Write a note at the check you are at", "↩"], ["Add a description while you type a title", "⇧↩"],
  ["Next question for you", "n"], ["Next new task", "u"], ["Mark all new tasks as seen", "⇧U"], ["Clear the highlight", "x"], ["Choose or tick an option, send the answer", "1 2 3  ⌘↩"], ["None of them, where you can tick several", "0"],
  ["Nest and un-nest", "⇥  ⇧⇥"], ["Move up or down", "⌥↑  ⌥↓"], ["Move to another space", "m"], ["Assign", "a"], ["Importance: high, low, normal", "p"], ["Labels", "t"], ["Waits for another task", "w"],
  ["Open its text, or close it", "o"], ["Mention it in a chat", "drag it there"], ["Attach a file to its text", "drop it here"], ["See its pictures, movies and pages large", "c"], ["Delete", "⌫"], ["Undo and redo", "⌘Z  ⇧⌘Z"], ["Undo everything since you last paused", "⌥⌘Z"], ["The history of every change", "z"],
  ["Outline, or by status", "v"], ["Grouping and sorting", "⇧V"], ["Edit as text, or paste a list", "⇧E"], ["Hide finished tasks", "d"],
  ["Next tab", "."], ["Back and forward", "[  ]"], ["Filter", "/"], ["Back to the terminal", "esc"],
];
const PLAN_KEYS = [
  ["Move between rows", "↑ ↓  or  j k"], ["Previous and next heading", "{  }"], ["Fold, or go to the heading", "←  or  h"], ["Unfold, or go inside", "→  or  l"],
  ["Make it a task, or go to its task", "m"], ["Read all of it", "o  or  ↩"], ["Show finished rows", "d"], ["Undo and redo", "⌘Z  ⇧⌘Z"], ["The history of every change", "z"],
  ["Next tab", "."], ["Back and forward", "[  ]"], ["Filter", "/"], ["Back to the terminal", "esc"],
];
// What these do to a task, nothing does to a row of the plan.
const EDITS = ["shift-enter", "space", "s", "shift-s", "e", "shift-e", "tab", "shift-tab", "alt-up", "alt-down", "a", "p", "t", "w", "backspace", "delete"];

// "alt-cmd-z" and "cmd-alt-z" are the same key.
const norm = (chord) => {
  const parts = chord.split(/-(?=.)/);
  const key = parts.pop();
  return [...parts.sort(), key].join("-");
};
const icon = (name, size, color) => svg(`${MOD}/${name}.svg`).size(size).flex_none().text_color(color);
const load = (key, other) => { try { return JSON.parse(localStorage.getItem(key)) ?? other; } catch { return other; } };
const drawn = (text) => pieces(text).filter((p) => p.file).length; // its pictures
const amber = (t) => (isDark(t.background) ? "#e9a23b" : "#9a5200"); // what waits on you. The theme's red is for errors
const marker = (t) => (isDark(t.background) ? "#4da3ff" : "#1f7ae0"); // what an agent highlights
const blue = (t) => (isDark(t.background) ? "#5d9ff2" : "#2463b8"); // what is new
const NOTE = "note/"; // what files are attached to, before the key of a note at a check
const REST = 800; // ms: a task that was selected this long has been looked at
const stop = (_e, cx) => cx.stop_propagation();
// Over the still of a movie or a page: a click plays or opens it.
const playBadge = (w, h, busy, sign) => {
  const size = Math.min(44, w - 8, h - 8);
  return h_flex().absolute().left(0).top(0).w(w).h(h).items_center().justify_center()
    .child(div().size(size).rounded_full().flex().items_center().justify_center().bg("#000000b0").child(busy ? icon("spinner", size * 0.45, "#ffffff").spin(900) : icon(sign, size * 0.45, "#ffffff")));
};
// On a very busy computer, Herdr may never say what became of something. Whatever
// waits for that would wait forever.
const within = (cx, ms, what) => new Promise((go, fail) => {
  const timer = cx.timer.after(ms, () => fail(Object.assign(new Error("Herdr didn't say what became of it"), { lost: true })));
  what.then(go, fail).finally(() => timer.cancel());
});

export default class Herdbook extends View {
  init(_props, cx) {
    this.pair = props()?.pair; // given by a layout that has both the list and the pane
    this.inside = Boolean(props()?.overlay);
    this.list = cx.focus_handle();
    this.scroll = ScrollHandle.new();
    this.page = ScrollHandle.new(); // the same for the text of a task
    this.hist = historyState();
    this.txt = textState({ read: readDraft, write: writeDraft, settings, theme });
    this.txt.restore = load("text", null);
    this.editorFor();
    this.wholeText = wholeState({ theme, settings, shared, setShared, key: `${NAME}.held`, pasted: PASTED });
    this.wholeEditor(); // all of a task's text, see whole.js
    this.sending = new Map(); // the texts that are on their way, by task
    this.pageOf = null; // that task
    this.most = 10; // rows a note grows to
    this.heights = new Map(); // of the rows drawn so far
    this.width = 360;
    this.spaces = null; // null: not read yet
    this.error = null;
    this.want = SCOPES[load("scope")] ? load("scope") : "space"; // the tab last chosen
    this.place = { space: null, scope: this.want, task: null, open: null };
    this.trail = { past: [], future: [] };
    this.folded = new Set(load("folded", []));
    this.folds = 0; // how often something was folded or unfolded
    this.kept = {};
    this.hideDone = load("hideDone", false);
    this.byStatus = load("byStatus", false); // or else the outline, arranged by hand
    this.sort = load("sort", "importance");
    if (!SORTS[this.sort]) this.sort = "importance";
    this.lift = load("lift", true); // what waits on you is at the top of the outline
    this.allDone = false; // by status, or only the latest few
    this.plans = new Map(); // what is known of each project's plan, by the id of its top space
    this.texts = new Map(); // what rows of plans say, read when they are opened
    this.previews = new Map(); // of the pages behind links. undefined: on its way, null: there is none
    this.planDone = load("planDone", false);
    this.aside = null; // what was selected before going to the plan, or to the tasks
    this.turn = Promise.resolve(); // one command at a time, in the order they were asked for
    this.busy = 0;
    this.slow = false;
    this.acting = new Set(); // the tasks a command is running for
    this.ticking = new Map(); // checks as they will be, while a command is running for them
    this.check = null; // the one that the keys are at, and the task it is in
    this.noting = null; // where a note is being written, and what was there
    this.penned = new Map(); // notes as they will be, while a command is running for them
    this.adding = []; // new tasks that are still being saved: { draft, title, id }
    this.names = new Map(); // the ids they had until then, and the ones they got
    this.gone = awayState(); // the list's computer, should that be another one and away
    this.foreign = false; // the space on screen is none that the list could have
    this.reached = null; // what Herdr said last of the connection to that computer
    this.lacking = new Set(); // pictures that were to be drawn and are still there
    this.missed = new Map(); // those that couldn't be brought, and when that was
    this.streak = { n: 0, at: 0 };
    this.made = 0;
    this.edit = this.menu = this.drag = this.note = null;
    this.picking = null; // what is ticked in the menu of `t` or `w`, until it closes
    this.pickScroll = ScrollHandle.new();
    this.finding = false;
    this.coming = null; // the files that are being copied: { id, n, at }
    this.parted = null; // where the cursor was in the text that was saved last
    this.browsing = false;
    this.lit = new Set(); // the highlighted tasks
    this.listening = new Set(); // the names of agents that would be sent a message
    this.fresh = new Set(); // the new ones, and `rings` the rows that hide some
    this.rings = new Set();
    this.dotted = new Map(); // what a row had, so that its mark can fade out
    this.looking = this.lingering = null; // the selected task that is new, and the one that was just seen
    this.painted = null; // to call once the list is drawn

    this.query = InputState.new({ placeholder: "Filter" });
    this.query.on("change", (_e, cx) => { this.keepSelection(); cx.notify(); });
    this.query.on("submit", (_e, cx) => { this.list.focus(); cx.notify(); });
    this.field = TextareaState.new({ rows: 1, placeholder: "What needs doing?" });
    this.field.set_auto_grow(1, 12);
    this.field.on("change", (_e, cx) => { this.keepUp(cx); this.typed(cx); });
    this.field.on("submit", (e, cx) => this.entered(cx, e.shift));
    // What there is to know about it. Enter starts a new line here.
    this.notes = TextareaState.new({ rows: 1, placeholder: "Add a description" });
    this.wrote = ["", ""]; // what it says, and said before the last key
    this.notes.on("change", (_e, cx) => { this.wrote = [this.notes.value(), this.wrote[0]]; this.keepUp(cx); cx.notify(); });
    this.notes.on("submit", (e, cx) => {
      if (!e.secondary || this.edit?.on !== "text" || this.edit.whole) return;
      this.notes.set_value(chipped(unbroken(this.notes.value(), this.notes.selected_range().start, this.wrote)));
      this.commit(cx, true);
    });
    // Going from one of the two to the other isn't leaving.
    for (const on of ["title", "text"]) {
      const field = on === "text" ? this.notes : this.field;
      field.on("focus", (_e, cx) => this.inField(cx, field, true));
      field.on("blur", (_e, cx) => { this.inField(cx, field, false); if (this.edit?.on === on && !this.edit.whole && !this.browsing) this.commit(cx, false); });
    }
    // A picture, or files, and no text.
    for (const field of [this.field, this.notes]) field.on("paste_other", (_e, cx) => { if (this.edit) this.attach(cx, this.edit.id ?? "draft", [PASTED]); });
    this.query.on("focus", (_e, cx) => this.inField(cx, this.query, true));
    this.query.on("blur", (_e, cx) => this.inField(cx, this.query, false));
    // A note, or an answer in one's own words.
    this.tags = InputState.new({ placeholder: "Find or make a label" });
    this.seek = InputState.new({ placeholder: "Find a task by title or number" });
    for (const field of [this.tags, this.seek]) {
      field.on("change", (_e, cx) => { if (this.menu?.picking?.field === field) this.typedPick(cx, field.value()); });
      field.on("submit", (_e, cx) => this.enterPick(cx));
      field.on("focus", (_e, cx) => this.inField(cx, field, true));
      field.on("blur", (_e, cx) => { this.inField(cx, field, false); if (this.menu?.picking?.field === field) { this.menu = null; this.picked(cx); } });
    }
    this.say = TextareaState.new({ rows: 1, placeholder: "Add a note, or answer in your own words" });
    this.say.set_auto_grow(1, this.most);
    this.say.on("change", (_e, cx) => this.said(cx));
    // Enter alone starts a new line, and may never send anything.
    this.say.on("submit", (e, cx) => { if (e.secondary && this.saying) this.send(cx, this.saying); });
    this.say.on("paste_other", (_e, cx) => { if (this.saying) this.attach(cx, this.saying, [PASTED]); });
    this.say.on("focus", (_e, cx) => this.inField(cx, this.say, true));
    this.say.on("blur", (_e, cx) => { this.inField(cx, this.say, false); this.keepNote(); });
    // What somebody notes at a check in a text.
    this.remark = TextareaState.new({ rows: 1, placeholder: "What went differently?" });
    this.remark.set_auto_grow(1, 10);
    this.remarked = ["", ""]; // as `wrote`
    this.remark.on("change", (_e, cx) => this.noteTyped(cx));
    this.remark.on("submit", (e, cx) => {
      if (!e.secondary || !this.noting) return;
      this.remark.set_value(chipped(unbroken(this.remark.value(), this.remark.selected_range().start, this.remarked)));
      this.endNote(cx, true);
    });
    this.remark.on("paste_other", (_e, cx) => { if (this.noting) this.attach(cx, NOTE + this.noting.key, [PASTED]); });
    this.remark.on("focus", (_e, cx) => this.inField(cx, this.remark, true));
    this.remark.on("blur", (_e, cx) => { this.inField(cx, this.remark, false); if (!this.browsing) this.endNote(cx, false); });
    if (checking()) return;
    cx.spawn(async (cx) => {
      for (;;) {
        const text = await nextCommand();
        this.command(cx, ...text.split(/ (.*)/));
        cx.notify();
      }
    });
  }

  // From a key, the palette, or the pane that shows a task: "go xdv".
  command(cx, what, id) {
    if (what === "focus") this.list.focus();
    else if (what === "hide") this.hide(cx);
    else if (what === "key") { if (!this.menu) this.commands(cx)[id]?.(); else this.handle(id, {}, cx); }
    else if (what === "only" && id) this.only(cx, id);
    else if (what === "history") { if (id === "off") this.closeHistory(cx); else this.toggleHistory(cx); }
    else if (!this.spaces || !id || !this.there(id)) return;
    else if (what === "show") this.showFromHistory(cx, id);
    else if (what === "go") { this.see(cx, id); this.go(cx, { task: id }); this.target = id; }
    else if (what === "project" || what === "space") { this.list.focus(); this.toList(cx, what, id); }
    else if (what === "adopt") { this.list.focus(); this.adopt(cx, id); }
    else if (what === "task") this.toTask(cx, this.get(id).task);
    else if (what === "plan" && this.plans.get(this.source(id)?.top)?.index) this.toPlan(cx, this.get(id).task);
  }

  // Closes the pane the panel is in, once everything typed so far is saved. If
  // that fails the pane stays, to say so.
  hide(cx) {
    const pane = this.pane(NAME);
    if (!pane) return;
    const { note } = this;
    this.shut();
    this.commit(cx, false);
    if (this.writing) this.list.focus(); // or a pane that stays would have its keys in a field that is gone
    this.queue(cx, async (_cx, wait) => {
      await wait(this.writeDraft()).catch(() => {});
      if (this.note === note || !this.note?.bad) run("pane.close", { pane });
    });
  }

  // ---- reading the list

  // Called by render alone: Herdr draws only what is on screen, so a hidden
  // panel reads nothing. What it starts may not call cx.notify() before its
  // first await.
  // A text field can't be asked whether it has the keyboard, it only says when.
  // The field one goes to may say so before the one that was left does.
  inField(cx, field, on) {
    if (on) this.writing = field;
    else if (this.writing === field) this.writing = null;
    cx.notify();
  }

  // Setting it draws every mod again, so only when it changes, and not while
  // drawing.
  share(cx, key, value) {
    const text = JSON.stringify(value);
    if (JSON.stringify(shared(`${NAME}.${key}`)) === text || this.sharing === text) return;
    this.sharing = text;
    cx.spawn(async () => {
      await null;
      this.sharing = null;
      setShared(`${NAME}.${key}`, value);
    });
  }

  tick(cx) {
    const f = focused();
    if (f?.terminal) this.terminal = f.terminal;
    // For the key that shows and hides the panel.
    const typing = Boolean(this.writing) || this.list.is_focused();
    if (typing !== this.typing) {
      this.typing = typing;
      cx.spawn(async () => {
        await null;
        if (typing && this.terminal) setShared(`${NAME}.terminal`, this.terminal);
        setShared(`${NAME}.keyboard`, typing);
      });
    }
    const id = this.keptBeside() ? HISTORY : this.real(this.place.task);
    if (this.spaces && this.beside() && !String(id).startsWith("new-")) this.share(cx, "open", { tab: this.tab(), id });
    if (this.place.open === HISTORY) this.historyTick(cx);
    this.fill(cx);
    this.previewed(cx);
    const live = spaces();
    this.connected();
    const sync = JSON.stringify(FAR ? live.map((s) => s.id) : herdrSpaces(live, shared("space-hierarchy")));
    if ((FAR || live.length) && sync !== this.synced && !this.error) this.read(cx, sync);
    else if (this.stale && !this.error) this.read(cx);
    this.follow(live.find((s) => s.active)?.id);
    this.textTick(cx);
    this.wholeTick(cx);
    this.pointed(cx);
    this.rest(cx, this.textShown() ? null : undefined); // a list that is out of sight isn't looked at
    this.checkPlans(cx);
    this.picked(cx);
  }

  // Shows what an agent points at, see mods/herdbook-focus: it opens one task
  // (`herdbook focus`) or highlights some (`herdbook highlight`). You asked it
  // which task it means, so the first is the one time that something an agent
  // does moves your selection. Your keyboard stays where it is, and while you
  // type or drag it waits.
  pointed(cx) {
    const tab = this.tab();
    const wish = shared(`${NAME}.wish`)?.[tab];
    if (!wish || !this.spaces || this.error || this.pointing) return;
    const ids = wish.ids ?? [wish.id];
    const at = Date.now() - wish.at < LATE ? ids.filter((id) => this.get(id)) : [];
    const some = at.length > 0;
    if (at.length < ids.length && this.busy) return;
    if (at.length < ids.length && this.sought !== wish.at) { // it may be newer than what was read last
      this.sought = wish.at;
      return this.read(cx);
    }
    const typing = this.writing || this.edit || this.menu || this.drag || this.textShown() || (this.beside() && shared(`${NAME}.writing`));
    if (some && typing) {
      if (this.waits !== wish.at) this.answer(cx, wish, "typing");
      this.waits = wish.at;
      return;
    }
    this.pointing = true;
    cx.spawn(async (cx) => {
      await null;
      try {
        const { [tab]: _, ...others } = shared(`${NAME}.wish`) ?? {};
        setShared(`${NAME}.wish`, others);
        if (!some) return; // too late, or deleted since
        const lit = wish.ids ? this.highlight(cx, wish, at) : this.point(cx, wish);
        this.answer(cx, wish, "shown"); // the agent needn't wait until it is lit
        cx.notify();
        await lit;
      } finally {
        this.pointing = false;
      }
    });
  }

  point(cx, { id, by, terminal, alone }) {
    this.show(cx, id, { where: this.bring([id]), from: terminal, alone });
    this.target = id;
    if (this.get(id)?.task.ask) this.see(cx, id); // a question you are shown has been looked at
    this.tell(cx, `${by} shows you this task`);
  }

  // Undoes whatever hides these tasks, and says where the list has to go to
  // have them all.
  bring(ids) {
    if (this.finding) { // unfilter() would take the keyboard
      this.finding = false;
      this.query.set_value("");
    }
    const { byStatus } = this;
    for (const id of ids) this.unwrap(id, true);
    if (byStatus && !this.byStatus) for (const id of ids) this.unwrap(id, true); // one isn't listed by status: it is the outline now
    const done = (id) => { const { task, parent } = this.get(id); return isDone(task) || Boolean(parent && done(parent.id)); };
    if (ids.some(done)) this.hideDone = false; // for now: the next panel hides them again
    const have = (list) => ids.every((id) => list.some((s) => s.id === this.get(id).space));
    if (this.place.scope !== "plan" && have(this.shown())) return {};
    return { scope: have(this.members().filter((s) => s.id === this.place.space)) ? "space" : have(this.members()) ? "project" : "all" };
  }

  // ---- what is new

  // What agents added and you haven't looked at, in every project: `all` in the
  // order of `u`, their `ids`, and which are still `unseen`. The one you just
  // looked at is still among them until you move on. It goes through all tasks,
  // so it is worked out once per list and not per redraw.
  news() {
    return this.keep("news", [this.spaces, this.place.space, this.lingering], () => {
      const all = newTasks(this.spaces ?? [], this.place.space, this.lingering);
      return { all, ids: new Set(all.map((n) => n.id)), unseen: new Set(all.filter((n) => n.task.new).map((n) => n.id)) };
    });
  }

  // You have seen it: clicked, opened or rested on. Its mark stays while it is selected.
  see(cx, id) {
    const mark = this.get(id)?.task.new;
    if (!mark || this.lingering?.id === this.real(id)) return;
    this.lingering = { id: this.real(id), ...mark };
    this.act(cx, () => ["seen", id], { quiet: true });
  }

  // Resting on a task with the keyboard here is looking at it. Passing it with
  // an arrow key isn't, and neither is its being on screen.
  rest(cx, id = this.list.is_focused() ? this.real(this.place.task) : null) {
    const kept = this.lingering?.id;
    if (kept && kept !== this.real(this.place.task) && kept !== this.place.open) this.lingering = null; // you moved on
    if (id === this.looking?.id) return;
    this.looking?.timer.cancel();
    this.looking = this.news().unseen.has(id) ? { id, timer: cx.timer.after(REST, (cx) => { this.see(cx, id); cx.notify(); }) } : null;
  }

  // `u`: on to the next new one, wherever it is.
  nextNew(cx) {
    const news = this.news().all;
    const next = news[(news.findIndex((n) => n.id === this.real(this.place.task)) + 1) % news.length];
    if (!next) return this.tell(cx, "Nothing new");
    this.goNew(cx, next.id);
  }

  goNew(cx, id) {
    if (!this.get(id)) return;
    const open = this.place.open ? id : null;
    const where = this.bring([id]);
    if (where.scope || open) this.go(cx, { ...where, open, task: id });
    this.reveal(id, true);
    this.target = id;
    this.see(cx, id);
    cx.notify();
  }

  // `⇧U`. It can be undone from the message, which ⌘Z can't.
  allSeen(cx) {
    if (!this.news().all.length) return this.tell(cx, "Nothing new");
    this.lingering = null;
    this.act(cx, () => ["seen", "--all"], { quiet: true, done: (r, cx) => this.tell(cx, r.ids.length ? `Marked ${r.ids.length} as seen` : "Nothing new", { unsee: r.ids.length ? r.ids : null }) });
  }

  unsee(cx, ids) {
    this.act(cx, () => ["seen", "--back", ...ids], { quiet: true, done: (_r, cx) => this.tell(cx, "They are new again") });
  }

  // "3 new" at the head of the list. A click says what they are.
  newPill(t) {
    const n = this.news().all.length;
    if (!n) {
      if (this.menu?.by === "new") this.menu = null; // or the keys would go to a menu that nobody sees
      return [];
    }
    const open = this.menu?.by === "new";
    const button = div().id("new").h(21).px(7).gap(5).flex().flex_none().items_center().rounded(11).cursor_pointer().text_size(11.5).accessibility_label(`${n} new`)
      .when(!open, (el) => el.tooltip("What agents added since you last looked")).bg(fade(blue(t), open ? "40" : "22")).hover((s) => s.bg(fade(blue(t), "40")))
      .child(div().size(7).flex_none().rounded(3.5).bg(blue(t))).child(this.width / this.zoom() < NARROW ? String(n) : `${n} new`);
    return [this.popover("new", button, t, () => this.newMenu()).flex_none()];
  }

  newMenu() {
    const news = this.news().all;
    const now = Date.now();
    const shown = news.slice(0, Math.max(3, Math.min(12, Math.floor(((this.height || 600) - 170) / 40)))); // the keyboard doesn't scroll a menu
    const more = news.length - shown.length;
    this.menu = {
      by: "new", quick: true, title: "New", at: 0,
      items: [
        ...shown.map(({ id, task, space, by, at }) => ({ label: task.title, sub: [`${local(by, space.name)}${task.ask ? " asks" : ""}`, space.name, ago(at, now)].join(" · "), run: (cx) => this.goNew(cx, id) })),
        ...(more > 0 ? [{ label: `${more} more`, key: "u", run: (cx) => this.nextNew(cx) }] : []),
        { label: "Mark all as seen", key: "⇧U", chord: "shift-u", gap: true, run: (cx) => this.allSeen(cx) },
      ],
    };
  }

  // Which rows have a dot, and which a ring.
  markNew(rows) {
    const { ids } = this.news();
    const flat = this.flat();
    this.fresh = ids;
    this.rings = this.keep("rings", [rows, ids, flat], () => (ids.size ? ringed(rows, this.spaces, ids, { flat }) : new Set()));
  }

  // The dot of something new, or the ring of what hides some. No line moves for
  // it, and it fades out. In a heading it is after the name. A task has it
  // between its arrow and its box, whether there is an arrow or not.
  newMark(row, t, named = false) {
    const kind = this.fresh.has(row.id) ? "dot" : this.rings.has(row.id) ? "ring" : null;
    if (kind) this.dotted.set(row.id, kind);
    const had = this.dotted.get(row.id);
    if (!had) return [];
    const mark = div().id(`new-${row.id}`).size(7).flex_none().rounded(3.5).opacity(kind ? 1 : 0).transition("opacity", FADE)
      .when(!named, (el) => el.absolute().size(6).left(gutter(row.depth) - 11).top(12));
    return [had === "dot" ? mark.bg(blue(t)) : mark.border(1.5).border_color(blue(t)).bg(t.background)];
  }

  // ---- what agents highlight

  // Lights up these tasks in the list, and nothing else: your selection stays
  // where it is. Every list has them, also one that is opened later, until you
  // or the agent take them away.
  async highlight(cx, { by, terminal }, ids) {
    await this.gather(cx, ids);
    const others = Object.entries(this.marks()).filter(([from, m]) => from !== terminal && m.ids.some((id) => this.get(id)));
    setShared(`${NAME}.marks`, { ...Object.fromEntries(others), [terminal]: { by, ids } });
  }

  // Brings them into view, or as many as fit: the last one, and then the first.
  // It ends when they are drawn, since Herdr fades only what was there before.
  async gather(cx, ids) {
    const where = this.bring(ids);
    if (where.scope || this.place.open) this.go(cx, where, false);
    const rows = this.rows().filter((r) => ids.includes(r.id));
    for (const row of [rows.at(-1), rows[0]]) {
      this.target = row?.id;
      await new Promise((go) => {
        const { painted } = this;
        this.painted = () => { painted?.(); go(); };
        cx.notify();
      });
    }
  }

  // What each agent highlighted, by its terminal: { by, ids }.
  marks() { return shared(`${NAME}.marks`) ?? {}; }

  // The highlighted tasks among those that the list is about.
  marked() {
    const ids = new Set(Object.values(this.marks()).flatMap((m) => m.ids));
    if (!ids.size || !this.spaces || this.place.scope === "plan") return [];
    const shown = this.shown();
    return this.keep("marked", [shown, [...ids].join()], () => {
      const here = new Set(shown.map((s) => s.id));
      return [...ids].filter((id) => here.has(this.get(id)?.space));
    });
  }

  // Takes them away, whoever highlighted them.
  unmark(cx) {
    const gone = new Set(this.marked());
    if (!gone.size) return this.tell(cx, "Nothing is highlighted here");
    const left = Object.entries(this.marks()).map(([from, m]) => [from, { ...m, ids: m.ids.filter((id) => !gone.has(id)) }]);
    setShared(`${NAME}.marks`, Object.fromEntries(left.filter(([, m]) => m.ids.length)));
    cx.notify();
  }

  // What the agent hears. Only the first answer counts: it has gone on since.
  answer(cx, { at }, answer) {
    if (FAR) return; // the window on the list's computer does that
    cx.spawn(async () => {
      const file = `${folder()}/herdbook/focus.json`;
      const text = await readTextFile(file);
      const wish = JSON.parse(text);
      if (wish.at === at && !wish.answer) await writeTextFile(file, JSON.stringify({ ...wish, answer }), text).catch(() => {}); // the next one is there already
    });
  }

  // Goes along to the space that Herdr shows now.
  follow(active = "") {
    if (active === this.active || !this.spaces) return;
    const space = this.spaces.find((s) => s.herdr === active)?.id;
    if (!space && !FAR) return;
    this.active = active;
    const was = this.foreign;
    this.foreign = !space;
    if (space === this.place.space && !was) return;
    if (this.place.space) visit(this.trail, { ...this.place });
    // The tasks of another space must not look like those of this one.
    Object.assign(this.place, space ? { space, scope: this.want } : { space: this.place.space ?? this.spaces[0]?.id ?? null, scope: "all" }, { open: null });
    this.keepSelection();
  }

  // The list is read at once when its computer is there again, or seems to go.
  connected() {
    const now = link();
    if (now === this.reached) return;
    this.reached = now;
    if (this.isAway() && now === "ready") this.error = null;
    if (this.isAway() === (now === "ready")) this.stale = true;
  }

  read(cx, sync) {
    if (sync) this.synced = sync;
    this.stale = false;
    this.queue(cx, async (cx, wait) => {
      try {
        // Another computer's list must not hear of the spaces here, see host.js.
        if (sync && !FAR) await this.call(cx, ["spaces", "--sync", sync], wait);
        const list = await this.call(cx, ["list", "--all"], wait);
        const can = this.take(list.spaces);
        if (can) this.tell(cx, can);
        this.error = null;
        this.warn(cx, list.warning);
        this.watch(cx);
        this.pay(cx);
      } catch (e) {
        this.error = e;
        if (!this.spaces && !e.away) return; // the panel shows what went wrong, and "Try again"
        // An old list that looks like a current one is worse than a message.
        if (!e.away) this.tell(cx, `The list can't be read: ${e.message}`, { bad: true }); // that has a place of its own
        cx.timer.after(RETRY, (cx) => {
          if (this.error !== e) return;
          this.error = this.synced = null;
          this.stale = true;
          cx.notify();
        });
      }
    });
  }

  // Hears of what other programs change. The list is read after each change, and
  // whenever one could have been missed: at the start, when a watch was refused
  // (Herdr allows 64 folders at once) or ended without one, and once a minute.
  watch(cx) {
    if (this.watching) return;
    this.watching = true;
    if (FAR) return void cx.spawn((cx) => this.hear(cx));
    cx.spawn(async (cx) => {
      for (let read = true; ; ) {
        const since = Date.now();
        const watch = watchFolder(folder()); // first, so nothing falls between this and reading
        if (read) {
          this.stale = true;
          cx.notify();
        }
        const paths = await within(cx, UNHEARD, watch).catch(() => []);
        watch.cancel?.();
        read = !paths.length || paths.some((p) => p === folder() || /\/herdbook\.db/.test(p));
        if (!paths.length && Date.now() - since < RETRY) await new Promise((go) => cx.timer.after(RETRY, go));
      }
    });
  }

  // The same for a list on another computer, whose folder can't be watched from
  // here: a command there ends with the next change, or after a while. A panel
  // that hasn't been drawn for a while is out of sight, and asks no more until it
  // is. A window that nobody touches can take seconds to draw, so not right away.
  async hear(cx) {
    const pause = (ms) => new Promise((go) => cx.timer.after(ms, go));
    for (let since = null; ; ) {
      const began = Date.now();
      try {
        const news = await this.call(cx, ["far", "changed", ...(since ? [`--since=${since}`] : [])]);
        if (news.at === since) { if (Date.now() - began < RETRY) await pause(RETRY); continue; }
        since = news.at;
        this.overheard(news.wish);
      } catch (e) {
        await pause(e.away ? RETRY : UNHEARD);
        if (e.away) continue; // the list is asked for anyway, until it comes
      }
      this.read(cx);
      if (Date.now() - this.drawnAt > SIGHT) await new Promise((go) => (this.onDraw = go));
    }
  }

  // What an agent there points at shows here too, if its terminal is in this tab.
  overheard(wish) {
    if (!wish || wish.age > LATE) return;
    const terminal = here(wish.terminal);
    if (wish.ids?.length === 0) { // it takes its highlight away
      const without = (key, mine) => setShared(`${NAME}.${key}`, Object.fromEntries(Object.entries(shared(`${NAME}.${key}`) ?? {}).filter(([at, one]) => !mine(at, one))));
      without("marks", (at) => at === terminal);
      without("wish", (_at, one) => one.ids && one.terminal === terminal);
    } else if (panes().some((p) => p.terminal === terminal && p.tab === this.tab())) {
      setShared(`${NAME}.wish`, { ...shared(`${NAME}.wish`), [this.tab()]: { ...wish, terminal, at: Date.now() - wish.age } });
    }
  }

  // ---- the plan: the checklist in docs/plan.md. It is only read here

  // Reads the plans that are needed now, if they aren't known or may have
  // changed: this project's, and that of an open task made from one.
  checkPlans(cx) {
    const { place } = this;
    if (this.isAway() || !this.spaces?.some((s) => s.id === place.space)) return;
    const { top, key } = this.source(place.open) ?? {};
    for (const id of new Set([this.members()[0].id, top ?? this.members()[0].id])) {
      const had = this.plans.get(id);
      const old = Date.now() - had?.at;
      if (had?.reading && old < GONE) continue;
      const folders = planFolders(project(this.spaces, id), spaces());
      const shown = id === top || place.scope === "plan";
      if (had && !had.reading && had.folders === folders.join("\n") && old < (shown ? FRESH : 6 * FRESH)) continue;
      this.readPlan(cx, id, folders);
    }
    if (place.scope === "plan" && this.plan()?.groups === null) {
      place.scope = "space"; // this project has none
      place.open = null;
      this.keepSelection();
    }
    if (key) this.readText(cx, top, key);
  }

  readPlan(cx, top, folders) {
    const had = this.plans.get(top);
    const now = { ...had, reading: false, folders: folders.join("\n"), from: folders.flatMap((f) => ["--repo", f]), at: Date.now() };
    this.plans.set(top, { ...now, reading: true });
    cx.spawn(async (cx) => {
      await null; // a draw started this
      let next = now;
      let note = null;
      try {
        const r = folders.length ? await this.call(cx, ["plan", ...now.from, ...(had?.id ? ["--have", had.id] : [])]) : { id: null };
        if (!r.same) next = { ...now, ...planFrom(r) };
        if (had?.groups && next.groups && !r.same) note = planNews(had, next);
        next.error = null;
      } catch (e) {
        // What was read before stays. Without a command, the list says so.
        next = { ...now, groups: now.groups ?? null, error: e.message };
        if (!e.missing && had?.error !== e.message) this.tell(cx, `The plan can't be read: ${e.message}`, { bad: true });
      }
      const before = this.spaces ? this.rows() : [];
      this.plans.set(top, next);
      if (this.place.scope === "plan" && next.groups) this.place.task = nearest(before, this.rows(), this.place.task);
      if (this.place.open && !this.there(this.place.open)) this.place.open = null;
      if (note && this.place.scope === "plan") this.tell(cx, note);
      if (next.groups !== had?.groups || next.error !== had?.error) cx.notify();
      // Herdr draws only what is on screen, so this ends when the panel is hidden.
      cx.timer.after(FRESH, (cx) => { if (this.place.scope === "plan") cx.notify(); });
    });
  }

  // Says why an answer isn't there yet, once it should be.
  awaited(cx) {
    const { task } = this.get(this.place.open) ?? {};
    if (task?.told !== "soon") return;
    const at = (task.finished ?? task.changed) + HELD;
    const left = at - Date.now();
    if (left <= 0 || this.expected === at) return;
    this.expected = at;
    cx.timer.after(left + 50, (cx) => cx.notify());
  }

  // Which row of which plan this is, or was made from.
  source(id) {
    const row = planKey(id);
    if (row || !id) return row;
    const at = this.get(id);
    return at?.task.plan ? { top: project(this.spaces, at.space)[0].id, key: at.task.plan } : null;
  }

  // Everything a row says. A plan can be megabytes long, so one at a time.
  readText(cx, top, key) {
    const plan = this.plans.get(top);
    const name = `${plan?.id} ${key}`;
    if (!plan?.index?.has(key) || this.texts.has(name)) return;
    if (this.texts.size > 200) this.texts.clear();
    this.texts.set(name, null);
    cx.spawn(async (cx) => {
      await null;
      let text;
      try { text = (await this.call(cx, ["plan", ...plan.from, "--", key])).text; } catch (e) { text = `It can't be read: ${e.message}`; }
      this.texts.set(name, text);
      cx.notify();
    });
  }

  // Reads what is known of the pages behind the links in the text that is open.
  previewed(cx) {
    const { task } = this.get(this.place.open) ?? {};
    const now = task?.body ? `${task.changed} ${task.body}` : "";
    if (now === (this.linked ?? "")) return;
    this.linked = now;
    const urls = linksIn(task?.body ?? "");
    // The command asks the pages when a text is saved, so that may be going on.
    if (urls.length) this.readPreviews(cx, urls, Date.now() - task.changed < 30_000 ? 5 : 0);
  }

  readPreviews(cx, urls, again) {
    for (const url of urls) if (!this.previews.get(url)) this.previews.set(url, undefined);
    cx.spawn(async (cx) => {
      await null;
      let known = [];
      try { known = (await this.call(cx, ["links", "--", ...urls])).links; } catch {} // the address is there without it
      for (const page of known) this.previews.set(page.url, page);
      const rest = urls.filter((url) => !known.some((page) => page.url === url));
      if (rest.length && again) cx.timer.after(2000, (cx) => this.readPreviews(cx, rest, again - 1));
      else for (const url of rest) this.previews.set(url, null);
      cx.notify();
    });
  }

  // The plan of the project you are in. groups: undefined while it is being
  // read for the first time, null if there is none.
  plan() { return this.plans.get(this.members()[0]?.id); }

  // { item, group, up } for a row's or a heading's id.
  row(id) {
    const at = planKey(id);
    return at && this.plans.get(at.top)?.index?.get(at.key);
  }

  // Whether a task, or a row of a plan, still exists.
  there(id) { return id === HISTORY || Boolean(planKey(id) ? this.row(id) : this.get(id)); }

  // The tasks made from rows of this project's plan, by the row's key.
  links() {
    return this.keep("links", [this.spaces, this.place.space, this.synced], () => {
      const out = new Map();
      for (const space of this.members()) each(space.tasks, (task) => { if (task.plan && !out.has(task.plan)) out.set(task.plan, { task, space }); });
      return out;
    });
  }

  readOnly(cx) { this.tell(cx, "The plan is read-only here. Press m to make a task of a row"); }

  // Makes a task of a row, in a space you pick, or goes to the one it has.
  adopt(cx, id) {
    const { item } = this.row(id);
    const mine = this.links().get(item.key);
    if (mine) return this.toTask(cx, mine.task);
    if (item.rows) return this.readOnly(cx); // a heading
    if (item.done) return this.tell(cx, "This row is finished in the plan");
    const closed = this.closed();
    const here = this.members().find((s) => s.id === this.place.space);
    const to = [here, ...this.members().filter((s) => s !== here)].filter((s) => !closed.has(s.id));
    const { from } = this.plan();
    const put = (s) => (cx) => this.act(cx, () => {
      const first = this.spaces.find((x) => x.id === s.id)?.tasks.find((t) => !this.adding.some((a) => a.id === t.id));
      return [...(first ? ["add", "--before", first.id] : ["--space", s.id, "add"]), ...from, "--plan", item.key];
    }, { id, quiet: true, done: (_r, cx) => this.tell(cx, `Made it a task in ${s.name}`, { undo: true }) });
    if (to.length === 1) return put(to[0])(cx);
    this.menu = { title: "Make it a task in", at: 0, items: to.map((s) => ({ label: s.name, key: s === here ? "this space" : undefined, run: put(s) })) };
  }

  toTask(cx, task) {
    if (task.status === "done" && this.hideDone) this.toggleDone();
    this.go(cx, { scope: "space", space: this.get(task.id).space, task: task.id });
    this.reveal(task.id, true);
  }

  // ---- reading: in a pane beside the agent, which shows what is selected here

  tab() { return this.pair ?? focused()?.tab; }
  pane(mod) { return panes().find((p) => p.mod === mod && p.tab === this.tab())?.pane; }
  beside() { return Boolean(this.pair ?? this.pane(READER)); }
  shut() { const pane = this.pane(READER); if (pane) run("pane.close", { pane }); }

  // Opens a task, or a row of the plan. Where a pane doesn't fit, or there is no
  // terminal to put it beside, the text takes the place of the list.
  // An agent that shows it, and not you, is `from` a terminal. It opens no second
  // pane next to a list that came for this `alone`.
  show(cx, id, { where, from, alone } = {}) {
    if (!from) this.see(cx, id); // you opened it
    const go = (open) => this.go(cx, { ...where, open, task: id }, !from);
    this.hist.pane = null; // the pane is for this now
    if (this.beside()) return go(null);
    const agent = alone ? null : this.roomBeside(from);
    if (!agent) return go(id);
    go(null);
    const had = focused();
    this.openBeside(agent, id);
    if (from && had && !this.list.is_focused()) run("pane.focus", had.pane ? { pane: had.pane } : { terminal: had.terminal });
    else this.back(); // the keyboard stays in the list
  }

  // The terminal a pane fits beside, if there is one.
  roomBeside(from) {
    const here = panes().filter((p) => p.tab === this.tab() && p.terminal);
    const agent = here.find((p) => p.terminal === (from ?? this.terminal)) ?? here[0];
    const columns = terminals().find((x) => x.address === agent?.terminal)?.cols;
    return this.inside || !agent || agent.zoomed || columns < COLUMNS ? null : agent;
  }

  openBeside(agent, id) {
    setShared(`${NAME}.open`, { tab: this.tab(), id });
    setShared(`${READER}.fit`, { ...shared(`${READER}.fit`), [this.tab()]: agent.pane });
    run("pane.split", { direction: "right", pane: agent.pane, mod: READER });
  }

  back() {
    const pane = this.pane(NAME);
    if (pane) run("pane.focus", { pane });
    this.list.focus();
  }

  // ---- decisions

  // What was chosen or written for a question and not sent yet. You can do that
  // here and in the pane, so both see it.
  unsent(id) {
    const had = (shared(`${NAME}.unsent`) ?? {})[id] ?? {};
    return this.saying === id ? { ...had, text: this.say.value() } : had;
  }

  setUnsent(id, more) {
    const had = shared(`${NAME}.unsent`) ?? {};
    const all = Object.fromEntries(Object.entries(had).filter(([x]) => x !== id && isAsked(this.get(x)?.task)));
    const next = { ...had[id], ...more };
    if (more && isAsked(this.get(id)?.task) && (next.choice || next.ticked || next.text?.trim())) all[id] = next;
    if (JSON.stringify(all) !== JSON.stringify(had)) setShared(`${NAME}.unsent`, all);
  }

  // The question on screen, here or in the pane.
  asking() {
    const id = this.place.open ?? (this.beside() && !this.hist.pane ? this.place.task : null);
    return id && isAsked(this.get(id)?.task) ? id : null;
  }

  // Puts what was written for the open question into the field.
  fill(cx) {
    const open = this.place.open && isAsked(this.get(this.place.open)?.task) ? this.place.open : null;
    const text = (open && shared(`${NAME}.unsent`)?.[open]?.text) ?? "";
    if (this.saying === open && (this.writing || this.filled === text)) return;
    this.saying = open;
    this.filled = text;
    this.say.set_value(text);
    // Drawing is under way, and until it is done a field takes only words. It goes
    // on at the end: the app leaves the cursor at the start.
    if (text) cx.spawn(async () => {
      await null;
      if (this.saying !== open || this.writing || this.say.value() !== text) return;
      this.say.set_value(chipped(text));
      this.say.set_selected_range({ start: text.length, end: text.length });
    });
  }

  said(cx) {
    const id = this.saying;
    const text = this.say.value();
    if (!id || text === this.filled) return;
    this.filled = text;
    const most = this.fits(18, 10, text);
    if (most !== this.most) this.say.set_auto_grow(1, (this.most = most));
    this.keepUp(cx);
    cx.timer.after(400, () => { if (this.saying === id && this.filled === text) this.keepNote(); });
  }
  close() { this.keepNote(); this.holdNoting(); if (this.edit?.whole) this.holdWhole(); this.writeDraft().catch(() => {}); } // Herdr calls this when the pane goes away
  keepNote() { if (this.saying) this.setUnsent(this.saying, { text: (this.filled = this.say.value()) }); }

  choose(cx, id, i) {
    const { ask } = this.get(id).task;
    const title = ask.options[i]?.title;
    if (!title) return;
    const { choice, ticked } = this.unsent(id);
    if (!ask.many) this.setUnsent(id, { choice: choice === title ? null : title });
    else if (ticked?.includes(title)) this.setUnsent(id, { ticked: ticked.length > 1 ? ticked.filter((x) => x !== title) : null });
    else this.setUnsent(id, { ticked: [...(ticked ?? []), title] });
    cx.notify();
  }

  // Ticks these, and only these. None of them has to be said: see answerOf().
  tickOnly(cx, id, which) {
    const { ask } = this.get(id).task;
    if (!ask.many) return;
    this.setUnsent(id, { ticked: ask.options.filter((_o, i) => which(i)).map((o) => o.title) });
    cx.notify();
  }

  send(cx, id) {
    const { task } = this.get(id);
    if (!isAsked(task) || this.acting.has(id)) return;
    const answer = answerOf(task, this.unsent(id));
    if (!answer) return this.tell(cx, task.ask.many ? "Tick something first, or write an answer" : task.ask.options.length ? "Choose an option first, or write an answer" : "Write an answer first", { bad: true });
    this.act(cx, () => answerArgs(id, answer), { id, done: () => { this.setUnsent(id, null); this.filled = null; } });
  }

  // The next one that waits on you, anywhere in this project.
  nextAsk(cx) {
    const { task, open } = this.place;
    const unseen = this.needsYou(task) && !open && !this.pane(READER); // selected, but not read yet
    const { id } = unseen ? { id: task } : nextAsk(this.members().filter((s) => !this.closed().has(s.id)), task, this.byStatus ? this.sort : undefined);
    if (!id) return this.tell(cx, "Nothing is waiting on you");
    if (this.finding) this.unfilter();
    if (!this.shown().some((s) => s.id === this.get(id).space) || this.place.scope === "plan") this.go(cx, { scope: this.get(id).space === this.place.space ? "space" : "project" });
    this.reveal(id);
    this.show(cx, id);
  }

  toPlan(cx, task) {
    const { top, key } = this.source(task.id);
    const at = this.plans.get(top).index.get(key);
    const { space } = this.get(task.id);
    if (over(at.item) && !this.planDone) this.toggleDone(true);
    this.unfold(planId(top, at.group.key));
    for (let up = at.up; up; up = this.plans.get(top).index.get(up.key).up) this.unfold(planId(top, up.key));
    if (this.finding) this.unfilter();
    this.go(cx, { scope: "plan", space: this.members().some((s) => s.id === space) ? this.place.space : space, task: planId(top, key) });
    this.target = this.place.task;
  }

  async call(cx, args, wait = (what) => within(cx, LOST, what)) { return this.heard(ask(args, wait)); }

  // Whatever comes back also says whether the list's computer is there. One that
  // was sent while it was away can fail long after another one got through.
  async heard(what) {
    const before = this.gone.answers;
    try {
      const out = await what;
      this.gone.answers++;
      this.answered(null);
      return out;
    } catch (e) {
      if (!e.away || this.gone.answers === before) this.answered(e);
      throw e;
    }
  }

  // Runs `work` when everything asked for before it is through. If Herdr stops
  // it halfway, `stopped` is called, and what comes after it goes on. Whatever
  // `work` waits for goes through the `wait` it is given, which has a limit too:
  // only work that waits for nothing can be known to be stopped.
  queue(cx, work, stopped) {
    const before = this.turn;
    let done, timer, heard;
    let waits = 0;
    this.turn = new Promise((go) => (done = go));
    this.busy++;
    this.since ??= Date.now();
    cx.timer.after(SLOW, (cx) => {
      if (!this.busy || Date.now() - this.since < SLOW - 5) return;
      this.slow = true;
      cx.notify();
    });
    const end = (cx) => {
      if (!done) return;
      timer.cancel();
      done();
      done = null;
      this.busy--;
      this.since = this.busy ? Date.now() : null;
      if (!this.busy) this.slow = false;
      cx.notify();
    };
    const look = (cx) => {
      if (waits || Date.now() - heard < STOPPED) return void (timer = cx.timer.after(STOPPED, look));
      this.stale = true; // what it did is in the list
      stopped?.(cx);
      end(cx);
    };
    cx.spawn(async (cx) => {
      await before;
      heard = Date.now();
      timer = cx.timer.after(STOPPED, look);
      const wait = (what) => {
        waits++;
        return within(cx, LOST, Promise.resolve(what)).finally(() => { waits--; heard = Date.now(); });
      };
      try { await work(cx, wait); } finally { end(cx); }
    });
  }

  real(id) { return this.names.get(id) ?? id; }
  // Every row asks for its task when it is drawn, so the list is gone through once.
  get(id) { return this.spaces && (this.index().get(this.real(id)) ?? null); }
  index() { return this.keep("by id", [this.spaces], () => byId(this.spaces ?? [])); }

  // A draft whose neighbors have been saved by now, or couldn't be.
  settled(draft) {
    const there = (id) => (id && this.get(id) ? this.real(id) : null);
    return { space: draft.space, parent: there(draft.parent), after: there(draft.after) };
  }

  // Says which tasks can start that couldn't in the list before, if any.
  take(list) {
    const before = this.spaces ? this.rows() : [];
    const had = this.spaces ?? [];
    this.spaces = list;
    this.hist.stale = true; // whatever changed the list is in it
    this.txt.unsaved = new Set(list.filter((s) => s.draft).map((s) => s.id));
    if (this.txt.doc) this.txt.doc.stale = true; // what a save would do may be another thing now
    this.addKept();
    for (const add of this.adding) this.spaces = putTask(this.spaces, this.settled(add.draft), add.id, add.title, add.text);
    if (this.edit?.draft) this.edit.draft = this.settled(this.edit.draft);
    this.place.task = this.real(this.place.task);
    this.wholeTaken();
    if (this.noting) this.noting.n = checkAt(this.get(this.noting.id)?.task.checks, this.noting.n, this.noting.says);
    if (this.edit?.id && !this.get(this.edit.id)) this.edit = null;
    if (this.drag && !this.get(this.drag.id)) this.drag = null;
    // Its task is gone, and with it the menu's field.
    if (this.picking && !this.get(this.picking.id)) { if (this.menu?.picking) { this.menu = null; this.list.focus(); } this.picking = null; }
    if (this.place.open && !this.there(this.place.open)) this.place.open = null;
    // Its button is gone, and the keys would go to a menu that nobody sees.
    if (this.menu?.by === "status" && this.get(this.place.open)?.task.ask !== null) this.menu = null;
    // Answered, it goes back to its place, and that may be folded.
    const { task } = this.place;
    if (before.find((r) => r.id === task)?.asks && this.get(task) && !this.rows().some((r) => r.id === task)) this.unwrap(task);
    const rows = this.rows();
    const group = (rows) => rows.find((r) => r.id === task)?.group;
    // By status, what is finished or put aside goes to the end. The next one is selected, to go on with.
    const passed = group(before) && !ASIDE.has(group(before)) && ASIDE.has(group(rows)) && !this.place.open && !this.beside();
    this.place.task = nearest(before, passed ? rows.filter((r) => r.id !== task) : rows, task);
    this.counts(); // worked out here, a draw doesn't have to
    return canStart(had, this.spaces);
  }

  // `make` gives the command when its turn comes, so it sees what the ones
  // before it did. Null: there is nothing to do. `write` gives what you wrote, to
  // be kept should the list's computer be away. Nothing else waits for that:
  // whoever sees nothing happen clicks again, and once more.
  act(cx, make, { id, saved, done, fail, quiet, write } = {}) {
    if (this.isAway()) {
      fail?.();
      const mine = write?.();
      if (mine) this.keepWritten(mine);
      else if (!quiet) this.tell(cx, `Not possible while ${FAR} can't be reached`, { bad: true });
      return;
    }
    if (id) this.acting.add(id);
    this.queue(cx, async (cx, wait) => {
      try {
        const args = await wait(make(cx));
        if (!args) return;
        const r = await this.call(cx, ["--with-list", ...args.map((a) => this.real(a))], wait);
        saved?.(r);
        const can = this.take(r.spaces);
        if (r.change) {
          const now = Date.now();
          this.streak = { n: now - this.streak.at < RUN ? this.streak.n + 1 : 1, at: now };
          if (!quiet) this.tell(cx, [past(r.label), can].filter(Boolean).join(". "), { undo: true });
        } else if (can) this.tell(cx, can);
        done?.(r, cx, can);
        this.warn(cx, r.warning);
      } catch (e) {
        fail?.();
        if (e.lost) this.stale = true; // it may have been done
        const kept = write?.();
        if (kept && e.away) this.keepWritten({ ...kept, sent: true });
        else if (kept?.key) this.keepWritten({ ...kept, why: e.message }); // it was kept before, and isn't lost now
        else this.tell(cx, e.message, { bad: true });
      } finally {
        this.acting.delete(id);
      }
    }, (cx) => {
      this.acting.delete(id);
      fail?.();
      this.tell(cx, "Herdr stopped this halfway. Look at the list to see whether it was done", { bad: true });
    });
  }

  tell(cx, text, more = {}) {
    const note = { text, ...more };
    this.note = note;
    cx.timer.after(6000, (cx) => {
      if (this.note !== note) return;
      this.note = null;
      cx.notify();
    });
  }

  // Says why the day has no backup: once, and again if it is another reason.
  warn(cx, why) {
    if (why && why !== this.warned) this.tell(cx, why[0].toUpperCase() + why.slice(1), { bad: true });
    this.warned = why;
  }

  step(cx, how, run = false) {
    this.act(cx, () => (run ? [how, "--run"] : [how]), {
      done: (r, cx, can) => {
        this.streak = { n: 0, at: 0 };
        const word = how === "undo" ? "Undid" : "Redid";
        const n = r.labels.length;
        const text = n === 1 ? `${word}: ${r.labels[0]}` : n ? `${word} ${n} changes` : r.outcome?.kept ? "Nothing left to take back: it has changed since" : `Nothing to ${how}`;
        this.tell(cx, [text, can].filter(Boolean).join(". "), { redo: how === "undo" && n === 1, undo: how === "redo" && n === 1 });
        if (r.ids[0]) this.reveal(r.ids[0]);
      },
    });
  }

  // ---- where you are

  // Keeps what `work` gave until one of `on` is different. A draw asks for the
  // rows several times, and a long list takes a while to go through.
  keep(name, on, work) {
    const had = this.kept[name];
    if (had?.on.every((x, i) => x === on[i])) return had.value;
    const value = work();
    this.kept[name] = { on, value };
    return value;
  }

  members() { return this.keep("members", [this.spaces, this.place.space, this.synced], () => project(this.spaces ?? [], this.place.space, spaces().map((s) => s.id))); }

  // How many tasks are left in each scope. null: not known yet.
  counts() {
    const { spaces: all } = this;
    if (!all) return { space: null, project: null, all: null, plan: null };
    const groups = this.plan()?.groups;
    return this.keep("counts", [all, this.place.space, this.synced, groups], () => ({ space: left(all.filter((s) => s.id === this.place.space)), project: left(this.members()), all: left(all), plan: groups ? groups.reduce((n, g) => n + planCount(g.rows).open, 0) : null }));
  }

  // The spaces on screen. All of them leaves out the empty ones.
  shown() {
    const { scope, space } = this.place;
    const all = this.spaces ?? [];
    if (scope === "space") return all.filter((s) => s.id === space);
    if (scope === "project") return this.members();
    return this.keep("shown", [all, this.synced], () => projects(all, spaces().map((s) => s.id)).filter((s) => s.tasks.length));
  }

  closed() {
    const known = machines(this.spaces);
    return this.keep("closed", [this.spaces, this.synced, JSON.stringify(known)], () => closedSpaces(this.spaces ?? [], spaces(), known));
  }

  rows() {
    const { scope, space } = this.place;
    const query = this.finding ? this.query.value() : "";
    const fromRows = this.fromRows();
    if (scope === "plan") {
      const plan = this.plan();
      return this.keep("plan rows", [plan?.groups, this.folds, this.planDone, query], () => (plan?.groups ? planRows(plan, this.members()[0].id, { folded: this.folded, all: this.planDone, query }) : []));
    }
    const closed = this.closed();
    const { byStatus, sort, lift, hideDone, allDone, folded } = this;
    return this.keep("rows", [this.spaces, scope, space, this.synced, closed, this.folds, hideDone, query, byStatus, sort, lift, allDone, fromRows], () => {
      const how = { heads: scope !== "space", folded, hideDone, query, closed, labels: (task) => this.labelsOf(task) };
      return byStatus ? statusRows(this.shown(), { ...how, sort, allDone, space: closed.has(space) ? null : space }) : rowsOf(this.shown(), { ...how, lift });
    });
  }

  // The list on screen is by status, so nothing in it is arranged by hand.
  flat() { return this.byStatus && this.place.scope !== "plan"; }

  save(name, value) { localStorage.setItem(name, JSON.stringify((this[name] = value))); }

  // Another way to list the same tasks. The selection stays where it can.
  arrange(cx, how) {
    if (Object.entries(how).every(([name, value]) => this[name] === value)) return;
    this.commit(cx, false);
    const before = this.rows();
    for (const [name, value] of Object.entries(how)) this.save(name, value);
    this.allDone = false;
    this.heights.clear(); // the same tasks, with another line below them
    if (!this.byStatus && this.get(this.place.task)) this.unwrap(this.place.task);
    this.keepSelection(before);
    this.target = this.place.task;
  }

  // All there is to set, in either view, so nothing has to be looked for.
  viewMenu() {
    const { byStatus, sort, lift } = this;
    const plan = this.place.scope === "plan";
    this.menu = {
      by: "view", quick: true, title: "View", at: 0,
      items: plan ? [{ label: "Finished rows", on: this.planDone, key: "d", run: () => this.toggleDone(true) }] : [
        { label: "Outline, arranged by hand", on: !byStatus, key: byStatus ? "v" : undefined, run: (cx) => this.arrange(cx, { byStatus: false }) },
        { label: "By status", on: byStatus, key: byStatus ? undefined : "v", run: (cx) => this.arrange(cx, { byStatus: true }) },
        ...Object.entries(SORTS).map(([name, label], i) => ({ label: `Sort by ${label}`, on: byStatus && sort === name, key: String(i + 1), gap: !i, run: (cx) => this.arrange(cx, { byStatus: true, sort: name }) })),
        { label: "Outline: waiting on you at the top", on: lift, gap: true, run: (cx) => this.toggleLift(cx) },
        { label: "Finished tasks", on: !this.hideDone, key: "d", run: () => this.toggleDone() },
        { label: "Edit as text, or paste a list", key: "⇧E", chord: "shift-e", gap: true, run: (cx) => this.editText(cx) },
      ],
    };
  }

  toggleLift(cx) {
    this.arrange(cx, { lift: !this.lift });
    const where = this.lift ? "at the top" : "listed where it belongs";
    if (this.byStatus) this.tell(cx, `In the outline (v), what waits on you is now ${where}`);
    else if (!this.lift) this.tell(cx, `What waits on you is ${where}. n goes through it`);
  }

  // By status, all that was finished.
  moreDone() {
    const at = this.rows().findIndex((r) => r.kind === "more");
    this.allDone = true;
    if (at >= 0) this.place.task = this.rows()[at].id;
  }

  keepSelection(before = []) { this.place.task = nearest(before, this.rows(), this.place.task); }

  go(cx, next, chosen = true) {
    this.leaveText(cx);
    this.wholeLeave(cx);
    visit(this.trail, { ...this.place });
    const { scope, task } = this.place;
    if (next.scope && (next.scope === "plan") !== (scope === "plan")) {
      next = { task: this.aside, ...next };
      this.aside = task;
    }
    Object.assign(this.place, { open: null }, next);
    if (next.scope && chosen) localStorage.setItem("scope", JSON.stringify((this.want = next.scope)));
    this.edit = this.menu = null;
    this.keepSelection();
    cx.notify();
  }

  travel(cx, to) {
    const place = travel(this.trail, { ...this.place }, to, (p) => this.spaces?.some((s) => s.id === p.space) && (!p.open || this.there(p.open)) && (p.scope !== "plan" || this.plans.get(project(this.spaces, p.space)[0].id)?.groups));
    if (!place) return;
    this.leaveText(cx);
    this.place = place;
    this.want = place.scope;
    this.menu = null;
    this.keepSelection();
    cx.notify();
  }

  select(id) {
    this.place.task = id;
    // The history stays, and the list behind it goes to what was brought back.
    if (this.place.open && this.place.open !== HISTORY) this.place.open = this.there(id) ? id : null;
    this.target = id; // render brings it into view
  }

  // Opens what it is folded into, and selects it. By status, not every task is
  // listed. `sure`: it has to be, so if need be the outline shows it.
  reveal(id, sure = false) {
    if (!this.get(id)) return;
    this.unwrap(id, sure);
    if (this.rows().some((r) => r.id === id)) this.select(id);
  }

  // Is it at the top, with what waits on you, and not where it is kept? The
  // tasks of a closed space all stay where they are.
  up(id) { return this.lift && !this.flat() && this.needsYou(id); }

  needsYou(id) {
    const at = this.get(id);
    return Boolean(at) && waits(at.task) && !this.closed().has(at.space);
  }

  unwrap(id, sure = false) {
    if (this.byStatus) {
      const { task, space } = this.get(id);
      const group = groupOf(task);
      if (statusRows(this.spaces.filter((s) => s.id === space), { allDone: true }).some((r) => r.id === id)) {
        this.unfold(group);
        if (group === DONE && !this.rows().some((r) => r.id === id)) this.allDone = true;
        return;
      }
      if (!sure) return;
      this.byStatus = false; // for now: the next panel is by status again
    }
    for (let at = this.get(id); ; at = this.get(at.parent.id)) {
      if (this.up(at.task.id)) return this.unfold(ASKS);
      if (!at.parent) return this.unfold(at.space);
      this.unfold(at.parent.id);
    }
  }

  fold(id, on = !this.folded.has(id)) {
    if (on) this.folded.add(id);
    else this.folded.delete(id);
    this.folds++;
    localStorage.setItem("folded", JSON.stringify([...this.folded].slice(-2000)));
  }
  unfold(id) { if (this.folded.has(id)) this.fold(id, false); }

  foldAll(id) {
    const on = !this.folded.has(id);
    const walk = (t) => { if (t.kids.length) this.fold(t.id, on); t.kids.forEach(walk); };
    walk(this.get(id).task);
  }

  // Leave the keyboard where it was before.
  leave() { run("pane.focus", this.terminal ? { terminal: this.terminal } : {}); }

  // ---- what you can do to a task

  at() { return this.spaces ? this.get(this.place.task) : null; }

  openTo(cx, space) {
    if (!this.closed().has(space)) return true;
    this.tell(cx, "This space is closed. Its tasks can be finished, moved or deleted, but nothing can be added.");
    return false;
  }

  finish(cx, id) {
    if (isAsked(this.get(id)?.task)) return this.show(cx, id); // it is answered, and not ticked off
    this.act(cx, () => [isDone(this.get(id)?.task ?? {}) ? "reopen" : "done", id], { id });
  }

  // ---- checks in a text

  checkKey(id, { text }, n) { return `${id}/${n}/${text}`; }

  isTicked(id, check, n) { return this.ticking.get(this.checkKey(id, check, n))?.on ?? check.done; }

  // "2/5", also while the last tick is on its way.
  ticked({ id, checks }, some = checks) {
    if (!checks?.length) return null;
    return `${checks.filter((c, n) => some.includes(c) && this.isTicked(id, c, n)).length}/${some.length}`;
  }

  // The box changes at once. The text can be another one by the time the command
  // has its turn, so it gets what the check says as well as its place.
  tickCheck(cx, id, n) {
    const check = this.get(id)?.task.checks?.[n];
    if (!check) return;
    const key = this.checkKey(id, check, n);
    const mine = { on: !this.isTicked(id, check, n) };
    this.ticking.set(key, mine);
    const over = () => { if (this.ticking.get(key) === mine) this.ticking.delete(key); };
    this.act(cx, () => ["tick", id, String(n + 1), `--says=${check.text}`, ...(mine.on ? [] : ["--off"])], { done: over, fail: over });
    cx.notify();
  }

  // Where the keys are, or null: then they are for the whole task.
  // What you noted at a check, or "".
  myNote(id, check, n) {
    return this.penned.get(this.checkKey(id, check, n))?.text ?? check.notes?.find((note) => note.by === "you")?.text ?? "";
  }

  // What was written at the checks of a task and isn't saved: the panel closed,
  // or the command refused it. `at` is -1 if the check is gone.
  heldNotes({ id, checks }) {
    return Object.entries(shared(`${NAME}.remarks`) ?? {}).flatMap(([key, text]) => {
      const [of, n, ...says] = key.split("/");
      if (of !== id || this.noting?.key === key) return [];
      const at = checkAt(checks, Number(n), says.join("/"));
      return at >= 0 && this.myNote(id, checks[at], at) === text ? [] : [{ key, text, says: says.join("/"), at }];
    });
  }

  holdNote(key, text) {
    const had = shared(`${NAME}.remarks`) ?? {};
    const all = Object.fromEntries(Object.entries(had).filter(([x]) => x !== key && this.get(x.split("/")[0])));
    if (text) all[key] = text;
    if (JSON.stringify(all) !== JSON.stringify(had)) setShared(`${NAME}.remarks`, all);
  }

  holdNoting() {
    if (this.noting) this.holdNote(this.noting.key, this.remark.value().trim() === this.noting.was ? null : this.remark.value());
  }

  // Opens the field at a check, with what is there already.
  openNote(cx, id, n) {
    this.endNote(cx, false);
    const { task } = this.get(id) ?? {};
    const check = task?.checks?.[n];
    if (!check) return;
    const was = this.myNote(id, check, n);
    const held = this.heldNotes(task).find((h) => h.at === n);
    const text = held?.text ?? was;
    this.noting = { id, n, says: check.text, key: held?.key ?? this.checkKey(id, check, n), was };
    this.remarked = [text, text];
    this.remark.set_value(chipped(text));
    this.remark.set_auto_grow(1, this.fits(18, 10, text));
    this.remark.set_selected_range({ start: text.length, end: text.length });
    this.remark.focus();
    this.keepUp(cx);
  }

  noteTyped(cx) {
    const { noting } = this;
    const text = this.remark.value();
    if (!noting || text === this.remarked[0]) return;
    this.remarked = [text, this.remarked[0]];
    this.remark.set_auto_grow(1, this.fits(18, 10, text));
    this.keepUp(cx);
    cx.timer.after(400, () => { if (this.noting === noting && this.remarked[0] === text) this.holdNoting(); });
  }

  // Saves what was written. Until the command has done it the words are kept, so
  // if it can't be done they are still there.
  endNote(cx, back) {
    const { noting } = this;
    if (!noting) return;
    const { id, n, says, key, was } = noting;
    const text = this.remark.value().replace(/^(\s*\n)+|\s+$/g, "");
    this.noting = null;
    if (back) this.list.focus();
    cx.notify();
    this.holdNote(key, text === was ? null : text);
    if (text === was || n < 0) return;
    const at = this.checkKey(id, { text: says }, n);
    const mine = { text };
    this.penned.set(at, mine);
    const over = () => { if (this.penned.get(at) === mine) this.penned.delete(at); };
    this.act(cx, () => ["note", id, String(n + 1), `--says=${says}`, "--", text], {
      done: () => { over(); if (shared(`${NAME}.remarks`)?.[key] === text) this.holdNote(key, null); }, fail: over,
    });
  }

  atCheck() {
    const { open } = this.place;
    const count = (this.check?.id === open && !planKey(open ?? "") && this.get(open)?.task.checks?.length) || 0;
    return count && !this.edit ? Math.min(this.check.n, count - 1) : null;
  }

  // The keys on a page with checks: one goes to them, and there they are for
  // the checks. The pane has the same ones.
  checkKeys(cx) {
    const { open } = this.place;
    const checks = open && !planKey(open) ? this.get(open)?.task.checks : null;
    if (!checks?.length) return {};
    const at = this.atCheck();
    const go = (n) => () => this.goCheck(Math.max(0, Math.min(checks.length - 1, n)));
    const into = go(checks.findIndex((c, n) => !this.isTicked(open, c, n)));
    if (at === null) return { right: into, l: into };
    const [next, back, off, note] = [go(at + 1), go(at - 1), () => this.goCheck(null), () => this.openNote(cx, open, at)];
    return {
      down: next, j: next, up: back, k: back, home: go(0), end: go(checks.length - 1), right: () => {}, l: () => {},
      left: off, h: off, escape: off, space: () => this.tickCheck(cx, open, at), enter: note, "shift-enter": note,
    };
  }

  goCheck(n) {
    this.check = n === null ? null : { id: this.place.open, n, moved: true };
  }

  startStop(cx, id) {
    if (isAsked(this.get(id)?.task)) return this.show(cx, id);
    this.act(cx, () => [this.get(id)?.task.status === "doing" ? "reopen" : "start", id], { id });
  }
  setStatus(cx, id, status) {
    const group = STATUSES[status][2];
    if (this.flat() || (group === ASKS && this.lift)) this.unfold(group); // so it can be seen where it went
    this.act(cx, () => (this.get(id)?.task.status === status ? null : ["status", id, status]), { id });
  }
  importance(cx, id) {
    this.act(cx, () => ["importance", id, { normal: "high", high: "low", low: "normal" }[this.get(id)?.task.importance]], { id });
  }
  remove(cx, id) { this.act(cx, () => ["remove", id], { id }); }

  move(cx, id, how) {
    if (how === "nest" || how === "unnest" ? false : this.filtered(cx)) return;
    if (this.flat() || this.up(id)) return this.sorted(cx);
    this.see(cx, id); // the command can't tell which of two that changed places you moved
    this.act(cx, () => {
      const args = keyMove(this.spaces, this.place.scope === "space" ? [] : this.members(), this.closed(), this.real(id), how, this.away());
      if (how === "nest" && args) this.unfold(args.at(-1));
      return args;
    }, { id, quiet: true, done: () => this.reveal(id) });
  }

  filtering() { return this.finding && Boolean(this.query.value().trim()); }

  filtered(cx) {
    if (!this.filtering()) return false;
    this.tell(cx, "Clear the filter to rearrange tasks");
    return true;
  }

  // Which tasks the outline doesn't show where they are kept.
  away() { return this.lift ? waits : () => false; }

  sorted(cx) { this.tell(cx, this.flat() ? `Sorted by ${SORTS[this.sort]}. Press v for the outline, to arrange by hand` : "What waits on you is sorted by importance (p), then by age"); }

  // ---- typing

  draft(cx, draft) {
    if (!this.openTo(cx, draft.space)) return;
    this.commit(cx, false); // what is being typed elsewhere is kept
    if (draft.parent) this.unfold(draft.parent);
    this.unfold(this.flat() ? TODO : draft.space);
    this.edit = { draft, on: "title", text: "" };
    this.begin("", cx);
  }

  rename(cx, id) {
    if (this.edit?.id !== id || this.edit.whole) this.commit(cx, false); // what is being typed elsewhere is kept
    const at = this.get(id);
    if (!at) return;
    const said = this.sending.get(id); // what was just written, and isn't in the list yet
    this.edit = { id, on: "title", text: brief(said === undefined ? at.task : { ...at.task, body: said }) };
    this.place.task = id;
    this.begin(at.task.title, cx);
  }

  // All of a task's text, where it is read. What a question says is up to
  // whoever asks it.
  compose(cx, id) {
    const { task } = this.get(id) ?? {};
    if (!task || task.ask || this.edit?.whole) return;
    this.commit(cx, false);
    // It starts from what wasn't saved, or what is on its way, or what is there.
    // `text`: what saving replaces. `fresh`: that is what is in the field.
    const held = this.textHeld(id);
    const said = held ? undefined : this.sending.get(id);
    // A refused one already knows the newer text, maybe before the list does. A
    // draft of an older text than there is now replaces it only when you say so.
    const text = held?.refused ? held.base : task.body ?? "";
    const refused = held && (held.refused || held.base !== text);
    this.edit = { id, on: "text", whole: true, value: held?.value ?? said ?? text, text, refused, after: said !== undefined, fresh: !held && said === undefined };
    this.begin(task.title, cx);
  }

  // `edit.on` says which of the two fields is there, `edit.text` what the text
  // was. Null: it can't be written here.
  begin(title, cx) {
    if (this.edit.whole) return this.wholeOpen(cx);
    const { on, text } = this.edit;
    this.note = this.menu = null;
    this.field.set_value((this.was = title));
    this.wrote = [text ?? "", text ?? ""];
    this.notes.set_value(chipped(text ?? ""));
    this.notes.set_auto_grow(1, 8);
    (on === "text" ? this.notes : this.field).focus();
    this.target = this.edit.id ?? "draft";
    cx.notify();
  }

  // While you type, a field grows with what is in it. The next drawing brings
  // it into view again, and with it the cursor.
  keepUp(cx) {
    if (this.writing === this.say || this.noting || this.edit?.whole) this.grown = true;
    else if (this.edit) this.target = this.edit.id ?? "draft";
    else return;
    cx.notify();
  }

  // How many rows of a field there is room for on a task's page, up to `most`.
  // A field with more than that scrolls by itself, or the cursor could be in a
  // part of it that is out of view.
  fits(line, most, text = "") {
    const { height } = this.page.viewport_size();
    const below = 36 + (pieces(text).some((p) => p.file) ? 65 : 0); // its pictures are small
    return Math.max(1, Math.min(most, Math.floor(((height || 600) - below) / line)));
  }

  // From the title to the text below it, or back.
  turnTo(cx, on) {
    const { edit } = this;
    if (!edit || edit.on === on || edit.text === null) return;
    edit.on = on; // first, or the field that is left would save
    (on === "text" ? this.notes : this.field).focus();
    this.target = edit.id ?? "draft";
    cx.notify();
  }

  // Enter in the title. With ⇧ it goes on to the text.
  entered(cx, shift) {
    this.entering = null;
    if (this.edit?.on !== "title") return;
    if (shift && this.edit.text !== null) this.turnTo(cx, "text");
    else this.commit(cx, true);
  }

  // Enter and Tab belong to the field, so they arrive as text. One more
  // character than before is a key; more than that was pasted. Only the event
  // that comes with Enter knows about ⇧. Should there be none, it is plain.
  typed(cx) {
    const value = this.field.value();
    const was = this.was ?? "";
    this.was = value;
    if (!this.edit || !/[\n\t]/.test(value)) return;
    const key = value.length === was.length + 1 ? value.match(/[\n\t]/)[0] : null;
    const at = Math.max(0, this.field.selected_range().start - (key ? 1 : 0));
    this.was = value.replace(/[\n\t]+/g, key ? "" : " ");
    this.field.set_value(this.was);
    this.field.set_selected_range({ start: at, end: at });
    if (key === "\t") this.shift(cx, "nest");
    else if (key) {
      const mine = (this.entering = {});
      cx.timer.after(50, (cx) => { if (this.entering === mine) this.entered(cx, false); });
    }
    cx.notify();
  }

  shift(cx, how) {
    const { edit } = this;
    if (edit.id) return this.move(cx, edit.id, how);
    if (this.flat()) return this.sorted(cx);
    edit.draft = nestDraft(this.spaces, edit.draft, how, this.away());
    if (edit.draft.parent) this.unfold(edit.draft.parent);
    cx.notify();
  }

  // entered: Enter was pressed, and a next task is wanted. Otherwise the fields
  // have lost the keyboard, and what was typed is kept.
  // `explicit`: asked to save, which for all of a text counts, see whole.js.
  commit(cx, entered, explicit = entered) {
    const { edit } = this;
    if (!edit) return;
    if (edit.whole) return this.wholeCommit(cx, entered, explicit);
    const line = (text) => text.replace(/\s+/g, " ").trim();
    let title = line(this.field.value());
    let text = this.notes.value().replace(/^(\s*\n)+|\s+$/g, "");
    const end = () => {
      this.edit = null;
      if (entered) this.list.focus();
      cx.notify();
    };
    if (edit.id) {
      if (edit.on === "text") this.parted = { id: edit.id, value: this.notes.value(), at: this.notes.selected_range(), text, when: Date.now() };
      const said = edit.text === null || text === edit.text ? null : text;
      const args = [...(said === null ? [] : [`--text=${said}`]), ...(title && title !== this.get(edit.id)?.task.title ? ["--", title] : [])];
      if (said !== null) this.sending.set(edit.id, said);
      const { task } = this.get(edit.id) ?? {};
      const write = () => ({ kind: "edit", id: this.real(edit.id), had: { title: task?.title, text: edit.text ?? "" }, ...(said === null ? {} : { text: said }), ...(args.includes("--") ? { title } : {}) });
      if (args.length) this.act(cx, () => ["edit", edit.id, ...args], { id: edit.id, done: () => this.textSaved(edit.id, said), fail: () => this.sending.delete(edit.id), write });
      return end();
    }
    if (!title && text) {
      // Nothing that was written is dropped for want of a title.
      const [first, ...rest] = text.split("\n");
      title = line(first);
      text = rest.join("\n").trim();
    }
    if (!title) {
      // On an empty one, Enter steps out a level, and then stops.
      const out = entered && !this.flat() ? nestDraft(this.spaces, edit.draft, "unnest") : edit.draft;
      if (out === edit.draft) return end();
      edit.draft = out;
      return cx.notify();
    }
    // It is in the list at once, and the next one can be typed while it is saved.
    const { draft } = edit;
    const add = { draft, title, text: text || null, id: `new-${Date.now().toString(36)}-${++this.made}` };
    this.adding.push(add);
    this.spaces = putTask(this.spaces, draft, add.id, title, add.text);
    this.place.task = add.id;
    const gone = () => (this.adding = this.adding.filter((a) => a !== add));
    this.act(cx, () => addArgs(this.settled(draft), title, text), {
      id: add.id, quiet: true,
      saved: (r) => { this.gotId(add.id, r.id); gone(); },
      fail: () => { gone(); this.stale = true; },
      write: () => ({ kind: "add", id: add.id, draft: add.draft, title, text: add.text }),
    });
    if (!entered) return end();
    this.edit = { draft: { ...draft, after: add.id }, on: "title", text: "" };
    this.begin("", cx);
  }

  // ---- files

  // A drop doesn't say where it happened, so each row asks for its own. Anywhere
  // else it lands in what is open.
  dropped({ paths }, cx, row) {
    const files = paths.filter((p) => !isMention(p)); // a task that was dragged here
    if (!files.length) return;
    const id = row ?? this.edit?.id ?? (this.edit ? "draft" : this.place.open);
    const no = this.closedTo(id);
    if (no) this.tell(cx, no, { bad: true });
    else this.attach(cx, id, files);
    cx.notify();
  }

  // Why nothing can be put into it, if nothing can.
  closedTo(id) {
    if (id === "draft") return this.edit?.draft ? null : "The new task is gone";
    if (!id) return "Drop it on a task";
    if (planKey(id)) return "The plan can only be changed in its file";
    const { task } = this.get(id) ?? {};
    if (!task) return "Drop it on a task";
    return task.ask && !isAsked(task) ? "This question has its answer. Take it back first, to add to it" : null;
  }

  // The system's window for choosing files takes the keyboard, and that isn't
  // leaving the field.
  browse(cx, id, field) {
    if (this.browsing) return;
    this.browsing = true;
    cx.spawn(async (cx) => {
      let files = null;
      try { files = await pickFiles({ prompt: "Attach", multiple: true }); } catch (e) { this.tell(cx, e.message, { bad: true }); }
      this.browsing = false;
      if (field === this.say ? this.saying === id : field === this.remark ? this.noting : this.edit) field.focus();
      if (files?.length) this.attach(cx, id, files);
      cx.notify();
    });
  }

  // Copies them, one after the other: Herdr gives a command half a minute.
  attach(cx, id, files) {
    const coming = (this.coming = { id, n: files.length, at: 0, slow: false });
    cx.timer.after(SLOW, (cx) => { coming.slow = true; cx.notify(); });
    const before = this.copying;
    let done;
    this.copying = new Promise((go) => (done = go));
    cx.spawn(async (cx) => {
      await before;
      this.coming = coming;
      const [items, wrong] = [[], []];
      for (const file of files) {
        try { items.push(...(await attach(file === PASTED ? null : file, (args) => this.call(cx, args)))); } catch (e) { wrong.push(e.message); }
        coming.at++;
        cx.notify();
      }
      if (this.coming === coming) this.coming = null;
      done();
      if (wrong.length) this.tell(cx, wrong.length > 1 ? `${wrong.length} files weren't attached. ${wrong[0]}` : wrong[0], { bad: true });
      if (items.length) this.put(cx, id, items, wrong.length > 0); // which would say that all went well
      cx.notify();
    });
  }

  // Writes them into the text, wherever it is by now.
  put(cx, id, items, quiet) {
    const { edit } = this;
    const here = edit && (id === "draft" ? edit.draft : edit.id === id);
    const note = id.startsWith(NOTE) ? id.slice(NOTE.length) : null;
    const no = note === null && this.closedTo(id);
    if (no) return this.tell(cx, no, { bad: true });
    const end = (text) => ({ start: text.length, end: text.length });
    const write = (field, at = field.selected_range()) => {
      const next = placed(field.value(), at, items);
      field.set_value(chipped(next.text));
      field.set_selected_range({ start: next.at, end: next.at });
      return next.text;
    };
    if (note !== null) {
      if (this.noting?.key === note) {
        this.remarked = [write(this.remark), this.remarked[0]];
        return this.keepUp(cx);
      }
      const had = shared(`${NAME}.remarks`)?.[note] ?? "";
      return this.holdNote(note, placed(had, end(had), items).text);
    }
    if (here && edit.whole) return this.wholePut(cx, items);
    if (here && edit.text !== null) {
      // An opened text has its cursor at the start, and nobody put it there.
      const text = this.notes.value();
      const chosen = edit.on === "text" && (text !== edit.text || this.notes.selected_range().end > 0);
      this.wrote = [write(this.notes, chosen ? undefined : end(text)), this.wrote[0]];
      return this.keepUp(cx);
    }
    if (isAsked(this.get(id).task)) {
      if (this.saying === id) {
        this.filled = write(this.say);
        this.setUnsent(id, { text: this.filled });
        return this.keepUp(cx);
      }
      const had = this.unsent(id).text ?? "";
      return this.setUnsent(id, { text: placed(had, end(had), items).text });
    }
    // Nobody is writing there, or no longer: going to get a file takes the
    // keyboard away, and that saves the text.
    this.act(cx, () => {
      const text = this.get(id)?.task.body ?? "";
      const { parted } = this;
      const back = parted?.id === id && parted.text === text && Date.now() - parted.when < RECENT;
      const next = back ? placed(parted.value, parted.at, items) : placed(text, end(text), items);
      const saved = next.text.replace(/^(\s*\n)+|\s+$/g, "");
      this.parted = { id, value: next.text, at: { start: next.at, end: next.at }, text: saved, when: Date.now() };
      return ["edit", id, `--text=${saved}`];
    }, { id, quiet });
  }

  // Shows a copy in its folder. It is never opened: an agent may have put it there.
  locate(cx, file) {
    cx.spawn(async (cx) => {
      try { await this.heard(reveal(file, (what) => within(cx, LOST, what))); } catch (e) { this.tell(cx, e.message, { bad: true }); }
      cx.notify();
    });
  }

  // What stands for a copy in the text that names it.
  chip({ token, line_height, available_width, selected }, t) {
    const [one] = pieces(token.text);
    const name = !one.file ? "clip" : one.movie ? opening(one.movie).sign : "image";
    return h_flex().h(line_height).max_w(available_width).items_center().child(h_flex().h(line_height - 2).min_w(0).px(5).gap(4).items_center().rounded(5).bg(selected ? fade(t.accent, "44") : t.hover).border_1().border_color(t.border)
      .child(icon(name, 11, t.muted)).child(div().min_w(0).truncate().text_size(12).line_height("16px").child(token.label)));
  }

  // Beside a field. Pressing it leaves the keyboard where it is.
  clip(id, field, t) {
    if (this.coming?.id === id && this.coming.slow) return div().id("attaching").size(20).flex_none().flex().items_center().justify_center().accessibility_label("Attaching").child(icon("spinner", 12, t.muted).spin(900));
    return this.tool("attach", "clip", "Attach files, or drop them here", t, (cx) => { this.browse(cx, id, field); cx.notify(); });
  }

  // Small, below the field that names them.
  thumbs(text, t) {
    const all = shelf() ? pieces(text).filter((p) => p.file) : [];
    if (!all.length) return null;
    return h_flex().w_full().flex_wrap().gap(6).children(all.map((one, i) => {
      const { w, h } = fitted(one, 120, 56);
      return div().id(`preview-${i}`).relative().w(w + 2).h(h + 2).flex_none().rounded(5).overflow_hidden().border_1().border_color(t.border).bg(t.hover).tooltip(one.label || kindOf(one)).accessibility_label(one.label || kindOf(one))
        .child(this.shot(one.file, w, h));
    }));
  }

  // ---- menus, drawn in the panel itself

  assign(id, cx) {
    const now = this.get(id)?.task.assignee ?? null;
    const here = this.spaces.find((s) => s.id === this.get(id).space)?.herdr;
    const all = agents().map((a) => ({ who: agentName(a), near: a.space === here }));
    const names = [...new Set(all.sort((a, b) => b.near - a.near).map((a) => a.who))];
    const put = (who) => (cx) => this.act(cx, () => ["assign", id, ...(who ? [who] : [])], { id });
    const hears = (who) => (this.listening.has(who) ? "listening" : undefined);
    const items = () => [{ label: "You", on: now === "you", run: put("you") }, ...names.map((who) => ({ label: who, tail: true, on: now === who, word: hears(who), run: put(who) })), { label: "Nobody", on: !now, run: put(null) }];
    const menu = (this.menu = { title: "Assign to", at: 0, items: items() });
    if (cx) this.askListening(cx, () => { if (this.menu === menu) menu.items = items(); });
  }

  // Who would be sent a message, by the rules the command sends with. Asking
  // Herdr takes a moment, so it is done as the menu opens, not with the list.
  // Until it answers, the menu says what it said last.
  askListening(cx, then) {
    cx.spawn(async (cx) => {
      try {
        const { listeners } = await this.call(cx, ["listen", "who"]);
        this.listening = new Set(listeners.filter((l) => l.reachable).map((l) => l.name));
      } catch {
        return; // the menu works without it
      }
      then();
      cx.notify();
    });
  }

  // Every status. A question has none of them until it is answered: it can only
  // be dropped. On a task's page the menu is at the button that names it.
  statusMenu(id) {
    const { task } = this.get(id);
    const asks = isAsked(task);
    const all = Object.entries(STATUSES).filter(([status]) => !asks || status === "dropped");
    this.menu = {
      by: this.place.open === id && !task.ask ? "status" : undefined, quick: true, title: "Status", at: Math.max(0, all.findIndex(([status]) => status === task.status)),
      items: all.map(([status, [label, about]], i) => ({
        label, about: asks ? "without an answer" : about, on: task.status === status, key: String(i + 1), gap: status === "waiting",
        run: (cx) => this.setStatus(cx, id, status),
      })),
    };
  }

  moveTo(id) {
    const closed = this.closed();
    const from = this.get(id).space;
    const near = new Set(this.members());
    const to = [...near, ...this.spaces.filter((s) => !near.has(s))].filter((s) => !closed.has(s.id));
    this.menu = {
      title: "Move to", at: 0,
      items: to.map((s) => ({ label: s.name, on: s.id === from, run: (cx) => this.act(cx, () => ["--space", s.id, "move", id], { id }) })),
    };
  }

  actions(id) {
    const { task, space } = this.get(id);
    const open = { key: "o", run: (cx) => this.show(cx, id) };
    this.menu = {
      title: task.title, at: 0,
      items: [
        ...(isAsked(task) ? [{ label: "Answer", ...open }] : [
          { label: isDone(task) ? "Reopen" : "Finish", key: "space", run: (cx) => this.finish(cx, id) },
          { label: task.status === "doing" ? "Not in progress" : "In progress", key: "s", run: (cx) => this.startStop(cx, id) },
        ]),
        { label: "Status", key: "⇧S", run: () => this.statusMenu(id) },
        { label: "Edit the title", key: "e", run: (cx) => this.rename(cx, id) },
        { label: "New subtask", key: "⇧↩", run: (cx) => this.draft(cx, { space, parent: id, after: null }) },
        { label: "Assign", key: "a", run: (cx) => this.assign(id, cx) },
        { label: "Importance", key: "p", run: (cx) => this.importance(cx, id) },
        { label: "Labels", key: "t", run: (cx) => this.tag(cx, id) },
        { label: "Waits for", key: "w", run: (cx) => this.waitMenu(cx, id) },
        { label: "Move to another space", key: "m", run: () => this.moveTo(id) },
        ...(isAsked(task) ? [] : [{ label: "Read its text", ...open }]),
        { label: "Delete", key: "⌫", run: (cx) => this.remove(cx, id) },
      ],
    };
  }

  planActions(id) {
    const { item } = this.row(id);
    const mine = this.links().get(item.key);
    this.menu = {
      title: item.title, at: 0,
      items: [
        { label: "Read all of it", key: "o", run: (cx) => this.show(cx, id) },
        ...(mine ? [{ label: `Go to its task in ${mine.space.name}`, key: "m", run: (cx) => this.adopt(cx, id) }] : item.done || item.rows ? [] : [{ label: "Make it a task", key: "m", run: (cx) => this.adopt(cx, id) }]),
        { label: this.planDone ? "Hide finished rows" : "Show finished rows", key: "d", run: () => this.toggleDone(true) },
      ],
    };
  }

  pick(cx, item) {
    if (!item?.stay) this.menu = null;
    item?.run?.(cx);
    cx.notify();
  }

  // ---- labels

  // Its own, and for a task made from a row of the plan the row's too.
  labelsOf(task) {
    const more = task.plan && this.fromRows().get(task.id);
    return more ? allLabels(task.labels ?? [], more) : task.labels ?? [];
  }

  // What those have from their rows, by task. It is the plan's, so it isn't
  // kept with them. A plan that hasn't been read gives nothing. Worked out once
  // for a list and its plans, and only the projects that have one are gone
  // through: every row asks.
  fromRows() {
    return this.keep("row labels", [this.spaces, this.plans.size, ...[...this.plans.values()].map((p) => p.groups)], () => {
      const out = new Map();
      for (const [top, plan] of this.plans) {
        if (!plan.index) continue;
        for (const space of project(this.spaces ?? [], top)) each(space.tasks, (task) => {
          const labels = task.plan && plan.index.get(task.plan)?.item.labels;
          if (labels?.length) out.set(task.id, labels);
        });
      }
      return out;
    });
  }

  // What there is to pick from: the labels of this task's project, in its list
  // and in its plan.
  known(space) {
    const members = project(this.spaces, space);
    const lists = [];
    for (const s of members) each(s.tasks, (task) => lists.push(this.labelsOf(task)));
    const rows = [...(this.plans.get(members[0].id)?.index?.values() ?? [])].flatMap((at) => at.item.labels ?? []);
    return byUse(lists, rows);
  }

  // The menu of `t`.
  tag(cx, id) {
    const { task, space } = this.get(id);
    const own = task.labels ?? [];
    const fixed = this.fromRows().get(task.id) ?? [];
    this.pickFor(cx, "labels", id, own, { fixed, known: allLabels(own, fixed, this.known(space)) });
  }

  labelItems() {
    const { known, now, fixed, typed } = this.picking;
    const { found, make } = labelChoices(known, typed);
    return [
      ...found.map((name) => (hasLabel(fixed, name)
        ? { name, label: name, on: true, about: "from the plan", stay: true }
        : { name, label: name, on: hasLabel(now, name), stay: true, run: () => this.toggleLabel(name) })),
      ...(make ? [{ name: make, label: `New label “${make}”`, gap: found.length > 0, stay: true, run: () => this.newLabel(make) }] : []),
    ];
  }

  toggleLabel(name) {
    const { picking } = this;
    picking.now = hasLabel(picking.now, name) ? picking.now.filter((x) => !sameLabel(x, name)) : [...picking.now, name];
    this.menu.items = this.labelItems();
  }

  newLabel(name) {
    this.picking.known.push(name);
    this.picking.now.push(name);
    this.clearTyped(name);
  }

  // ---- waiting for another task

  // The tasks that each one holds up, once for a list too.
  holdsUp(id) {
    return this.keep("holds up", [this.spaces], () => {
      const out = new Map();
      for (const [who, { task }] of this.index()) for (const other of task.blocked_by ?? []) out.set(other, [...(out.get(other) ?? []), who]);
      return out;
    }).get(id) ?? [];
  }

  // What to call a task in a few words.
  called(id) {
    const task = this.index().get(id)?.task;
    return task?.ask ? `#${task.ask.num}` : task ? `“${cut(task.title, 32)}”` : id;
  }

  // The menu of `w`. Those it waits for already come first, so they can be
  // unticked, whatever has become of them.
  waitMenu(cx, id) {
    const all = this.index();
    const at = all.get(this.real(id));
    const had = (at.task.waits_for ?? []).filter((other) => all.has(other));
    const near = new Set(project(this.spaces, at.space).map((s) => s.id));
    const could = couldWait(all, this.real(id), near).filter(({ task }) => !had.includes(task.id));
    this.pickFor(cx, "waits", id, had, { home: at.home, choices: [...had.map((other) => all.get(other)), ...could] });
  }

  waitItems() {
    const { choices, now, home: here, typed } = this.picking;
    const found = taskChoices(choices, typed);
    const more = found.length - MANY;
    return [
      ...found.slice(0, MANY).map(({ task, home }) => ({
        name: task.id, label: cut(task.title, 34), on: now.includes(task.id), stay: true, run: () => this.toggleWait(task.id),
        about: isDone(task) ? "finished" : home !== here ? home.name : task.ask ? `#${task.ask.num}` : null,
      })),
      ...(more > 0 ? [{ label: `${more} more: type to find them`, stay: true }] : []),
    ];
  }

  toggleWait(id) {
    const { picking } = this;
    picking.now = picking.now.includes(id) ? picking.now.filter((x) => x !== id) : [...picking.now, id];
    this.menu.items = this.waitItems();
  }

  // ---- the menus of `t` and `w`

  // At the row or on the page, with a field to find what there is. What is
  // ticked is saved when it closes, as one change.
  pickFor(cx, kind, id, had, more) {
    this.menu = null;
    this.picked(cx); // one that was open
    const at = this.place.open ? "page" : "row";
    const field = kind === "labels" ? this.tags : this.seek;
    this.picking = { kind, id: this.real(id), at, field, had, now: [...had], typed: "", ...more };
    this.menu = { by: kind, picking: this.picking, at: 0, items: [] };
    this.menu.items = this.pickItems();
    if (at === "row") this.target = this.picking.id;
    field.set_value("");
    field.focus();
  }

  pickItems() { return this.picking.kind === "labels" ? this.labelItems() : this.waitItems(); }

  typedPick(cx, text) {
    if (text === this.picking.typed) return; // or what is highlighted would jump back
    this.picking.typed = text;
    this.menu.items = this.pickItems();
    this.menu.at = 0;
    cx.notify();
  }

  // The field is emptied for the next one, and `name` stays highlighted.
  clearTyped(name) {
    this.picking.typed = "";
    this.picking.field.set_value("");
    this.menu.items = this.pickItems();
    this.menu.at = Math.max(0, this.menu.items.findIndex((item) => item.name && sameLabel(item.name, name)));
  }

  enterPick(cx) {
    const item = this.menu?.picking && this.menu.items[this.menu.at];
    if (!item?.run) return;
    item.run(cx);
    if (this.picking.typed) this.clearTyped(item.name);
    this.pickScroll.scroll_to_item(this.menu.at);
    cx.notify();
  }

  // The keys of these menus. All others are typed into the field, and Enter is
  // told by the field itself.
  pickKey(k, cx) {
    const { items } = this.menu;
    const move = { down: 1, up: -1 }[k];
    if (move) {
      this.menu.at = (this.menu.at + move + items.length) % Math.max(1, items.length);
      this.pickScroll.scroll_to_item(this.menu.at + items.slice(0, this.menu.at + 1).filter((item) => item.gap).length);
      return true;
    }
    if (k !== "escape") return false;
    this.closePick(cx);
    return true;
  }

  closePick(cx) {
    this.menu = null;
    this.list.focus();
    this.picked(cx);
  }

  // Saves what was ticked in a menu that has closed. All sorts of things close
  // one, so every draw asks.
  picked(cx) {
    const picking = this.picking;
    if (!picking || this.menu?.picking === picking) return;
    this.picking = null;
    const { kind, id, had, now, field } = picking;
    if (this.writing === field) this.list.focus(); // gone with the menu
    const has = kind === "labels" ? hasLabel : (all, x) => all.includes(x);
    const off = had.filter((x) => !has(now, x));
    const on = now.filter((x) => !has(had, x));
    if (off.length || on.length) this.act(cx, () => [kind === "labels" ? "label" : "wait-for", id, ...off.map((x) => `--remove=${x}`), "--", ...on], { id });
  }

  // A press on a label shows only what has it. The same again shows all.
  only(cx, name) {
    const shown = this.finding && sameLabel(this.query.value().trim(), `#${name}`);
    this.menu = null;
    this.commit(cx, false);
    this.leaveText(cx);
    const before = this.rows();
    this.place.open = null;
    this.finding = !shown;
    this.query.set_value(shown ? "" : `#${name}`);
    this.keepSelection(before);
    this.target = this.place.task;
    this.list.focus();
  }

  // ---- the keyboard

  key(e, cx) {
    const k = norm(e.keystroke);
    if (!this.handle(k, e, cx)) return;
    cx.stop_propagation();
    cx.notify();
  }

  // Says whether the key was used.
  handle(k, e, cx) {
    if (this.drag?.on) { if (k === "escape") this.drag = null; return k === "escape"; }
    if (this.textShown() && !this.menu) return this.textKey(k, cx);
    if (this.edit) {
      // A text may be long, so Escape never drops it: it goes back to the title.
      // Where that is out of reach, it is done.
      if (this.edit.on === "text") {
        if (this.edit.whole && k === "cmd-enter") { this.wholeSubmit(cx); return true; }
        if (k !== "escape") return false;
        if (this.edit.whole) { this.commit(cx, false); this.list.focus(); } else this.turnTo(cx, "title");
        return true;
      }
      if (k === "escape") { this.edit = null; this.list.focus(); return true; }
      if (k === "shift-tab") { this.shift(cx, "unnest"); return true; }
      return false;
    }
    if (this.noting) { // ⌘↩ comes from the field
      if (k === "escape") this.endNote(cx, true);
      return k === "escape";
    }
    if (this.menu?.picking) return this.pickKey(k, cx);
    if (this.menu) {
      const { items } = this.menu;
      const move = { down: 1, j: 1, up: -1, k: -1 }[k];
      if (move) this.menu.at = (this.menu.at + move + items.length) % items.length;
      else if (k === "enter" || k === "space") this.pick(cx, items[this.menu.at]);
      else if (this.menu.quick && items.some((item) => (item.chord ?? item.key) === k)) this.pick(cx, items.find((item) => (item.chord ?? item.key) === k));
      else if (k === "escape" || k === "left" || k === "?" || k === "shift-/") this.menu = null;
      while (move && items[this.menu.at].off && items.some((item) => !item.off)) this.menu.at = (this.menu.at + move + items.length) % items.length;
      return true;
    }
    if (!this.list.is_focused()) {
      if (k === "cmd-enter" && this.saying) { this.send(cx, this.saying); return true; }
      if (k === "escape") { this.unfilter(); return true; }
      if (k === "down" && !this.saying) { this.list.focus(); return true; }
      return false;
    }
    const command = this.commands(cx)[k] ?? this.commands(cx)[e.key_char];
    if (!command) return false;
    command();
    return true;
  }

  commands(cx) {
    if (this.textShown()) return this.textKeys(cx);
    if (this.place.open === HISTORY) return { ...this.historyKeys(cx), "[": () => this.travel(cx, "back"), "]": () => this.travel(cx, "forward") };
    const rows = this.spaces ? this.rows() : [];
    const i = rows.findIndex((r) => r.id === this.place.task);
    const row = rows[i];
    const { open } = this.place;
    // The keys are for what is open. With finished tasks hidden, finishing it
    // selects another one in the list.
    const id = open && !planKey(open) && this.get(open) ? open : row?.kind === "task" ? row.id : null;
    const to = (j) => rows[j] && this.select(rows[j].id);
    const onTask = (f) => () => { if (id) f(id); };
    const go = (j, by) => to(rows[j]?.only ? j + by : j);
    const down = () => go(i < 0 ? 0 : Math.min(rows.length - 1, i + 1), 1);
    const up = () => go(Math.max(0, i - 1), -1);
    const jump = (by) => () => {
      const at = nextGroup(rows, this.place.task, by);
      if (!at) return;
      this.select(at.id);
      if (by < 0) this.target = at.head; // on the way up, or its heading would be left above
    };
    const out = () => {
      if (this.place.open) return this.travel(cx, "back");
      if (row?.open && row.kids && !this.finding) return this.fold(row.id, true);
      const parent = rows.findLastIndex((r, j) => j < i && (isHead(r) ? !isHead(row) : r.depth < row?.depth));
      if (parent >= 0 && !rows[parent].only) to(parent);
    };
    const more = row?.kind === "more" && !open;
    const into = () => {
      if (!row) return;
      if (more) return this.moreDone();
      if (row.kids && !row.open) this.fold(row.id, false);
      else if (row.kids) to(i + 1);
    };
    const group = !open && (row?.kind === ASKS || row?.kind === "group") ? row.id : null;
    const add = (sub) => () => {
      const space = row?.space ?? (this.flat() ? null : this.shown()[0]?.id) ?? this.place.space;
      if (!space) return;
      if (more) return this.moreDone();
      if (group && !(group === TODO && !sub)) return this.fold(group);
      if (!id) return this.draft(cx, { space, parent: null, after: null });
      if (!sub && (this.flat() || this.up(id))) return this.draft(cx, { space: this.get(id).space, parent: null, after: null }); // what is sorted has no place below it
      this.draft(cx, sub ? { space, parent: id, after: null } : { space, parent: this.get(id).parent?.id ?? null, after: id });
    };
    const zoom = () => {
      const names = this.scopes();
      this.go(cx, { scope: names[(names.indexOf(this.place.scope) + 1) % names.length] });
    };
    const leave = () => {
      if (this.place.open) return this.travel(cx, "back");
      if (this.pane(READER)) return this.shut();
      if (this.finding) return this.unfilter();
      this.leave();
    };
    const read = () => (this.place.open ? this.travel(cx, "back") : this.pane(READER) ? this.shut() : row && this.show(cx, row.id));
    const onAsk = (f) => onTask((id) => {
      if (!isAsked(this.get(id).task)) return;
      if (!this.asking()) this.show(cx, id);
      f(id);
    });
    const keys = {
      ...Object.fromEntries([...Array(9).keys()].map((i) => [String(i + 1), onAsk((id) => this.choose(cx, id, i))])),
      0: onAsk((id) => this.tickOnly(cx, id, () => false)),
      "cmd-enter": onAsk((id) => this.send(cx, id)), n: () => this.nextAsk(cx), u: () => this.nextNew(cx), "shift-u": () => this.allSeen(cx),
      down, j: down, up, k: up, left: out, h: out, right: into, l: into,
      "{": jump(-1), "}": jump(1),
      home: () => to(0), end: () => go(rows.length - 1, -1),
      enter: add(false), "shift-enter": add(true),
      space: onTask((id) => this.finish(cx, id)), s: onTask((id) => this.startStop(cx, id)), "shift-s": onTask((id) => this.statusMenu(id)), e: onTask((id) => (open ? this.compose(cx, id) : this.rename(cx, id))),
      tab: onTask((id) => this.move(cx, id, "nest")), "shift-tab": onTask((id) => this.move(cx, id, "unnest")),
      "alt-up": onTask((id) => this.move(cx, id, "up")), "alt-down": onTask((id) => this.move(cx, id, "down")),
      m: onTask((id) => this.moveTo(id)), a: onTask((id) => this.assign(id, cx)), p: onTask((id) => this.importance(cx, id)), t: onTask((id) => this.tag(cx, id)), w: onTask((id) => this.waitMenu(cx, id)),
      o: () => (id ? read() : more ? this.moreDone() : group ? this.fold(group) : row && this.go(cx, { scope: "space", space: row.space })),
      v: () => { if (!open) this.arrange(cx, { byStatus: !this.byStatus }); }, "shift-v": () => { if (!open) this.viewMenu(); },
      c: onTask((id) => this.look(id)), x: () => this.unmark(cx),
      backspace: onTask((id) => this.remove(cx, id)), delete: onTask((id) => this.remove(cx, id)),
      "cmd-z": () => this.step(cx, "undo"), "cmd-shift-z": () => this.step(cx, "redo"), "alt-cmd-z": () => this.step(cx, "undo", true),
      ".": zoom, "[": () => this.travel(cx, "back"), "]": () => this.travel(cx, "forward"),
      "alt-left": () => this.travel(cx, "back"), "alt-right": () => this.travel(cx, "forward"),
      "/": () => this.filter(), d: () => this.toggleDone(), z: () => this.toggleHistory(cx), "shift-e": () => this.editText(cx),
      "?": () => (this.menu = { title: "Keys", at: 0, keys: true, items: (this.place.scope === "plan" ? PLAN_KEYS : KEYS).map(([label, key]) => ({ label, key })) }),
      escape: leave,
    };
    if (this.place.scope !== "plan") return { ...keys, ...this.checkKeys(cx) };
    return {
      ...keys, ...Object.fromEntries(EDITS.map((k) => [k, () => this.readOnly(cx)])),
      o: read, enter: () => (row?.kind === "head" && !this.place.open ? this.fold(row.id) : read()),
      m: () => row && this.adopt(cx, row.id), d: () => this.toggleDone(true), v: () => {},
    };
  }

  filter() {
    this.finding = true;
    this.place.open = null;
    this.query.focus();
  }

  unfilter() {
    this.finding = false;
    this.query.set_value("");
    this.list.focus();
  }

  toggleDone(plan = false) {
    const before = plan ? this.rows() : [];
    const name = plan ? "planDone" : "hideDone";
    this[name] = !this[name];
    localStorage.setItem(name, JSON.stringify(this[name]));
    this.keepSelection(before);
    if (plan) this.target = this.place.task; // hundreds of rows may have come before it
  }

  // ---- dragging

  press(e, cx, row) {
    this.list.focus();
    this.menu = null;
    this.see(cx, row.id);
    if (e.click_count === 2) return this.rename(cx, row.id);
    this.place.task = row.id;
    const x = (e.local_position?.x ?? 0) / this.zoom();
    this.drag = { id: row.id, asks: row.asks || (this.flat() && isAsked(row.task)), x: e.position.x, y: e.position.y, grab: x - gutter(row.depth) };
    this.refer(cx, row.id);
    cx.notify();
  }

  zoom() { return settings().zoom || 1; }

  // The list tells where the pointer is, and the row under it which row that is.
  dragTo(e, cx) {
    const d = this.drag;
    if (!d) return;
    if (e.pressed_button !== "left") { this.drag = null; return cx.notify(); } // let go where nobody saw it
    const zoom = this.zoom();
    if (!d.on) {
      if (Math.hypot(e.position.x - d.x, e.position.y - d.y) < 5 * zoom) return;
      d.on = true;
      d.fixed = d.asks || this.filtering(); // it can only go to a chat
      d.moving = new Set();
      const walk = (t) => { d.moving.add(t.id); t.kids.forEach(walk); };
      walk(this.get(d.id).task);
      this.scrolling(cx, d);
    }
    const { bounds: b, position: p } = e;
    d.at = { x: (p.x - b.x) / zoom, y: (p.y - b.y) / zoom, width: b.width / zoom, height: b.height / zoom };
    d.out = p.x < b.x - 12 || p.x > b.x + b.width + 12 || p.y < b.y - 12 || p.y > b.y + b.height + 12;
    if (d.out) d.over = d.to = null;
    cx.notify();
  }

  dragOver(e, cx, id) {
    const d = this.drag;
    if (!d?.on || d.fixed) return;
    const x = e.local_position.x / this.zoom();
    this.aim(cx, { id, part: e.local_position.y / e.bounds.height, want: Math.round((x - d.grab - LEAD) / STEP) });
  }

  aim(cx, over) {
    const d = this.drag;
    d.over = over;
    const rows = this.rows();
    const at = rows.findIndex((r) => r.id === over.id);
    if (this.flat()) { // to another group, and so to another status
      const group = rows[at]?.group;
      const { task } = this.get(d.id);
      d.to = INTO[group] && group !== groupOf(task) && INTO[group] !== task.status ? { mode: "group", group } : null;
      return cx.notify();
    }
    const last = at < 0;
    const to = landing(rows, last ? rows.length - 1 : at, last ? 0.99 : over.part, over.want, d.moving, this.place.space);
    const from = this.get(d.id).space;
    d.to = to && (to.space === from || !this.closed().has(to.space)) ? to : null;
    // Resting on something folded opens it.
    const on = d.to && rows[d.to.mode === "into" ? d.to.row : d.to.after];
    const spring = on && !on.open && on.kids && (d.to.mode === "into" || on.kind === "space") ? on.id : null;
    if (spring !== d.spring) {
      d.spring = spring;
      if (spring) cx.timer.after(550, (cx) => {
        if (this.drag !== d || d.spring !== spring) return;
        this.unfold(spring);
        d.spring = null;
        cx.notify();
      });
    }
    cx.notify();
  }

  // Near the top or bottom edge, the list goes on by itself.
  scrolling(cx, d) {
    const timer = cx.timer.every(90, (cx) => {
      if (this.drag !== d) return timer.cancel();
      const by = !d.at || !d.over ? 0 : d.at.y < 30 ? -1 : d.at.y > d.at.height - 30 ? 1 : 0;
      if (!by) return;
      const rows = this.rows();
      const next = rows.findIndex((r) => r.id === d.over.id) + by;
      if (!rows[next]) return;
      this.target = rows[next].id;
      this.aim(cx, { ...d.over, id: rows[next].id, part: by > 0 ? 0.99 : 0.01 });
    });
  }

  drop(cx) {
    const d = this.drag;
    this.drag = null;
    if (!d?.on) return;
    if (d.out) this.toChat(cx);
    else if (d.fixed && !this.filtered(cx)) this.flat() ? this.tell(cx, "A question leaves its group when you answer it") : this.sorted(cx);
    const { to, id } = d;
    if (to?.mode === "group") this.setStatus(cx, id, INTO[to.group]);
    else if (to) {
      if (to.parent) this.unfold(to.parent);
      this.unfold(to.space);
      this.act(cx, () => moveArgs(this.spaces, this.real(id), to, this.away()), { id, done: () => this.reveal(id) });
    }
    cx.notify();
  }

  // ---- mentioning a task in a chat

  // Only Herdr knows which terminal the pointer is on, and all it can drop there
  // is paths. It types them without Enter and doesn't ask whether they exist, so
  // the tag goes as one. To another machine it copies the file, so there it has to
  // be one: it says which task it is, and an agent there can read it.
  mention(id) {
    const { file, title } = this.get(id)?.task ?? {};
    if (!file) return null;
    if (!this.far) return [mentioned(id, title)];
    return [FAR ? copyAt(`tasks/${file}`) : `${folder()}/herdbook/tasks/${file}`];
  }
  // Which computer's path that is, as Herdr calls it.
  from() { return FAR && !this.far ? { on: FAR } : undefined; }

  // Before anything is dropped, the pointer is on it and then it is pressed.
  reach() {
    const elsewhere = (terminal) => { const at = there(terminal); return at === null || at.includes("/"); };
    this.far = panes().some((p) => p.tab === this.tab() && p.terminal && elsewhere(p.terminal));
  }

  // Writes the file as the task is now.
  refer(cx, id) {
    this.reach();
    cx.notify();
    if (!this.far || !this.mention(id)) return;
    cx.spawn(async (cx) => {
      try { await bring((await this.call(cx, ["refer", id])).name, true); } catch (e) {
        this.tell(cx, `It can't be mentioned in a chat: ${e.message}`, { bad: true });
        cx.notify();
      }
    });
  }

  // What you type next is for the chat it was dropped on. In the list, it would
  // change your tasks.
  toChat(cx) {
    cx.timer.after(50, () => { if (this.list.is_focused() && this.terminal) run("pane.focus", { terminal: this.terminal }); });
  }

  // ---- pieces

  glyph(name, size, color) { return icon(name, size, color); } // for what is drawn elsewhere
  warning(t) { return amber(t); }

  iconButton(id, name, label, t, onClick, { off, on } = {}) {
    return Button.new(id).size(26).flex().flex_none().items_center().justify_center().rounded(6).accessibility_label(label).tooltip(label).disabled(Boolean(off))
      .when(Boolean(on), (el) => el.bg(t.selected))
      .when(!off, (el) => el.cursor_pointer().hover((s) => s.bg(t.hover)).on_click((_e, cx) => { cx.stop_propagation(); this.menu = null; onClick(cx); cx.notify(); }))
      .child(icon(name, 14, off ? t.border : on ? t.foreground : t.muted));
  }

  // Stands in for text that is on its way, in the place and size it will have.
  bar(width, t, height = 9) {
    return div().w(width).max_w("100%").h(height).flex_none().rounded(4).bg(fade(t.foreground, "26")).loop("opacity", { from: 0.35, to: 1, period: 1600 });
  }

  // A count on a surface of its own. null: it is on its way.
  pill(n, t) {
    if (n === null) return this.bar(20, t, 16).rounded(8);
    return div().flex_none().h(16).min_w(16).px(5).flex().items_center().justify_center().rounded(8).bg(fade(t.foreground, "1f")).text_size(10.5).text_color(t.foreground).child(String(n));
  }

  link(id, label, t, onClick) {
    return div().id(id).flex_none().cursor_pointer().font_semibold().text_color(t.foreground).hover((s) => s.opacity(0.75)).on_mouse_down("left", stop)
      .on_click((_e, cx) => { onClick(cx); cx.notify(); }).child(label);
  }

  color(space) {
    const c = shared("space.colors")?.[here(space?.herdr)];
    return !c ? null : c.startsWith("#") ? c : COLORS[c] ?? null;
  }

  // Who it is assigned to, in the color of the agent's space.
  who(who, t) {
    const space = spaceIn(who);
    const color = who === "you" ? t.muted : this.color(this.spaces.find((s) => s.name === space)) ?? t.muted;
    return div().id("who").size(16).flex_none().flex().items_center().justify_center().rounded(8).border_1().border_color(color).text_size(9.5).font_semibold().text_color(t.foreground)
      .tooltip(who === "you" ? "You" : who).child(initial(who));
  }

  // The field keeps 10 px free on its right. Without them a title would wrap
  // elsewhere as soon as it is edited.
  input() {
    return div().min_w(0).mr(-10).child(Textarea.new(this.field).w_full().text_size(13).line_height("18px"));
  }

  // A title being typed, and below it the text. Only one of them has a field:
  // the other says what it is so far, and a click goes there. `line`: what is
  // below the title instead, if the text can't be written here. `facts`: those
  // that aren't beside the title. A number stays in front of the field.
  fields(t, { task = null, side = [], line = () => [], facts = [] } = {}) {
    const { on, text } = this.edit;
    const here = on === "text";
    const title = this.field.value();
    const first = gist({ body: this.notes.value() });
    const to = (on) => (_e, cx) => { cx.stop_propagation(); this.turnTo(cx, on); };
    const field = () => v_flex().child(this.input());
    return this.says(here ? div().id("to-title").cursor_text().text_color(title ? t.foreground : t.muted).on_mouse_down("left", to("title")).child(title || "What needs doing?") : task?.ask ? h_flex().items_start().child(div().w(numberWidth(task)).flex_none().pt(1.5).child(this.number(task, t))).child(field().flex_1().min_w(0)) : field(), side,
      text === null ? line() : [h_flex().id("to-text").w_full().min_w(0).gap(5).items_start().text_size(11.5).line_height("17px").text_color(t.muted).cursor_text().on_mouse_down("left", to("text"))
        .child(div().h(17).flex_none().flex().items_center().child(icon("text", 11, t.muted)))
        .child(here ? div().flex_1().min_w(0).text_color(t.foreground).child(Textarea.new(this.notes).token((one) => this.chip(one, t)).w_full().text_size(11.5).line_height("17px")) : div().flex_1().min_w(0).truncate().child(first || "Add a description"))
        .when(here, (el) => el.child(this.clip(this.edit.id ?? "draft", this.notes, t)))
        .child(div().flex_none().child(here ? "⌘↩" : "⇧↩")).children(facts)]);
  }

  checkbox(task, t, { busy, fresh } = {}) {
    if (busy) return icon("spinner", 14, t.muted).spin(900);
    if (isAsked(task)) {
      const box = div().size(14).flex_none().flex().items_center().justify_center().rounded(4).border_1().border_color(amber(t));
      return assumed(task) ? box.border_dashed().child(icon("check", 10, amber(t))) : box.bg(fade(amber(t), "26")).text_size(10.5).line_height("12px").font_bold().text_color(amber(t)).child("?");
    }
    const { status } = task;
    const box = (border) => div().size(14).flex_none().relative().overflow_hidden().flex().items_center().justify_center().rounded(4).border_1().border_color(border);
    if (status === "doing") return box(t.working).child(div().absolute().left(0).right(0).bottom(0).h(6).bg(t.working));
    if (status === "waiting") return box(amber(t)).bg(fade(amber(t), "26")).child(div().size(5).rounded(2.5).bg(amber(t)));
    if (status === "landed") return box(t.ansi2).child(icon("check", 10, t.ansi2));
    if (status === "parked") return box(t.dim).child(icon("pause", 8, t.muted));
    if (isDone(task)) return box(t.border).bg(t.selected).child(icon(status === "dropped" ? "close" : "check", 10, t.muted));
    return box(fresh ? blue(t) : t.dim);
  }

  // ---- header, tabs and the strip at the bottom

  // The plan's only where there is one, or may be one: it is on its way.
  scopes() {
    if (this.foreign && this.place.scope === "all") return ["all"]; // this space has none
    const groups = this.plan()?.groups;
    return ["space", ...(this.members().length > 1 ? ["project"] : []), "all", ...(groups || (groups === undefined && this.place.scope === "plan") ? ["plan"] : [])];
  }

  // Where a task is: its project, always first and wherever it was opened, its
  // space if that is another one, and the tasks it is in.
  path(id) {
    const plan = Boolean(planKey(id));
    const found = plan ? { space: this.place.space } : this.get(id);
    const [top] = project(this.spaces, found.space);
    const own = this.spaces.find((s) => s.id === found.space);
    const back = (cx) => this.closeText(cx);
    const above = [];
    for (let { parent } = found; parent; parent = this.get(parent.id).parent) above.unshift(parent);
    return {
      spaces: [
        { label: top.name, project: top, go: plan ? back : (cx) => this.toList(cx, "project", id) },
        ...(plan ? [{ label: "Plan", go: back }] : own === top ? [] : [{ label: own.name, go: (cx) => this.toList(cx, "space", id) }]),
      ],
      tasks: above.map((task) => ({ label: task.title, go: (cx) => this.enter(cx, task.id) })),
    };
  }
  enter(cx, id) { this.see(cx, id); this.go(cx, { open: id, task: id }); }
  closeText(cx) { this.go(cx, {}); }

  // The list of a task's project or space, with that task selected.
  toList(cx, scope, id) {
    const { space } = this.get(id);
    const family = project(this.spaces, space);
    const whole = scope === "project" && family.length > 1;
    // The tab beside it goes on showing the space you are in, if it is one of these.
    this.go(cx, { scope: whole ? "project" : "space", space: whole && family.some((s) => s.id === this.place.space) ? this.place.space : space, task: id });
    this.target = id;
  }

  crumb({ label, project, go }, t, id) {
    return Button.new(id).h(24).px(4).gap(7).min_w(0).flex().items_center().rounded(5).cursor_pointer().text_color(project ? t.foreground : t.muted).accessibility_label(label).tooltip(label)
      .hover((s) => s.bg(t.hover).text_color(t.foreground)).on_click((_e, cx) => { go(cx); cx.notify(); })
      .when(Boolean(project), (el) => el.font_semibold().child(div().size(9).flex_none().rounded(2.5).bg(this.color(project) ?? t.dim)))
      .child(div().min_w(0).truncate().child(label));
  }

  // What is open. Its title is the last part of the path, and has lines of its
  // own, so all of it shows, also while the text below it scrolls.
  heading(id, t, ...buttons) {
    if (id === HISTORY) return this.historyHead(t, ...buttons);
    const { spaces, tasks } = this.path(id);
    // Project and space are always there, and of the tasks the nearest one, or
    // none where there is no room for it. The dots lead to the last one left out.
    const near = tasks.length && this.width / this.zoom() - buttons.length * 30 >= NARROW ? [tasks.at(-1)] : [];
    const far = tasks.slice(0, tasks.length - near.length);
    const hidden = far.map((part) => part.label).join(" / ");
    const slash = () => div().flex_none().text_color(t.dim).child("/");
    const { title } = planKey(id) ? this.row(id).item : this.get(id).task;
    const file = this.mention(id);
    return v_flex().flex_none().pb(11).border_b(1).border_color(t.border)
      .child(h_flex().h(42).flex_none().pl(12).pr(8).gap(2).items_center()
        .child(h_flex().flex_1().min_w(0).items_center().text_size(12.5).children([
          ...spaces.map((part, i) => this.crumb(part, t, i ? "in-space" : "in-project")),
          ...(far.length ? [this.crumb({ ...far.at(-1), label: "…" }, t, "between").flex_none().accessibility_label(hidden).tooltip(hidden)] : []),
          ...near.map((part) => this.crumb(part, t, "in-task").min_w(56).flex_shrink(8)), // it gives way first
        ].flatMap((el, i) => (i ? [slash(), el] : [el]))))
        .children(buttons))
      .child(div().id("title").max_h(168).overflow_y_scrollbar().px(16).text_size(15).line_height("21px").font_semibold().child(title)
        .when(Boolean(file), (el) => el.cursor_grab().tooltip("Drag it into a chat to mention it").drag_paths(file, this.from())
          .on_mouse_down("left", (_e, cx) => { this.held = true; this.refer(cx, id); })
          .on_window_mouse_up("left", ({ position: { x }, bounds: b }, cx) => {
            if (this.held && b && (x < b.x || x > b.x + b.width)) this.toChat(cx);
            this.held = false;
          })));
  }

  header(t) {
    if (this.textShown()) return this.textHead(t);
    const { scope, open, space } = this.place;
    const here = this.spaces?.find((s) => s.id === space);
    const top = this.members()[0];
    const name = scope === "all" ? "All tasks" : scope === "project" || scope === "plan" ? top?.name : here?.name;
    const up = scope === "space" && top && top !== here ? [top.name, (cx) => this.go(cx, { scope: "project" })] : null;
    const buttons = [
      this.iconButton("back", "back", "Back", t, (cx) => this.travel(cx, "back"), { off: !this.trail.past.length }),
      this.iconButton("forward", "forward", "Forward", t, (cx) => this.travel(cx, "forward"), { off: !this.trail.future.length }),
      this.iconButton("filter", "search", "Filter", t, () => (this.finding ? this.unfilter() : this.filter()), { on: this.finding }),
    ];
    if (open === HISTORY) return this.historyHead(t, this.iconButton("close", "close", "Close", t, (cx) => this.closeHistory(cx)));
    if (open && this.there(open)) return this.heading(open, t, ...buttons);
    buttons.splice(2, 0, this.viewButton(t));
    buttons.push(this.iconButton("clock", "history", "History", t, (cx) => this.toggleHistory(cx), { on: Boolean(this.hist.pane) }));
    return h_flex().h(42).flex_none().px(8).gap(2).items_center().text_size(14)
      .child(h_flex().flex_1().min_w(0).pl(up ? 4 : 8).items_center()
        .children(!this.spaces && !this.nothing() ? [this.bar(120, t, 11)] : [
          ...(up ? [this.crumb({ label: up[0], go: up[1] }, t, "up"), div().flex_none().text_color(t.muted).child("/")] : []),
          div().min_w(0).pl(up ? 4 : 0).truncate().font_semibold().child(name ?? "Tasks"),
          ...(scope === "space" && this.closed().has(space) ? [div().flex_none().pl(7).text_size(11.5).text_color(t.muted).child("closed")] : []),
        ]))
      .children(this.newPill(t))
      .children(buttons);
  }

  tabs(t) {
    const all = this.spaces;
    const counts = this.counts();
    const scopes = this.scopes();
    const tight = scopes.length > 3 && this.width / this.zoom() < NARROW;
    return h_flex().h(38).flex_none().px(tight ? 4 : 8).gap(tight ? 0 : 2).items_center().overflow_hidden().border_b(1).border_color(t.border).children(scopes.map((scope) => {
      const on = this.place.scope === scope;
      return Button.new(`scope-${scope}`).h(26).pl(tight ? 7 : 9).pr(tight ? 3 : 6).gap(tight ? 4 : 6).flex().flex_none().items_center().rounded(6).cursor_pointer().text_size(12).font_medium()
        .bg(on ? t.selected : t.background).text_color(on ? t.foreground : t.muted).hover((s) => s.bg(t.hover))
        .on_click((_e, cx) => { if (!on || this.place.open) this.go(cx, { scope }); this.list.focus(); })
        .child(tight && scope === "space" ? "Space" : SCOPES[scope]).when(!this.nothing(), (el) => el.child(this.pill(counts[scope], t)));
    }));
  }

  foot(t) {
    const strip = (...children) => h_flex().h(28).flex_none().px(12).gap(12).items_center().border_t(1).border_color(t.border).text_size(11.5).text_color(t.muted).overflow_hidden().children(children);
    const { note, drag } = this;
    if (drag?.on) return strip(div().flex_1().min_w(0).truncate().child(drag.fixed ? "Drop it on a chat to mention it" : `${this.flat() ? "Drop it on a group to change its status" : "Drop it here to move it"}, or on a chat to mention it`));
    if (this.coming?.slow) return strip(icon("spinner", 12, t.muted).spin(900), attaching(this.coming));
    if (this.slow && !this.isAway()) return strip(icon("spinner", 12, t.muted).spin(900), this.acting.size ? "Saving" : "Loading");
    if (note) {
      const { n } = this.streak;
      return strip(
        div().flex_1().min_w(0).truncate().text_color(note.bad ? t.blocked : t.foreground).child(note.text),
        ...(note.undo && n >= 4 ? [this.link("undo-all", `Undo all ${n}`, t, (cx) => this.step(cx, "undo", true))] : []),
        ...(note.undo ? [this.link("undo", "Undo", t, (cx) => this.step(cx, "undo"))] : []),
        ...(note.redo ? [this.link("redo", "Redo", t, (cx) => this.step(cx, "redo"))] : []),
        ...(note.unsee ? [this.link("unsee", "Undo", t, (cx) => this.unsee(cx, note.unsee))] : []),
      );
    }
    const hint = (key, label) => h_flex().flex_none().gap(4).child(div().text_color(t.foreground).child(key)).child(label);
    if (this.textShown()) return strip(hint("⌘↩", "save"), hint("esc", "keep as a draft"), hint("⇥", "nest"));
    if (this.noting) return strip(hint("⌘↩ or esc", "save the note"));
    if (this.edit?.whole) return this.edit.refused ? strip(hint("⌘↩", "save"), hint("esc", "keep as a draft")) : strip(hint("⌘↩ or esc", "save"));
    if (this.edit) return strip(hint("↩", this.edit.id ? "save" : "next"), ...(this.flat() ? [] : [hint("⇥", "nest")]), hint("esc", "cancel"));
    if (this.place.open === HISTORY && this.list.is_focused()) return strip(hint("↩", "what to do"), hint("esc", "close"), hint("?", "keys"));
    if (this.menu?.picking) return strip(hint("↩", "tick"), hint("↑↓", "move"), hint("esc", "save and close"));
    const marked = this.place.open ? [] : this.marked();
    if (marked.length) return strip(...this.highlighted(marked, t));
    const unsaved = this.draftStrip(t);
    if (unsaved) return strip(...unsaved);
    if (this.list.is_focused() && this.atCheck() !== null) return strip(hint("space", "tick"), hint("↩", "note"), hint("↑↓", "move"), hint("←", "leave"));
    if (this.list.is_focused() && this.place.scope === "plan") return strip(hint("m", "make it a task"), hint("o", "read"), hint("d", this.planDone ? "hide finished" : "finished too"), hint("?", "keys"));
    if (this.list.is_focused() && this.flat()) return strip(hint("↩", "new"), hint("space", "done"), hint("s", "in progress"), ...(this.place.open ? [] : [hint("v", "outline")]), hint("?", "keys"));
    if (this.list.is_focused()) return strip(hint("↩", "new"), hint("space", "done"), hint("⇥", "nest"), hint("⌥↑↓", "move"), hint("?", "keys"));
    const key = keys().find((k) => String(k.action).includes("herdbook-toggle"))?.keys;
    return strip(key ? hint(String(key).replace("cmd-", "⌘").replace("shift-", "⇧").replace("ctrl-", "⌃").replace("alt-", "⌥").toUpperCase(), "to type here") : this.spaces && this.rows().length ? `Click a ${this.place.scope === "plan" ? "row" : "task"} to use the keyboard` : "");
  }

  // ---- rows

  // The rows to draw: those in view, and some on either side.
  view(rows, extra, offset = this.scroll.offset().y) {
    const heights = rows.map((r) => this.heights.get(r.id) ?? guess(r, this.width - gutter(r.depth) - 90));
    return { heights, ...inView(heights, offset, this.scroll.viewport_size().height || 600, extra) };
  }

  scrolled(cx, by = 0) {
    const { y } = this.scroll.offset();
    if (!this.range || !this.drawn || (!by && y === this.seen)) return;
    this.seen = y;
    const { from, to } = this.view(this.drawn, 100, Math.max(0, y - by));
    if (from < this.range.from || to > this.range.to) cx.notify();
  }

  // The lines that tie a task to its parent. Each stretch is drawn once. They
  // are in front of the row's surface, and an arrow has a gap in its line.
  lines(row, t) {
    const line = (x) => div().absolute().left(x).w(1).bg(t.border);
    const out = [];
    for (let k = 1; k < row.depth; k++) if (row.through[k]) out.push(line(center(k - 1)).top(0).bottom(0));
    if (row.depth) {
      const x = center(row.depth - 1);
      if (row.kids) out.push(line(x).top(0).h(8), ...(row.last ? [] : [line(x).top(23).bottom(0)]));
      else if (!row.last) out.push(line(x).top(0).bottom(0), div().absolute().left(x).top(15).w(STEP - BOX / 2 - 4).h(1).bg(t.border));
      else out.push(div().absolute().left(x).top(0).w(STEP - BOX / 2 - 4).h(16).border_l(1).border_b(1).border_color(t.border).rounded_bl(6));
    }
    if (row.kids && row.open) out.push(line(center(row.depth)).top(24).bottom(0));
    if (this.inPane(row)) out.push(div().absolute().left(EDGE).top(0).bottom(0).w(3).bg(t.accent));
    return out;
  }

  // The one that is open in the pane has a bar as its left edge, as the pane has.
  // So its corners aren't rounded there.
  inPane(row) { return Boolean(row.task || row.item) && !isHead(row) && row.id === this.place.task && this.beside() && !this.hist.pane; }

  arrow(row, t) {
    return div().id(`fold-${row.id}`).absolute().top(8).left(center(row.depth - 1) - 7).size(14).flex().items_center().justify_center().cursor_pointer().on_mouse_down("left", stop)
      .on_click((e, cx) => {
        if (e.modifiers.alt && row.kind === "task") this.foldAll(row.id);
        else this.fold(row.id);
        this.keepSelection();
        cx.notify();
      })
      .child(icon(row.open ? "chevron-down" : "chevron-right", 11, t.dim));
  }

  // Where a dragged task will land: a line below this row, as deep as it will be.
  mark(to, t, top) {
    return div().absolute().left(gutter(to.depth)).right(EDGE).h(2).rounded(1).bg(t.accent).when(Boolean(top), (el) => el.top(0)).when(!top, (el) => el.bottom(-1))
      .child(div().absolute().left(-5).top(-3).size(8).rounded(4).border_2().border_color(t.accent).bg(t.background));
  }

  // A row is as wide as the panel however deep it is, so what is selected has
  // its arrow in it, and all of them start and end at the same place.
  outer(id, ...parts) { return h_flex().id(id).relative().w_full().flex_none().items_start().px(EDGE).children(parts); }

  surface(row, t) {
    const on = this.place.task === row.id && !this.edit?.draft;
    const keyboard = on && (this.list.is_focused() || this.edit?.id === row.id);
    const { to } = this.drag ?? {};
    const into = (to?.mode === "into" && to.parent === row.id) || (to?.mode === "group" && to.group === row.id);
    return h_flex().id(`row-${row.id}`).relative().flex_1().min_w(0).min_h(30).items_start().pl(gutter(row.depth) - EDGE - 1).pr(6).gap(GAP).rounded(8).when(this.inPane(row), (el) => el.rounded_l(0)).border_1()
      .border_color(into ? t.accent : keyboard ? fade(t.accent, "99") : fade(t.accent, "00"))
      .bg(into ? fade(t.accent, "44") : keyboard ? fade(t.accent, "2e") : on ? t.selected : fade(t.hover, "00"))
      .when(!on && !this.drag?.on && !this.menu, (el) => el.hover((s) => s.bg(t.hover))).on_hover((over, cx) => this.hovered(over, cx, row.id));
  }

  // What a row says: its title, with the row's buttons and facts beside it up to
  // the right edge, and whatever is below that, in the whole width.
  says(title, side, below = []) {
    return v_flex().flex_1().min_w(0).py(5)
      .child(h_flex().w_full().min_w(0).items_start().gap(GAP).line_height("18px").child(title.flex_1().min_w(0)).when(side.length > 0, (el) => el.child(h_flex().h(18).flex_none().gap(6).items_center().children(side))))
      .children(below);
  }

  // A decision has its number in front of its title, as agents say it, and its
  // other lines start below the number. A text can't have a box in it, and how
  // wide a blank is depends on the font. So such a title is drawn word by word.
  titled(task, title, style, t) {
    if (!task?.ask) return style(div()).child(title);
    const words = title.split(" ");
    return h_flex().flex_wrap().items_start().child(this.number(task, t).my(1.5).mr(5))
      .children(words.map((word, i) => style(div()).max_w("100%").child(i < words.length - 1 ? `${word} ` : word)));
  }

  number(task, t) {
    return div().id(`number-${task.id}`).w(numberWidth(task) - 5).h(15).flex_none().flex().items_center().justify_center().rounded(4).bg(fade(t.foreground, "1c"))
      .font_family(settings().font ?? "Menlo").text_size(10.5).line_height("15px").text_color(t.muted).child(`#${task.ask.num}`);
  }

  // From where a title starts to the right edge.
  across(row) { return this.width / this.zoom() - gutter(row.depth) - BOX - GAP - EDGE - 7; }

  // The facts of a row, each with about how wide it is, are beside its title.
  // Where that is tight they go to the end of the line below, if the row gets
  // shorter by it. `lined`: that line is there anyway. This goes by the title as
  // it was saved, so nothing moves while it is written.
  spread(row, title, lined, tools, facts) {
    const wide = facts.reduce((sum, [w]) => sum + w + 6, 0);
    const room = Math.max(40, this.across(row) - tools - GAP - wide);
    const lines = (room) => Math.ceil((title.length * 7 + numberWidth(row.task)) / room); // a letter, and its share of what lines leave empty
    const under = facts.length > 0 && room < TIGHT && lines(room) > lines(room + wide) + (lined ? 0 : 1);
    return { wide: under ? wide : 0, [under ? "below" : "beside"]: facts.map(([, el]) => el) };
  }

  // Behind what a row says. It is always there, or it couldn't fade in, and it
  // takes no room and no clicks. It has the shape of the surface and its border.
  glow(row, t) {
    const { id } = row;
    const on = this.lit.has(id);
    return div().id(`glow-${id}`).absolute().top(-1).bottom(-1).left(-1).right(-1).rounded(8).when(this.inPane(row), (el) => el.rounded_l(0)).bg(fade(marker(t), isDark(t.background) ? "38" : "2b")).opacity(on ? 1 : 0).transition("opacity", on ? GLOW.in : GLOW.out);
  }

  measured(id, size) { this.heights.set(id, size.height); }

  task(row, t) {
    const { task } = row;
    const { id } = task;
    const { all, finished } = progress(task);
    const { to, on: dragging, moving } = this.drag ?? {};
    const editing = this.edit?.id === id && !this.edit.whole;
    const done = isDone(task);
    const busy = this.slow && this.acting.has(id);
    const text = [this.isKept(id) && "Not saved yet", row.where, gist(task) || this.fromPlan(row)].filter(Boolean).join("  ·  ");
    const tally = all ? `${finished}/${all}` : this.ticked(task); // the checks in its text, if it has no subtasks
    const labels = this.labelsOf(task);
    const held = !done && blocked(task);
    const hold = held ? [this.holdLine(task.blocked_by.map((other) => this.called(other)), t)] : [];
    const lined = Boolean(text || labels.length || held);
    const { wide, beside = [], below = [] } = this.spread(row, task.title, lined, TOOLS, [
      ...(task.importance !== "normal" ? [[12, icon(task.importance, 12, task.importance === "high" ? t.blocked : t.dim)]] : []),
      // Paler: what it is under has it.
      ...(row.got ? [[12, div().id(`got-${id}`).tooltip(`${row.got === "high" ? "High" : "Low"} importance, from the task above it`).opacity(0.5).child(icon(row.got, 12, row.got === "high" ? t.blocked : t.dim))]] : []),
      ...(task.assignee ? [[16, this.who(task.assignee, t)]] : []),
      ...(tally ? [[20 + Math.max(0, tally.length - 2) * 6, this.pill(tally, t)]] : []),
      ...(row.when && (this.sort !== "importance" || this.width / this.zoom() >= NARROW) ? [[22, this.when(row, t)]] : []), // last, so all of them are in one column
    ]);
    const side = [this.tools(row, this.tool(`edit-${id}`, "edit", "Edit", t, (cx) => this.rename(cx, id)),
      row.gone ? div().size(20).flex_none() : this.tool(`sub-${id}`, "plus", "New subtask", t, (cx) => this.draft(cx, { space: row.space, parent: id, after: null }))), ...beside];
    // Only where it is shown: an element has one place, and `below` may be needed for the fields.
    const line = () => !lined && !below.length ? [] : [h_flex().id(`text-${id}`).min_w(0).gap(5).items_center().overflow_hidden().cursor_pointer().text_size(11.5).line_height("17px").text_color(t.muted).hover((s) => s.text_color(t.foreground)).on_mouse_down("left", stop)
      .on_click((_e, cx) => { this.list.focus(); this.show(cx, id); }).when(Boolean(task.body), (el) => el.child(icon("text", 11, t.muted))).children(this.rowLabels(row, labels, (text ? 50 : 0) + (held ? 90 : 0) + wide, t)).children(hold).child(div().flex_1().min_w(0).truncate().child(text)).children(below)];
    return this.outer(`task-${id}`).on_size_change((size) => this.measured(id, size))
      .when(Boolean(dragging), (el) => el.on_mouse_move((e, cx) => this.dragOver(e, cx, id)))
      .on_mouse_down("left", (e, cx) => { if (!editing) this.press(e, cx, row); })
      .when(!editing && Boolean(task.file), (el) => el.drag_paths(this.mention(id), this.from())).on_drop((e, cx) => this.dropped(e, cx, id))
      .on_mouse_down("right", (_e, cx) => { cx.stop_propagation(); this.place.task = id; this.list.focus(); this.actions(id); cx.notify(); })
      .child(this.surface(row, t).when(row.gone, (el) => el.opacity(0.55)).when(Boolean(moving?.has(id)), (el) => el.opacity(0.4))
        .child(this.glow(row, t))
        .child(div().id(`tick-${id}`).w(BOX).h(28).flex_none().flex().items_center().cursor_pointer().accessibility_label(isAsked(task) ? "Answer" : done ? "Reopen" : "Finish").on_mouse_down("left", stop)
          .when(!isAsked(task) && Boolean(STATUSES[task.status][1]), (el) => el.tooltip(STATUSES[task.status].slice(0, 2).join(": ")))
          .on_click((_e, cx) => { this.place.task = id; this.list.focus(); this.finish(cx, id); cx.notify(); }).child(this.checkbox(task, t, { busy, fresh: this.fresh.has(id) })))
        .child(editing ? this.fields(t, { task, side, line, facts: below }) : this.says(this.titled(task, task.title, (el) => el.text_color(done ? t.dim : task.status === "parked" || held ? t.muted : t.foreground).when(done, (el) => el.line_through()), t), side, line())))
      .children(this.lines(row, t))
      .when(row.kids > 0, (el) => el.child(this.arrow(row, t)))
      .children(this.newMark(row, t))
      .when(this.picking?.at === "row" && this.menu?.picking === this.picking && this.picking.id === this.real(id), (el) => el.child(this.pickPopup(row, t)))
      .when(to?.mode === "line" && to.after >= 0 && this.drawn[to.after]?.id === id, (el) => el.child(this.mark(to, t)))
      .when(to?.mode === "line" && to.after < 0 && this.drawn[0]?.id === id, (el) => el.child(this.mark(to, t, true)));
  }

  // What a task made from the plan shows under its title, if it has no text of
  // its own.
  fromPlan({ id, task }) {
    if (!task.plan) return "";
    const { top, key } = this.source(id);
    const plan = this.plans.get(top);
    if (!plan?.groups) return "From the plan";
    const item = plan.index.get(key)?.item;
    return item ? [item.id, item.gist || (item.id ? "" : "From the plan")].filter(Boolean).join("  ") : "Not in the plan any more";
  }

  head(row, t, first) {
    const { item, id } = row;
    return this.outer(`head-${id}`).when(!first, (el) => el.mt(8)).on_size_change((size) => this.measured(id, size))
      .on_mouse_down("left", (e, cx) => { this.place.task = id; this.list.focus(); if (e.click_count === 2) this.fold(id); cx.notify(); })
      .on_mouse_down("right", (_e, cx) => { cx.stop_propagation(); this.place.task = id; this.list.focus(); this.planActions(id); cx.notify(); })
      .child(this.surface(row, t).items_center()
        .child(this.unmarked())
        .child(div().id(`title-${id}`).flex_1().min_w(0).truncate().font_semibold().tooltip([...item.above, item.title].join(" › ")).child(item.title))
        .child(this.pill(row.count, t)))
      .child(this.arrow(row, t));
  }

  // Round, so it doesn't pass for a checkbox: nothing here can be ticked.
  dot(item, t, { mine, busy } = {}) {
    if (busy) return icon("spinner", 14, t.muted).spin(900);
    if (item.done) return icon("check", 12, t.muted);
    const doing = mine?.task.status === "doing";
    return div().size(10).flex_none().relative().overflow_hidden().rounded(5).border_1().border_color(doing ? t.working : t.dim)
      .when(doing, (el) => el.child(div().absolute().left(0).right(0).bottom(0).h(4).bg(t.working)));
  }

  planRow(row, t) {
    const { item, id } = row;
    const mine = this.links().get(item.key);
    const waits = waitsFor(this.plan(), item);
    const { open, finished } = planCount(item.kids);
    const { wide, beside = [], below = [] } = this.spread(row, item.title, Boolean(item.id || item.labels.length || waits.length || item.gist), mine ? 0 : 20, [
      ...(item.kids.length ? [[26, this.pill(`${finished}/${open + finished}`, t)]] : []),
      ...(mine ? [[18, this.letter(`mine-${id}`, mine.space, t).mx(0).tooltip(`A task in ${mine.space.name}. Go to it`).cursor_pointer().hover((s) => s.opacity(0.75)).on_mouse_down("left", stop).on_click((_e, cx) => { cx.stop_propagation(); this.adopt(cx, id); })]] : []),
    ]);
    const side = [
      ...(mine ? [] : [this.tools(row, item.done ? div().size(20).flex_none() : this.tool(`make-${id}`, "plus", "Make it a task", t, (cx) => { this.place.task = id; this.list.focus(); this.adopt(cx, id); cx.notify(); }))]),
      ...beside,
    ];
    const facts = [
      ...(item.id ? [div().flex_none().text_color(item.done ? t.muted : t.foreground).child(item.id)] : []),
      ...this.rowLabels(row, item.labels, (item.id ? 40 : 0) + (waits.length ? 90 : 0) + wide, t),
      ...(waits.length ? [this.holdLine(waits, t)] : []),
      ...(item.gist || below.length ? [div().flex_1().min_w(0).truncate().child(item.gist)] : []),
      ...below,
    ];
    return this.outer(`plan-${id}`).on_size_change((size) => this.measured(id, size))
      .on_mouse_down("left", (e, cx) => { this.place.task = id; this.list.focus(); this.menu = null; if (e.click_count === 2) this.show(cx, id); cx.notify(); })
      .on_mouse_down("right", (_e, cx) => { cx.stop_propagation(); this.place.task = id; this.list.focus(); this.planActions(id); cx.notify(); })
      .child(this.surface(row, t)
        .child(div().id(`dot-${id}`).w(BOX).h(28).flex_none().flex().items_center().justify_center().tooltip(item.done ? "Finished in the plan" : "Open in the plan").child(this.dot(item, t, { mine, busy: this.slow && this.acting.has(id) })))
        .child(this.says(div().text_color(item.done ? t.dim : t.foreground).child(item.title), side, facts.length ? [h_flex().id(`text-${id}`).min_w(0).gap(7).items_center().overflow_hidden().cursor_pointer().text_size(11.5).line_height("17px").text_color(t.muted).hover((s) => s.text_color(t.foreground)).on_mouse_down("left", stop)
          .on_click((_e, cx) => { this.list.focus(); this.show(cx, id); }).children(facts)] : [])))
      .children(this.lines(row, t))
      .when(row.kids > 0, (el) => el.child(this.arrow(row, t)));
  }

  // On the second line of what can't start yet, a row of the plan or a task. It
  // gives way to the labels, which can't be told apart when they are cut.
  holdLine(others, t) {
    const more = others.length > 2 ? ` and ${others.length - 1} more` : "";
    return h_flex().min_w(0).max_w(170).gap(4).items_center().text_color(t.working).child(icon("wait", 11, t.working))
      .child(div().min_w(0).truncate().child(`waits for ${more ? others[0] : others.join(", ")}${more}`));
  }

  // Wider than a checkbox, and in the middle of where one would be. So the name
  // after it starts where a title does.
  badge() { return div().size(18).mx((BOX - 18) / 2).flex_none().flex().items_center().justify_center().rounded(5); }

  // The same place where there is no mark: names start where titles do.
  unmarked() { return div().size(BOX).flex_none(); }
  letter(id, space, t) {
    return this.badge().id(id).bg(this.color(space) ?? t.dim).text_size(10.5).font_semibold().text_color("#ffffff").child(initial(space.name));
  }

  // What a row offers where the pointer is. Its place is always kept, so
  // nothing moves and no title wraps anew when it fades in.
  tools(row, ...buttons) {
    const shown = this.over === row.id && !this.edit && !this.drag?.on && !this.menu;
    return h_flex().id(`tools-${row.id}`).flex_none().gap(2).items_center().opacity(shown ? 1 : 0).transition("opacity", FADE).children(buttons);
  }

  hovered(on, cx, id) {
    if (on ? this.over === id : this.over !== id) return;
    this.over = on ? id : null;
    if (on) this.reach();
    cx.notify();
  }

  tool(id, name, label, t, onClick) {
    return div().id(id).size(20).flex_none().flex().items_center().justify_center().rounded(5).cursor_pointer().text_color(t.muted).tooltip(label).accessibility_label(label)
      .hover((s) => s.bg(t.border).text_color(t.foreground)).on_mouse_down("left", stop).on_click((_e, cx) => onClick(cx)).child(icon(name, name === "plus" ? 14 : 12, t.muted));
  }

  // The heading of what waits on you, or has some other status.
  group(row, t, first) {
    const { id } = row;
    const { space } = this.place;
    return this.outer(`head-${id}`).when(!first, (el) => el.mt(8)).on_size_change((size) => this.measured(id, size))
      .when(Boolean(this.drag?.on), (el) => el.on_mouse_move((e, cx) => this.dragOver(e, cx, id)))
      .on_mouse_down("left", (e, cx) => { this.place.task = id; this.list.focus(); if (e.click_count === 2) this.fold(id); cx.notify(); })
      .child(this.surface(row, t).items_center()
        .children(id === ASKS ? [this.badge().bg(fade(amber(t), "26")).text_size(11.5).font_bold().text_color(amber(t)).child("?")] : [this.unmarked()])
        .child(h_flex().flex_1().min_w(0).gap(7).items_center().child(div().min_w(0).truncate().font_semibold().child(row.name)).children(this.newMark(row, t, true)))
        .when(id === TODO && !this.closed().has(space), (el) => el.child(this.tool("add-todo", "plus", "New task", t, (cx) => this.draft(cx, { space, parent: null, after: null }))))
        .child(this.pill(row.count, t)))
      .when(row.kids > 0, (el) => el.child(this.arrow(row, t)));
  }

  // When it was last changed, created or finished, whichever it is sorted by.
  when(row, t) {
    const { task, when } = row;
    const now = Date.now();
    const said = [`Created ${ago(task.created, now)}`, task.finished ? `finished ${ago(task.finished, now)}` : `changed ${ago(task.changed, now)}`].join(", ");
    return div().id(`when-${task.id}`).flex_none().text_size(11.5).text_color(t.muted).tooltip(said).child(age(when, now));
  }

  more(row, t) {
    return this.outer("more").on_size_change((size) => this.measured(row.id, size))
      .when(Boolean(this.drag?.on), (el) => el.on_mouse_move((e, cx) => this.dragOver(e, cx, row.id)))
      .child(this.surface(row, t).items_center().cursor_pointer().on_mouse_down("left", stop).on_click((_e, cx) => { this.list.focus(); this.moreDone(); cx.notify(); })
        .child(div().pl(BOX + GAP).text_color(t.muted).child(`Show ${row.count} more`)));
  }

  space(row, t, first) {
    const { to, on: dragging } = this.drag ?? {};
    const space = this.spaces.find((s) => s.id === row.id);
    return this.outer(`space-${row.id}`).when(!first, (el) => el.mt(8))
      .when(Boolean(dragging), (el) => el.on_mouse_move((e, cx) => this.dragOver(e, cx, row.id)))
      .on_mouse_down("left", (_e, cx) => { if (!row.only) this.place.task = row.id; this.list.focus(); cx.notify(); })
      .child(this.surface(row, t).items_center().when(row.gone, (el) => el.opacity(0.55))
        .children(row.only ? [this.unmarked(), div().font_semibold().child(row.name)] : [
          this.letter(`letter-${row.id}`, space, t),
          div().id(`go-${row.id}`).min_w(0).truncate().font_semibold().cursor_pointer().hover((s) => s.opacity(0.75)).tooltip(`Only ${row.name}`).on_mouse_down("left", stop)
            .on_click((_e, cx) => { this.list.focus(); this.go(cx, { scope: "space", space: row.id }); }).child(row.name),
        ])
        .children(this.newMark(row, t, true))
        .when(row.gone, (el) => el.child(div().flex_none().text_size(11.5).text_color(t.muted).child("closed")))
        .child(div().flex_1())
        .when(!row.gone, (el) => el.child(this.tool(`add-${row.id}`, "plus", "New task", t, (cx) => this.draft(cx, { space: row.id, parent: null, after: null }))))
        .child(this.pill(row.count, t)))
      .when(!row.only, (el) => el.child(this.arrow(row, t)))
      .when(to?.mode === "line" && this.drawn[to.after]?.id === row.id, (el) => el.child(this.mark(to, t)));
  }

  draftRow(row, t) {
    const { draft } = this.edit;
    // By status, nothing around it says where it goes.
    const parent = this.flat() && draft.parent && this.get(draft.parent)?.task.title;
    const where = !this.flat() ? null : parent ? `Under ${parent}` : this.place.scope !== "space" ? `In ${this.spaces.find((s) => s.id === draft.space)?.name}` : null;
    return this.outer("draft")
      .child(h_flex().flex_1().min_w(0).min_h(30).items_start().pl(gutter(row.depth) - EDGE - 1).pr(6).gap(GAP).rounded(8).border_1().border_color(fade(t.accent, "99")).bg(fade(t.accent, "2e"))
        .child(div().h(28).flex_none().flex().items_center().child(this.checkbox({ status: "todo" }, t)))
        .child(v_flex().flex_1().min_w(0).child(this.fields(t)).when(Boolean(where), (el) => el.child(div().pb(5).truncate().text_size(11.5).line_height("17px").text_color(t.muted).child(where ?? "")))))
      .children(this.lines(row, t));
  }

  // Below the last task, where the next one goes. Its field opens in this
  // place, so nothing moves. Several spaces each have a + in their heading.
  another(rows, t) {
    const { scope, space } = this.place;
    if (scope !== "space" || this.flat() || this.finding || rows.at(-1).kind === "draft" || this.closed().has(space)) return null;
    return this.newLine(space, "New task", t);
  }

  newLine(space, label, t) {
    return this.outer("new-line").on_size_change((size) => this.measured("add", size))
      .child(h_flex().id("another").flex_1().min_w(0).h(30).items_center().pl(gutter(0) - EDGE).pr(7).gap(GAP).rounded(8).cursor_pointer().text_color(t.muted).hover((s) => s.bg(t.hover).text_color(t.foreground))
        .on_mouse_down("left", stop).on_click((_e, cx) => this.draft(cx, { space, parent: null, after: null }))
        .child(icon("plus", 14, t.muted)).child(div().flex_1().min_w(0).truncate().child(label)));
  }

  // ---- what is in the panel

  waiting(t) {
    const rows = [[0, 170], [1, 130], [1, 190], [2, 110], [0, 150], [0, 200], [1, 120]];
    return v_flex().id("waiting").flex_1().accessibility_label("Loading tasks").pt(6)
      .children(rows.map(([depth, width]) => h_flex().h(30).flex_none().pl(gutter(depth)).gap(GAP).items_center().child(this.bar(BOX, t, BOX)).child(this.bar(width, t, 10))));
  }

  message(t, title, lines, ...buttons) {
    return v_flex().flex_1().px(20).pt(28).gap(8).child(div().font_semibold().child(title)).children(lines.map((l) => (typeof l === "string" ? div().text_color(t.muted).line_height("19px").child(l) : l)))
      .when(buttons.length > 0, (el) => el.child(h_flex().pt(6).gap(8).flex_wrap().children(buttons.map(([label, go]) => Button.new(`do-${label}`).h(28).px(11).flex().flex_none().items_center().rounded(7).border_1().border_color(t.border).text_size(12).font_medium().cursor_pointer().hover((s) => s.bg(t.hover))
        .on_click((_e, cx) => { go(cx); cx.notify(); }).child(label)))));
  }

  code(t, text) { return div().px(8).py(5).rounded(6).bg(t.selected).font_family(settings().font ?? "Menlo").text_size(12).child(text); }

  // There is no list to show, and trying again meanwhile doesn't change that.
  nothing() { return !this.spaces && Boolean(this.error || this.isAway()); }

  failed(t) {
    const again = ["Try again", () => { this.error = null; this.synced = null; }];
    if (this.isAway()) {
      const mine = this.gone.kept.length;
      return this.message(t, `${FAR} can't be reached`, [`Your tasks are kept on ${FAR}. They show here as soon as it is back.`, ...(mine ? [`${mine === 1 ? "What you wrote is" : `The ${mine} things you wrote are`} kept here until then.`] : [])], ["Try now", () => this.tryAgain()]);
    }
    if (this.error.missing && FAR) return this.message(t, `The herdbook command isn't on ${FAR}`, ["The panel shows what this command keeps, and this window looks for it on that computer."], again);
    if (this.error.missing) {
      return this.message(t, "The herdbook command isn't installed", ["The panel shows what this command keeps. In the Herdbook folder, run:", this.code(t, "mise run install")], again);
    }
    return this.message(t, "The list can't be read", [this.error.message], again);
  }

  empty(t) {
    const plan = this.place.scope === "plan";
    if (this.finding && this.query.value().trim()) return this.message(t, plan ? "No row matches" : "No task matches", [`Finished ${plan ? "rows" : "tasks"} are searched too.`]);
    if (plan) return this.message(t, "Everything in the plan is finished", [], ["Show finished rows", () => this.toggleDone(true)]);
    const space = this.place.space;
    const add = this.place.scope !== "space" || this.closed().has(space) ? [] : [["New task", (cx) => this.draft(cx, { space, parent: null, after: null })]];
    const hidden = this.hideDone && this.shown().some((s) => s.tasks.length);
    if (hidden) return this.message(t, "Everything here is done", [], ...add, ["Show finished tasks", () => this.toggleDone()]);
    if (this.place.scope === "all") return this.message(t, "No tasks yet", ["Go to a space to add the first one."]);
    return this.message(t, "No tasks yet", ["Agents in this space can add them too, with the herdbook command."], ...add);
  }

  // Agents write these, so nothing in them may load or open by itself.
  markdown(id, text, selectable = true) {
    return TextView.markdown(`body-${id}`, withoutImages(text)).raw_html(false).selectable(selectable)
      .on_link_click((url, cx) => { if (/^https?:\/\//i.test(url)) cx.open_url(url); else if (isFile(url)) this.locate(cx, url); });
  }

  // The same, with a card for each link in it. Not for the plan: nobody saved
  // its rows here, so nothing is known of the pages they link to.
  written(id, text, t) {
    return prose(text).map((part, i) => (typeof part === "string" ? this.markdown(i ? `${id}/${i}` : id, part) : this.linkedText(`${id}/${i}`, part, t)));
  }

  // What an option or a note says. Most of it has no Markdown in it, and stays
  // as it is. An option is chosen with a click, so its text can't be selected.
  inBrief(id, text, t, { height, selectable, bold }) {
    const el = v_flex().w_full().min_w(0).gap(4).line_height(height);
    if (!marked(text)) return el.child(text);
    return el.children(prose(text, !selectable).map((part, i) => (typeof part === "string" ? this.markdown(`${id}/${i}`, part, selectable) : this.linkedText(`${id}/${i}`, part, t, height, bold))));
  }

  linkedText(id, lines, t, height = "21px", bold = t.foreground) {
    let n = 0;
    const word = (run) => {
      if (run.file) return h_flex().id(`file-${id}-${n++}`).flex_none().gap(3).items_center().cursor_pointer().text_color(t.accent).hover((s) => s.opacity(0.75)).tooltip(`Show ${run.name} in its folder`)
        .on_mouse_down("left", stop).on_click((_e, cx) => { cx.stop_propagation(); this.locate(cx, run.file); }).child(icon("clip", 11, t.accent)).child(div().underline().child(run.text));
      const el = div().flex_none().child(run.text)
        .when(run.as === "bold", (el) => el.font_semibold().text_color(bold)) // the app's font may have one weight only
        .when(run.as === "italic", (el) => el.italic())
        .when(run.as === "code", (el) => el.my(3).px(3).line_height("15px").rounded(4).bg(t.hover).font_family(settings().font ?? "Menlo").text_size(12));
      if (!run.url) return el;
      const key = `${id}-${n++}`;
      return HoverCard.new(`card-${key}`).open_delay(300).close_delay(150).content(this.card(run.url, t))
        .trigger(el.id(`link-${key}`).cursor_pointer().text_color(t.accent).underline().on_click((_e, cx) => { cx.stop_propagation(); cx.open_url(run.url); }));
    };
    const line = ({ atoms }) => h_flex().flex_1().min_w(0).flex_wrap().line_height(height)
      .children(atoms.map(({ runs, space }) => h_flex().flex_none().children(runs.map(word)).when(space, (el) => el.child(div().flex_none().mr(-1).child(" ")))));
    return v_flex().w_full().gap(2).children(lines.map((l) => h_flex().w_full().items_start().pl(l.depth * 16)
      .when(Boolean(l.mark), (el) => el.child(div().pl(8).min_w(18).pr(3).flex_none().line_height(height).text_color(t.muted).child(l.mark))).child(line(l))));
  }

  // What a page says about itself, and always where the link really leads.
  card(url, t) {
    const page = this.previews.get(url);
    const picture = shelf() && pictureOf(page?.picture);
    const { w, h } = picture ? fitted(picture, 298, 160) : {};
    return v_flex().w(300).rounded(8).overflow_hidden().border_1().border_color(t.border).bg(t.popover).text_color(t.foreground).text_size(12).line_height("17px")
      .when(Boolean(picture), (el) => el.child(h_flex().w_full().justify_center().rounded_t(7).bg(t.hover).child(this.shot(picture?.file, w, h).when(w > 290, (el) => el.rounded_t(7)))))
      .child(v_flex().px(10).py(8).gap(3)
        .when(page === undefined, (el) => el.child(this.bar(200, t)).child(this.bar(250, t)))
        .when(Boolean(page?.title), (el) => el.child(div().font_semibold().child(cut(page.title, 90))))
        .when(Boolean(page?.text), (el) => el.child(div().text_color(t.muted).child(cut(page.text, 160))))
        .child(div().w_full().truncate().text_size(11.5).text_color(t.muted).child(address(url))));
  }

  // What a row of a plan says, with its steps.
  rowText(plan, item, t) {
    const text = this.texts.get(`${plan.id} ${item.key}`);
    if (text === undefined || text === null) return [this.bar(230, t), this.bar(260, t), this.bar(150, t)];
    const steps = (item.rows ? [] : item.kids).map((kid) => h_flex().items_start().gap(8)
      .child(div().w(14).h(18).flex_none().flex().items_center().justify_center().child(this.dot(kid, t)))
      .child(div().flex_1().min_w(0).line_height("18px").text_color(kid.done ? t.dim : t.foreground).child(kid.title)));
    const none = item.rows ? "The heading has no text of its own." : "The row says no more than its title.";
    return [...(text ? [this.markdown(`${plan.id} ${item.key}`, text)] : steps.length ? [] : [div().text_color(t.muted).child(none)]), ...steps];
  }

  small(t, text) { return div().text_size(12).line_height("17px").text_color(t.muted).child(text); }

  button(id, label, key, t, onClick) {
    return Button.new(id).h(28).px(10).gap(8).flex().flex_none().items_center().rounded(7).border_1().border_color(t.border).text_size(12).font_medium().cursor_pointer().hover((s) => s.bg(t.hover))
      .on_click((_e, cx) => { this.list.focus(); onClick(cx); cx.notify(); }).child(label).when(Boolean(key), (el) => el.child(div().text_size(11).text_color(t.muted).child(key)));
  }

  readingPlan(t) {
    const id = this.place.open;
    const { top, key } = planKey(id);
    const plan = this.plans.get(top);
    const { item, group } = plan.index.get(key);
    const scroll = v_flex().id(`reading-${id}`).flex_1().min_h(0).overflow_y_scrollbar().px(16).py(12).gap(8);
    const where = (names) => this.small(t, `${names.length ? `${names.join(" › ")}, in` : "In"} ${plan.file} on ${plan.branch}`);
    const foot = (text, ...more) => h_flex().min_h(44).flex_none().px(16).gap(10).items_center().border_t(1).border_color(t.border).child(div().flex_1().min_w(0).truncate().text_size(12).text_color(t.muted).child(text)).children(more);
    if (item.rows) {
      const { open, finished } = planCount(item.rows);
      return v_flex().flex_1().min_h(0).child(scroll.child(where(item.above)).child(this.small(t, `${open} open, ${finished} finished`)).child(v_flex().pt(8).gap(6).children(this.rowText(plan, item, t))))
        .child(foot("Read-only: the plan is changed in git"));
    }
    const mine = this.links().get(key);
    const waits = waitsFor(plan, item);
    const facts = [item.done ? "Finished" : "Open", ...(item.id ? [item.id] : []), ...(item.labels.length ? [item.labels.join(", ")] : [])];
    return v_flex().flex_1().min_h(0)
      .child(scroll
        .child(this.small(t, facts.join(" · "))).child(where([...group.above, group.title]))
        .when(waits.length > 0, (el) => el.child(h_flex().gap(6).text_size(12).text_color(t.muted).child("Waits for").children(waits.map((k) => this.link(`need-${k}`, k, t, (cx) => this.go(cx, { open: planId(top, k), task: planId(top, k) }))))))
        .child(v_flex().pt(8).gap(6).children(this.rowText(plan, item, t))))
      .child(mine ? foot(`A task in ${mine.space.name}, ${STATUSES[mine.task.status][0].toLowerCase()}`, this.button("to-task", "Go to it", "m", t, (cx) => this.adopt(cx, id)))
        : foot("Read-only: the plan is changed in git", ...(item.done ? [] : [this.button("make-task", "Make it a task", "m", t, (cx) => this.adopt(cx, id))])));
  }

  // The row a task was made from: its text as it is in the plan now.
  planBox(task, t) {
    const { top, key } = this.source(task.id);
    const plan = this.plans.get(top);
    const item = plan?.index?.get(key)?.item;
    const box = (head, ...more) => v_flex().mt(8).rounded(9).border_1().border_color(t.border).overflow_hidden()
      .child(h_flex().min_h(32).px(11).gap(8).items_center().bg(t.selected).text_size(12).children(head)).children(more);
    const name = (text) => div().flex_1().min_w(0).truncate().font_medium().child(text);
    if (!plan || plan.groups === undefined) return box([name("The plan")], v_flex().p(11).gap(8).child(this.bar(220, t)).child(this.bar(150, t)));
    if (!item) return box([name("Not in the plan any more")], div().p(11).text_color(t.muted).line_height("19px").child(`${plan.file ?? "The plan"} has no row ${key}. It was renamed or taken out.`));
    return box([name(`${plan.file}${item.id ? `, ${item.id}` : ""}`), div().flex_none().text_color(t.muted).child(item.done ? "finished" : "open"), this.link("to-plan", "Show in plan", t, (cx) => this.toPlan(cx, task))],
      v_flex().p(11).gap(6).children(this.rowText(plan, item, t)));
  }

  // What you can answer, with what was chosen so far or what was sent.
  options(task, t) {
    const { id, ask, answer } = task;
    const open = isAsked(task);
    const now = open ? answerOf(task, this.unsent(id)) : answer;
    const chosen = now?.picked?.map((p) => p.option ?? p) ?? [now?.option]; // where an answer has them, they have their titles
    const box = (on) => div().size(16).mt(1).flex_none().flex().items_center().justify_center().rounded(4).border_1().border_color(on ? t.accent : t.dim).when(on, (el) => el.bg(t.accent).child(icon("check", 11, readable(t.accent, t.accent_foreground, t.foreground, t.background))));
    const number = (on, i) => div().size(18).flex_none().flex().items_center().justify_center().rounded(5).border_1().border_color(on ? t.accent : t.border).text_size(11).text_color(on ? t.foreground : t.muted).child(String(i + 1));
    return ask.options.map((option, i) => {
      const on = chosen.includes(i);
      const tag = task.assumed === i ? `${short(ask.by)} went with this` : advised(ask, i) ? "Recommended" : null;
      const look = pictureOf(option.picture, option.title, option.movie);
      const at = this.pictures(task).findIndex((p) => p.option === i);
      return v_flex().id(`option-${i}`).w_full().flex_none().gap(9).px(11).py(9).rounded(9).border_1().border_color(on ? t.accent : t.input).bg(on ? fade(t.accent, "24") : fade(t.hover, "00"))
        .when(open, (el) => el.cursor_pointer().when(!on, (el) => el.hover((s) => s.bg(t.hover))).on_click((_e, cx) => this.choose(cx, id, i)))
        .when(!open && !on, (el) => el.opacity(0.6))
        .child(h_flex().w_full().items_start().gap(10).child(ask.many ? box(on) : number(on, i))
        .child(v_flex().flex_1().min_w(0).gap(3)
          .child(h_flex().w_full().items_start().gap(8).child(div().flex_1().min_w(0).line_height("18px").font_semibold().child(option.title))
            .when(Boolean(tag), (el) => el.child(div().flex_none().text_size(11.5).line_height("18px").text_color(task.assumed === i ? amber(t) : t.muted).child(tag)))
            .when(Boolean(ask.many), (el) => el.child(div().min_w(14).flex_none().text_right().text_size(11).line_height("18px").text_color(t.muted).child(String(i + 1)))))
          .when(Boolean(option.text), (el) => el.child(div().w_full().min_w(0).text_size(12.5).text_color(t.muted).child(this.inBrief(`${id}-option-${i}`, option.text, t, { height: "18px", selectable: false }))))))
        .when(Boolean(look), (el) => el.child(this.picture(look, at, t, this.room() - 24, (cx) => this.showOne(cx, id, look))));
    });
  }

  // Everything below a question's text.
  decision(task, t) {
    const { ask, answer } = task;
    const went = assumed(task);
    const open = isAsked(task);
    return [
      ...(went ? [h_flex().items_start().gap(9).px(11).py(9).rounded(9).border_1().border_dashed().border_color(amber(t)).line_height("18px")
        .child(div().h(18).flex_none().flex().items_center().child(icon("check", 12, amber(t))))
        .child(div().flex_1().min_w(0).child(`${short(ask.by)} went with “${went.title}” and kept working. Keep it, or pick another: ${short(ask.by)} hears either way.`))] : []),
      ...(ask.options.filter((o) => o.picture).length > 1 ? [h_flex().justify_end().gap(6).text_size(12).child(this.link("compare", "Compare them large", t, () => this.look(task.id))).child(div().text_color(t.muted).child("c"))] : []),
      ...(ask.many && open ? [this.tickRow(task, t)] : []),
      ...this.options(task, t),
      ...(answer?.text ? [v_flex().gap(3).px(11).py(9).rounded(9).border_1().border_color(answer.choice ? t.border : t.accent).child(this.small(t, answer.choice ? "Note" : "In your own words"))
        .children(this.flowing(task, answer.text, t, (text, i) => this.inBrief(`${task.id}-answer${i ? `-${i}` : ""}`, asTyped(text), t, { height: "19px", selectable: true }), this.pictures(task).length - drawn(answer.text), 24))] : []),
    ];
  }

  // Above options that you can tick as you like.
  tickRow({ id, ask }, t) {
    const all = { All: () => true, ...(ask.many.length ? { Recommended: (i) => ask.many.includes(i) } : {}), None: () => false };
    return h_flex().w_full().gap(12).items_center().text_size(12).child(div().flex_1().min_w(0).text_color(t.muted).child("Pick any number"))
      .children(Object.entries(all).map(([label, which]) => this.link(`tick-${label.toLowerCase()}`, label, t, (cx) => this.tickOnly(cx, id, which))));
  }

  // For a note, or for an answer that isn't among the options.
  ownWords(task, t) {
    return this.writer("note", task.id, this.say, "18px", t);
  }

  writer(name, id, field, line, t) {
    const pictures = this.thumbs(field.value(), t);
    return v_flex().id(name).w_full().gap(7).pl(10).pr(6).py(7).rounded(9).border_1().border_color(t.input).cursor_text().on_mouse_down("left", (_e, cx) => { cx.stop_propagation(); field.focus(); })
      .child(h_flex().w_full().gap(6).items_end().child(div().flex_1().min_w(0).child(Textarea.new(field).token((one) => this.chip(one, t)).w_full().text_size(13).line_height(line))).child(this.clip(id, field, t)))
      .children([pictures].filter(Boolean));
  }

  // Where the answer goes, or has gone. It stays in view.
  sendRow(task, t) {
    const { id } = task;
    const open = isAsked(task);
    const running = agents().some((a) => a.address === task.ask.from?.id);
    const { waiting } = nextAsk(this.members().filter((s) => !this.closed().has(s.id)), id);
    const busy = this.acting.has(id);
    const text = [...(!open && !task.answer ? ["Closed without an answer"] : []), whereabouts(task, running, Date.now())].filter(Boolean).join(" · ");
    return h_flex().min_h(46).flex_none().pl(16).pr(10).py(7).gap(10).items_center().border_t(1).border_color(t.border)
      .child(div().flex_1().min_w(0).text_size(12).line_height("16px").text_color(t.muted).child(text))
      .when(!open, (el) => el.child(this.link("take-back", task.answer ? "Take it back" : "Reopen", t, (cx) => this.act(cx, () => ["reopen", id], { id }))))
      .when(!open && waiting > 0, (el) => el.child(this.button("next", `Next, ${waiting} left`, "n", t, (cx) => this.nextAsk(cx))))
      .when(open, (el) => {
        const answer = answerOf(task, this.unsent(id));
        const ready = Boolean(answer) && !busy;
        const color = ready ? readable(t.accent, t.accent_foreground, t.foreground, t.background) : t.muted;
        return el.child(Button.new("send").h(30).px(12).gap(8).flex().flex_none().max_w("62%").items_center().rounded(8).bg(ready ? t.accent : t.hover).text_color(color).text_size(12.5).font_semibold().when(ready, (el) => el.cursor_pointer().hover((s) => s.opacity(0.9)))
          .on_click((_e, cx) => { this.send(cx, id); cx.notify(); })
          .child(div().min_w(0).truncate().child(answerLabel(task, answer))).child(busy ? icon("spinner", 12, color).spin(900) : div().flex_none().text_size(11).opacity(0.75).child("⌘↩")));
      });
  }

  // What can be done with a task, in the place where a question has its answer.
  doneRow(task, t) {
    const { id, status } = task;
    const [name] = STATUSES[status];
    const state = Button.new("status").h(28).pl(6).pr(6).gap(7).flex().min_w(0).items_center().rounded(7).text_size(12).font_medium().cursor_pointer().accessibility_label(`Status: ${name}`)
      .when(this.menu?.by === "status", (el) => el.bg(t.selected)).when(this.menu?.by !== "status", (el) => el.tooltip("Status  ⇧S")).hover((s) => s.bg(t.hover))
      .child(this.checkbox(task, t, { busy: this.slow && this.acting.has(id) })).child(div().min_w(0).truncate().child(name)).child(icon("chevron-down", 10, t.muted));
    const count = this.ticked(task);
    const wide = this.width / this.zoom() >= (status === "todo" ? 440 : 400) + (count ? 45 : 0); // or the name of the status is cut off
    return h_flex().min_h(46).flex_none().px(10).gap(8).items_center().border_t(1).border_color(t.border)
      .child(h_flex().flex_1().min_w(0).gap(4).items_center().child(this.popover("status", state, t, () => this.statusMenu(id)))
        .when(Boolean(count) && this.width / this.zoom() >= 340, (el) => el.child(div().id("checks").flex_none().tooltip(`${count.replace("/", " of ")} checks are ticked`).child(this.pill(count, t)))))
      .child(this.button("compose", "Edit text", wide && "e", t, (cx) => this.compose(cx, id)))
      .when(status === "todo" && wide, (el) => el.child(this.button("start", "Start", "s", t, (cx) => this.startStop(cx, id))))
      .child(this.button("done", isDone(task) ? "Reopen" : "Mark as done", wide && this.atCheck() === null && "space", t, (cx) => this.finish(cx, id)));
  }

  // ---- pictures

  // Where the app finds one. It draws only what is in its own folder.
  // It is read while it is drawn for the first time. Until then its place is gray.
  picture(one, i, t, room, onClick) {
    const { w, h } = fitted(one, room - 2, TALL);
    const path = shelf();
    const { movie } = one;
    const what = kindOf(one);
    const { does, sign } = opening(movie);
    if (!path) return this.small(t, `${what}${one.label ? `: ${one.label}` : ""}`);
    return div().id(`picture-${i}`).relative().w(w + 2).h(h + 2).flex_none().rounded(7).overflow_hidden().border_1().border_color(t.border).bg(t.hover).cursor_pointer().hover((s) => s.border_color(t.muted)).accessibility_label(`${movie ? `${does}: ` : ""}${one.label || what}`)
      .on_mouse_down("left", stop).on_click((_e, cx) => { cx.stop_propagation(); onClick(cx); cx.notify(); })
      .child(this.shot(one.file, w, h))
      .when(Boolean(movie), (el) => el.child(playBadge(w, h, this.playing === movie, sign)).tooltip(does));
  }

  // A picture of a list on another computer comes here first. Its place is there
  // already.
  shot(file, w, h) {
    if (!file || isHere(file)) return image(`${shelf()}/${file}`).w(w).h(h);
    this.lacking.add(file);
    return div().w(w).h(h);
  }

  fetchLacking(cx) {
    const names = [...this.lacking].filter((name) => !(Date.now() - this.missed.get(name) < UNHEARD));
    this.lacking.clear();
    if (!names.length || this.isAway()) return;
    for (const name of names) this.missed.set(name, Date.now()); // on its way, or else not asked for again so soon
    cx.spawn(async (cx) => {
      await null; // drawing is under way
      await Promise.all(names.map((name) => this.heard(bring(name)).then(() => this.missed.delete(name), (e) => { if (e.away) this.missed.delete(name); })));
      cx.notify();
    });
  }

  // A picture shows large. A movie plays, a page opens, and those of the other
  // options with it.
  showOne(cx, id, one, at = null) {
    if (one.movie) this.play(cx, id, one.movie);
    else this.look(id, at);
  }

  // Herdr can't show either, so the browser does.
  play(cx, id, movie) {
    if (this.playing) return;
    this.playing = movie;
    cx.spawn(async (cx) => {
      try { await this.heard(play(id, movie, (what) => within(cx, LOST, what))); } catch (e) { this.tell(cx, e.message, { bad: true }); }
      this.playing = null;
      cx.notify();
    });
  }

  // All of a task's pictures: what its options look like, then those in its text.
  pictures(task) {
    const options = (task.ask?.options ?? []).flatMap((o, option) => { const one = pictureOf(o.picture, o.title, o.movie); return one ? [{ ...one, option, note: advised(task.ask, option) ? "Recommended" : null }] : []; });
    return [...options, ...[task.body, task.answer?.text].flatMap((text) => pieces(text).filter((p) => p.file))];
  }

  // Shows them large: those of the options side by side, or the one given.
  look(id, at = null) {
    const { task } = this.get(id) ?? {};
    const all = task ? this.pictures(task) : [];
    if (!all.length || !shelf()) return;
    const props = { list: NAME, folder: shelf(), id, title: task.title, all, at, open: isAsked(task), many: Boolean(task.ask?.many) };
    openOverlay({ mod: LOOK, kind: "dialog", width: 0.94, height: 0.92, props });
  }

  // How wide a text is drawn.
  room() { return Math.max(120, this.width / this.zoom() - 32); }

  // A text, with its pictures where they belong. `write` draws what is between
  // them. In a box, which an answer has, there is `less` room.
  // `at`: the place of its first one among all pictures of the task.
  flowing(task, body, t, write, at, less = 0) {
    return pieces(body).map((piece, i) => {
      if (!piece.file) return write(piece, i);
      const n = at++;
      return v_flex().gap(5).py(3).child(this.picture(piece, n, t, this.room() - less, (cx) => this.showOne(cx, task.id, piece, n))).when(Boolean(piece.label), (el) => el.child(this.small(t, piece.label)));
    });
  }

  // What it says, in parts. Each check is one, so it can be brought into view.
  text(task, t) {
    let at = this.pictures(task).length - drawn(task.answer?.text) - drawn(task.body);
    return portions(task.body, task.checks).flatMap((part, p) => {
      const key = p ? `${task.id}.${p}` : task.id;
      const first = at;
      at += [part, ...(part.more ?? []), ...(part.more ?? []).map((m) => m.note)].reduce((n, some) => n + drawn(some.text), 0);
      if (part.check) return this.checkLine(task, part, t, first);
      if (part.head) return h_flex().pt(p ? 6 : 0).gap(7).items_center().child(v_flex().min_w(0).children(this.written(key, part.text, t))).child(this.pill(this.ticked(task, part.checks), t));
      return this.flowing(task, part.text, t, (text, i) => v_flex().gap(6).children(this.written(i ? `${key}-${i}` : key, text, t)), first);
    });
  }

  // A click anywhere on it ticks it, so what it says can't be selected.
  checkLine(task, { check, n, says, text, more = [] }, t, first) {
    const done = this.isTicked(task.id, check, n);
    const key = `${task.id}-check-${n}`;
    const noting = this.noting?.id === task.id && this.noting.n === n;
    const here = this.atCheck() === n || noting;
    const less = 23 + check.depth * 18;
    const flow = (name, some) => {
      const out = this.flowing(task, some, t, (words, i) => this.inBrief(`${key}-${name}${i}`, words, t, { height: "19px" }), first, less);
      first += drawn(some);
      return out;
    };
    const plain = (name, some) => (some ? [v_flex().gap(4).text_color(t.muted).children(flow(name, some))] : []);
    const held = this.heldNotes(task).find((h) => h.at === n);
    const note = held ? held.text : this.myNote(task.id, check, n);
    const open = (cx) => { this.openNote(cx, task.id, n); cx.notify(); };
    const mine = () => this.noteBox(`note-${n}`, held ? "Not saved" : "You", flow("you-", note), t, { color: amber(t), open, tip: held ? "Go on with it" : "Change your note" });
    const below = plain("", text);
    let shown = noting || !note; // yours has its place, or none
    more.forEach(({ note: one, text }, i) => {
      if (one.by !== "you") below.push(this.noteBox(`note-${n}-${i}`, short(one.by), flow(`${i}-by-`, one.text), t));
      else if (shown || held) first += drawn(one.text);
      else { below.push(mine()); shown = true; }
      below.push(...plain(`${i}-`, text));
    });
    if (!shown) below.push(mine());
    const can = !note && !noting;
    const seen = can && !this.drag?.on && !this.menu && (here || this.over === key);
    const tight = this.room() < 308;
    const el = h_flex().id(`check-${n}`).mx(-8).pl(8 + check.depth * 18).pr(8).py(2).gap(9).items_start().rounded(7).cursor_pointer().when(here, (el) => el.bg(t.selected)).when(!here, (el) => el.hover((s) => s.bg(t.hover)))
      .accessibility_label(`${says}: ${done ? "ticked" : "not ticked"}`).on_hover((over, cx) => this.hovered(over, cx, key)).on_mouse_down("left", stop).on_click((_e, cx) => { this.list.focus(); this.tickCheck(cx, task.id, n); })
      .on_drop((e, cx) => this.droppedAt(e, cx, task.id, n))
      .child(div().h(21).flex_none().flex().items_center().child(this.checkbox({ status: done ? "done" : "todo" }, t)))
      .child(v_flex().flex_1().min_w(0).gap(1)
        .child(h_flex().w_full().items_start().gap(5)
          .child(h_flex().flex_1().min_w(0).items_start().gap(5).text_color(done ? t.muted : t.foreground).when(done, (el) => el.line_through())
            .when(Boolean(check.mark), (el) => el.child(div().flex_none().line_height("21px").text_color(t.muted).child(check.mark))).child(this.inBrief(key, says, t, { height: "21px", bold: done ? t.muted : t.foreground }).flex_1()))
          // Its room is always kept, or the words would break in another place when it shows.
          .child(div().id(`add-note-${n}`).h(21).flex_none().flex().items_center().opacity(seen ? 1 : 0).transition("opacity", FADE).when(can, (el) => el.accessibility_label("Add a note").on_mouse_down("left", stop).on_click((_e, cx) => { cx.stop_propagation(); open(cx); }))
            .child(tight ? div().size(20).flex().items_center().justify_center().rounded(5).when(can, (el) => el.tooltip("Add a note").hover((s) => s.bg(t.border))).child(icon("edit", 12, t.accent)) : div().text_size(12).text_color(t.accent).when(can, (el) => el.hover((s) => s.opacity(0.75))).child("Add a note"))))
        .children(below));
    if (this.atCheck() === n) this.spot = el;
    return noting ? [el, this.noteField(t, less)] : el;
  }

  // The field is a part of the page of its own, so that it can be brought into view.
  noteField(t, less) {
    return (this.remarkAt = v_flex().pl(less).pb(5).child(this.writer("remark", NOTE + this.noting.key, this.remark, "18px", t)));
  }

  noteBox(id, who, words, t, { color = t.muted, open = null, tip = null } = {}) {
    return h_flex().id(id).w_full().my(2).pl(9).pr(8).py(3).gap(8).items_start().border_l(2).border_color(open ? color : t.border).rounded_r(5).text_color(t.foreground).line_height("19px")
      .when(Boolean(open), (el) => el.bg(fade(color, "14")).hover((s) => s.bg(fade(color, "26"))).tooltip(tip).on_mouse_down("left", stop).on_click((_e, cx) => { cx.stop_propagation(); open(cx); }))
      .child(div().flex_none().max_w("40%").truncate().font_semibold().text_color(color).child(who))
      .child(v_flex().flex_1().min_w(0).gap(4).children(words));
  }

  // What was written at checks that the text no longer has. It isn't thrown away
  // without a word, and while it is being written it stays where the keys go.
  lostNotes(task, t) {
    const gone = (says) => this.small(t, `The text has changed, and this check isn't in it any more: “${cut(says, 80)}”. What you noted there isn't saved.`);
    const lost = this.heldNotes(task).filter((h) => h.at < 0);
    return [
      ...(this.noting?.id === task.id && this.noting.n < 0 ? [v_flex().pt(8).child(gone(this.noting.says)), this.noteField(t, 0)] : []),
      ...lost.map((h, i) => v_flex().pt(8).gap(6).child(gone(h.says))
        .child(this.noteBox(`lost-${i}`, "Not saved", [this.inBrief(`${task.id}-lost-${i}`, h.text, t, { height: "19px", selectable: true })], t))
        .child(h_flex().child(this.link(`discard-${i}`, "Discard it", t, (_cx) => this.holdNote(h.key, null))))),
    ];
  }

  // Files that are dropped on a check are for the note there.
  droppedAt({ paths }, cx, id, n) {
    const files = paths.filter((p) => !isMention(p));
    if (!files.length) return;
    cx.stop_propagation();
    if (this.noting?.id !== id || this.noting.n !== n) this.openNote(cx, id, n);
    if (this.noting) this.attach(cx, NOTE + this.noting.key, files);
    cx.notify();
  }

  // One task: its text, and what there is to decide.
  reading(t) {
    const { open } = this.place;
    const fresh = this.pageOf !== open;
    this.pageOf = open;
    if (open === HISTORY) return this.historyView(t);
    if (planKey(open)) return this.readingPlan(t);
    const { task, space } = this.get(open);
    const { ask } = task;
    const { name } = this.spaces.find((s) => s.id === space);
    const writing = Boolean(this.edit?.whole) && this.edit.id === task.id;
    const now = Date.now();
    const state = isAsked(task) ? (assumed(task) ? "Assumed" : "Waiting on you") : `${task.answer ? "Answered" : task.status === "dropped" ? "Dropped" : "Finished"} ${ago(task.finished ?? task.changed, now)}`;
    const facts = [
      ...(ask ? [`Decision #${ask.num}`, state] : []),
      ...(task.answer && task.answer.by !== "you" ? [`by ${local(task.answer.by, name)}`] : []),
      ...(task.importance === "normal" ? [] : [`${task.importance === "high" ? "High" : "Low"} importance`]),
      ...(task.assignee ? [`Assigned to ${local(task.assignee, name)}`] : []),
    ];
    // The field is a part of its own, with the space below it, so that it can be
    // brought into view.
    this.remarkAt = null;
    const text = writing || !task.body ? [] : this.text(task, t);
    if (!writing) text.push(...this.lostNotes(task, t));
    const remark = text.indexOf(this.remarkAt);
    const spot = this.check?.moved ? text.indexOf(this.spot) : -1;
    if (text.length) text[0] = v_flex().pt(8).child(text[0]);
    const field = writing ? v_flex().pt(8).pb(11).child(this.whole(t)) : isAsked(task) ? v_flex().pt(2).pb(11).child(this.ownWords(task, t)) : null;
    const parts = [
      this.small(t, facts.join(" · ")),
      this.small(t, `${ask ? "Asked" : "Added"} ${ago(task.created, now)} by ${local(ask?.by ?? task.created_by, name)}${!ask && task.finished ? ` · ${task.status === "dropped" ? "dropped" : "finished"} ${ago(task.finished, now)}` : task.changed > task.created ? ` · changed ${ago(task.changed, now)}` : ""}`),
      this.labelLine(task, t),
      ...this.waitLines(task, t),
      !writing && this.heldStrip(task, t),
      ...text,
      writing ? field : task.body ? null : task.plan || ask ? null : v_flex().pt(8).child(this.link("add-text", "Add a description", t, (cx) => this.compose(cx, task.id))),
      !field && this.coming?.slow && this.coming.id === task.id && h_flex().gap(8).items_center().child(icon("spinner", 12, t.muted).spin(900)).child(this.small(t, attaching(this.coming))),
      task.plan && this.planBox(task, t),
      ask && v_flex().pt(10).gap(8).children(this.decision(task, t)),
      !writing && field,
    ].filter(Boolean).slice(facts.length ? 0 : 1);
    if (fresh) this.page.scroll_to_item(0); // each one starts at its top
    else if (this.grown && remark >= 0) this.page.scroll_to_item(parts.indexOf(text[remark]));
    else if (this.grown && field) this.page.scroll_to_item(parts.indexOf(field));
    else if (spot >= 0) this.page.scroll_to_item(parts.indexOf(text[spot]));
    if (this.check) this.check.moved = false;
    this.grown = false;
    parts[0].pt(11); // not the page's own space, or its top would be below it
    const page = v_flex().id(`reading-${task.id}`).flex_1().min_h(0).overflow_y_scrollbar().track_scroll(this.page).px(16).gap(6).when(parts.at(-1) !== field, (el) => el.pb(11)).children(parts);
    return v_flex().flex_1().min_h(0).on_drop((e, cx) => this.dropped(e, cx)).child(page).child(writing ? this.saveRow(t) : ask ? this.sendRow(task, t) : this.doneRow(task, t));
  }

  // It stays there as long as something is highlighted, with the way to end it.
  highlighted(ids, t) {
    const by = [...new Set(Object.values(this.marks()).filter((m) => m.ids.some((id) => ids.includes(id))).map((m) => m.by))];
    const text = `${ids.length} highlighted${by.length === 1 && by[0] !== "you" ? ` by ${short(by[0])}` : ""}`;
    return [
      h_flex().id("marked").flex_1().min_w(0).gap(7).items_center().cursor_pointer().tooltip("Bring them into view").hover((s) => s.text_color(t.foreground)).on_click((_e, cx) => cx.spawn((cx) => this.gather(cx, ids)))
        .child(div().size(9).flex_none().rounded(2.5).bg(marker(t))).child(div().min_w(0).truncate().child(text)),
      h_flex().flex_none().gap(4).children([...(this.list.is_focused() ? [div().text_color(t.foreground).child("x")] : []), this.link("unmark", "Clear", t, (cx) => this.unmark(cx))]),
    ];
  }

  sheet(t) {
    const close = (_e, cx) => { cx.stop_propagation(); this.menu = null; cx.notify(); };
    return div().id("sheet").absolute().inset_0().flex().flex_col().justify_end().p(8).on_mouse_down("left", close).on_mouse_down("right", close)
      .child(v_flex().id("menu").w_full().max_h("100%").min_h(0).rounded(9).border_1().border_color(t.input).bg(t.popover).p(4).on_mouse_down("left", stop)
        .child(div().px(9).pt(5).pb(4).flex_none().truncate().text_size(11.5).text_color(t.muted).child(this.menu.title))
        .child(v_flex().id("items").min_h(0).overflow_y_scrollbar().children(this.items(t))));
  }

  // What is in a menu, or in the list of keys.
  items(t) {
    const { items, at, keys: list } = this.menu;
    return items.flatMap((item, i) => [...(item.gap ? [div().h(1).mx(9).my(4).flex_none().bg(t.border)] : []), h_flex().id(`item-${i}`).min_h(list ? 24 : 28).flex_none().px(9).gap(8).items_center().rounded(6).text_size(12.5)
      .when(!list && !item.off, (el) => el.cursor_pointer().when(i === at, (el) => el.bg(t.selected)).hover((s) => s.bg(t.hover)).on_click((_e, cx) => this.pick(cx, item)))
      .child(item.sub ? v_flex().flex_1().min_w(0).py(3).child(div().min_w(0).truncate().child(item.label)).child(div().min_w(0).truncate().text_size(11.5).line_height("16px").text_color(t.muted).child(item.sub))
        : h_flex().flex_1().min_w(0).gap(8).items_center()
          // Of an agent's name, the end tells it from others: cut at the front.
          .child(div().min_w(0).truncate().when(Boolean(item.about), (el) => el.flex_none()).when(Boolean(item.tail), (el) => el.text_ellipsis_start()).text_color(list || item.off ? t.muted : t.foreground).child(item.label))
          .when(Boolean(item.about), (el) => el.child(div().min_w(0).truncate().text_size(11.5).text_color(t.muted).child(item.about)))
          // A short word that stays whole, however long the label is.
          .when(Boolean(item.word), (el) => el.child(div().flex_none().text_size(11.5).text_color(t.muted).child(item.word))))
      .when(Boolean(item.on), (el) => el.child(icon("check", 12, t.muted)))
      .when(Boolean(item.key), (el) => el.child(div().flex_none().text_size(11.5).text_color(list ? t.foreground : t.muted).child(item.key)))]);
  }

  // The View button, with its menu right below it.
  viewButton(t) {
    const open = this.menu?.by === "view";
    const button = div().id("view").size(26).flex_none().flex().items_center().justify_center().rounded(6).cursor_pointer().accessibility_label("Grouping and sorting")
      .when(!open, (el) => el.tooltip("Grouping and sorting")).when(open || this.flat(), (el) => el.bg(t.selected)).hover((s) => s.bg(t.hover))
      .child(icon("view", 14, open || this.flat() ? t.foreground : t.muted));
    return this.popover("view", button, t, () => this.viewMenu()).flex_none();
  }

  // A button with its menu right beside it: below it, or above it at the bottom
  // of a page. A press outside the menu closes it, and the button is outside
  // too: then the same press, which is at the same place, must not open it
  // again. The keyboard stays with the list.
  popover(by, button, t, make, anchor = by === "status" ? "bottom_left" : "top_right", inside = () => this.items(t)) {
    button.on_mouse_down("left", ({ position: p }) => { this.closing = this.menu?.by === by || (this.pressed?.x === p.x && this.pressed?.y === p.y); this.pressed = null; })
      .on_click((_e, cx) => {
        const shut = this.closing || this.menu?.by === by;
        this.closing = false;
        this.pressed = null; // the next press can be at the same place
        this.menu = null;
        this.list.focus();
        if (!shut) make(cx);
        cx.notify();
      });
    return Popup.new(`${by}-menu`, button).min_w(0).anchor(anchor).when(this.menu?.by === by, (el) => el.content(this.menuBox(by, anchor.startsWith("bottom"), t, inside())));
  }

  menuBox(by, up, t, children) {
    return v_flex().id("menu").w(by === "labels" ? 236 : 268).when(up, (el) => el.mb(4)).when(!up, (el) => el.mt(4)).p(4).rounded(9).border_1().border_color(t.input).bg(t.popover).shadow_md().text_color(t.foreground).on_mouse_down("left", stop)
      .on_scroll_wheel((_e, cx) => cx.stop_propagation()) // or the list behind it moves
      .on_mouse_down_out((e, cx) => { if (this.menu?.by !== by) return; this.pressed = e.position; this.menu = null; cx.notify(); })
      .children(children);
  }

  // The menus of `t` and `w`: a field to find something, and what there is.
  pickBox(t) {
    const { kind, field } = this.picking;
    const none = div().px(9).py(5).text_size(11.5).text_color(t.muted).child(kind === "labels" ? "Type a name to make a label" : "No open task it could wait for");
    return [
      h_flex().flex_none().px(9).pb(4).items_center().border_b(1).border_color(t.border).child(Input.new(field).flex_1().text_size(12.5)),
      v_flex().id("items").max_h(Math.min(240, Math.max(96, (this.height || 600) * 0.4))).min_h(0).overflow_y_scrollbar().track_scroll(this.pickScroll).pt(2).children(this.menu.items.length ? this.items(t) : [none]),
    ];
  }

  // At its row: below it, or above it near the bottom.
  pickPopup(row, t) {
    const { by } = this.menu;
    let before = this.range.above; // it is in view, so only those in view are added up
    for (let i = this.range.from; i < this.range.to && this.drawn[i] !== row; i++) before += this.range.heights[i];
    const up = before - this.scroll.offset().y > (this.height || 600) / 2;
    return Popup.new(`${by}-menu`, div().w(1).h(0)).absolute().left(gutter(row.depth) + BOX).when(up, (el) => el.top(2)).when(!up, (el) => el.bottom(2)).anchor(up ? "bottom_left" : "top_left")
      .content(this.menuBox(by, up, t, this.pickBox(t)));
  }

  // A label. A press shows only what has it.
  labelPill(id, name, t) {
    const on = this.finding && sameLabel(this.query.value().trim(), `#${name}`);
    return div().id(id).max_w(PILL).flex_none().px(6).rounded(8).border_1().border_color(on ? t.accent : t.border).text_size(11).line_height("14px").text_color(on ? t.foreground : t.muted).cursor_pointer()
      .tooltip(on ? "Show all again" : `Show only ${name}`).hover((s) => s.text_color(t.foreground).bg(t.hover))
      .on_mouse_down("left", stop).on_click((_e, cx) => { cx.stop_propagation(); this.only(cx, name); cx.notify(); })
      .child(div().truncate().child(name));
  }

  // As many of a row's labels as its second line has room for, and a count.
  // `used`: what else is on it.
  rowLabels(row, labels, used, t) {
    if (!labels.length) return [];
    const { shown, rest } = fitLabels(labels, this.across(row) - 16 - used);
    return [
      ...shown.map((name, i) => this.labelPill(`label-${row.id}-${i}`, name, t)),
      ...(rest.length ? [div().id(`labels-${row.id}`).flex_none().text_color(t.muted).tooltip(rest.join(", ")).child(`+${rest.length}`)] : []),
    ];
  }

  // A small button on a page, with the menu of `t` or `w` at it.
  pickButton(kind, label, tip, t, make) {
    const open = this.menu?.by === kind && this.picking?.at === "page";
    const button = h_flex().id(kind).h(18).flex_none().px(6).items_center().rounded(8).cursor_pointer().text_size(11.5).text_color(t.muted)
      .when(!open, (el) => el.tooltip(tip)).when(open, (el) => el.bg(t.selected)).hover((s) => s.bg(t.hover).text_color(t.foreground))
      .child(label);
    return this.popover(kind, button, t, make, "top_left", () => this.pickBox(t)).flex_none();
  }

  // All of a task's labels, on its page, and the button that changes them. So
  // long as it waits for nothing, the button for that is here too.
  labelLine(task, t) {
    const labels = this.labelsOf(task);
    return h_flex().flex_wrap().gap(5).items_center().pt(3)
      .children(labels.map((name, i) => this.labelPill(`label-${i}`, name, t)))
      .child(this.pickButton("labels", labels.length ? "Change labels" : "Add labels", "Labels  t", t, (cx) => this.tag(cx, task.id)))
      .when(!blocked(task) && !isDone(task), (el) => el.child(this.pickButton("waits", "Wait for a task", "Waits for another task  w", t, (cx) => this.waitMenu(cx, task.id))));
  }

  // What it waits for and what it holds up, each a way to the other task.
  waitLines(task, t) {
    const go = (id) => (cx) => this.go(cx, { open: id, task: id });
    const line = (what, ids, prefix, ...more) => h_flex().flex_wrap().gap(6).pt(3).items_center().text_size(12).line_height("17px").text_color(t.muted)
      .child(div().flex_none().child(what))
      .children(ids.map((id) => this.link(`${prefix}-${id}`, this.called(id), t, go(id))))
      .children(more);
    const held = this.holdsUp(task.id);
    return [
      ...(blocked(task) ? [line("Waits for", task.blocked_by, "need", this.pickButton("waits", "Change", "Waits for another task  w", t, (cx) => this.waitMenu(cx, task.id)))] : []),
      ...(held.length ? [line("Holds up", held, "holds")] : []),
    ];
  }

  ghost(t) {
    const { at, id, moving } = this.drag;
    if (!at) return null;
    const room = Math.max(120, Math.min(280, at.width * 0.8));
    return h_flex().absolute().left(Math.max(6, Math.min(at.x + 14, at.width - room - 6))).top(Math.min(at.y + 14, at.height - 34)).max_w(room).h(30).px(10).gap(8).items_center().rounded(8).border_1().border_color(t.input).bg(t.background).shadow_lg()
      .child(div().min_w(0).truncate().child(this.get(id).task.title)).when(moving.size > 1, (el) => el.child(this.pill(moving.size, t)));
  }

  body(t) {
    if (this.nothing()) return this.failed(t);
    if (!this.spaces || !this.spaces.some((s) => s.id === this.place.space)) return this.waiting(t);
    const plan = this.place.scope === "plan";
    if (plan && !this.plan()?.groups) return this.waiting(t);
    if (this.textShown()) return this.textBody(t);
    if (this.place.open) return this.reading(t);
    this.pageOf = null;
    const rows = (this.drawn = withDraft(this.rows(), this.edit?.draft));
    if (!rows.length) return this.empty(t);
    const kinds = { [ASKS]: (row) => this.group(row, t, row === rows[0]), group: (row) => this.group(row, t, row === rows[0]), more: (row) => this.more(row, t), add: (row) => this.newLine(row.space, this.place.scope === "space" ? "New task" : `New task in ${this.spaces.find((s) => s.id === row.space)?.name}`, t), space: (row) => this.space(row, t, row === rows[0]), head: (row) => this.head(row, t, row === rows[0]), draft: (row) => this.draftRow(row, t), plan: (row) => this.planRow(row, t), task: (row) => this.task(row, t) };
    const draw = (row) => kinds[row.kind](row);
    this.lit = new Set(this.marked());
    this.markNew(this.rows()); // kept, unlike the ones with a draft
    let range = this.view(rows, 300);
    const target = this.target ? rows.findIndex((r) => r.id === this.target) : -1;
    this.target = null;
    if (target >= 0) {
      if (target < range.from || target >= range.to) {
        const top = range.heights.slice(0, target).reduce((a, b) => a + b, 0);
        // It lands at the bottom when it is further down, and else at the top.
        const height = this.scroll.viewport_size().height || 600;
        range = this.view(rows, 120, Math.max(0, target >= range.to ? top + range.heights[target] - height : top));
      }
      this.scroll.scroll_to_item(target - range.from + 1);
    }
    this.range = range;
    return v_flex().id("rows").flex_1().min_h(0).on_drop((e, cx) => this.dropped(e, cx)).pt(4).overflow_y_scrollbar().track_scroll(this.scroll)
      .on_scroll_wheel((e, cx) => { if (this.menu?.picking) this.closePick(cx); this.scrolled(cx, e.delta.y); })
      .child(div().h(range.above).flex_none()).children(rows.slice(range.from, range.to).map(draw)).child(div().h(range.below).flex_none())
      .child(v_flex().id("rest").flex_1().min_h(70).when(Boolean(this.drag?.on), (el) => el.on_mouse_move((e, cx) => this.dragOver(e, cx, null)))
        .on_mouse_down("left", (e, cx) => {
          this.list.focus();
          if (e.click_count === 2 && !plan) this.draft(cx, { space: this.flat() ? this.place.space : rows.at(-1).space, parent: null, after: null });
          cx.notify();
        })
        .children([this.another(rows, t)].filter(Boolean))
        .when(plan && !this.finding, (el) => el.child(h_flex().pl(LEAD + BOX + GAP).py(10).text_size(12).child(this.link("finished", `${this.planDone ? "Hide" : "Show"} finished rows`, t, () => this.toggleDone(true))))));
  }

  // Where the plan on screen comes from.
  file(t) {
    const { file, branch } = this.plan();
    return h_flex().h(27).flex_none().pl(16).pr(14).pt(4).gap(6).items_center().text_size(11.5).text_color(t.muted).child(icon("text", 11, t.muted))
      .child(div().flex_1().min_w(0).truncate().child(`${file} on ${branch}`)).child(div().flex_none().text_color(t.dim).child("read-only"));
  }

  sized({ width, height }) {
    this.height = height;
    if (width !== this.width) this.heights.clear(); // titles wrap anew
    this.width = width;
    this.fit(NAME, "Tasks", width, WIDTH);
  }

  // A split gives a new pane half of the room, which is more than it needs. The
  // border between it and the pane it was split `from` is that one's right one.
  // Its own right one, if it has any, is somebody else's.
  fit(mod, name, width, wanted) {
    const { [this.tab()]: from, ...others } = shared(`${mod}.fit`) ?? {};
    const pane = this.pane(mod);
    if (from === undefined || !pane) return; // null: from no pane that is known
    setShared(`${mod}.fit`, others); // one in another tab does it when you get there
    if (name) run("pane.rename", { pane, name });
    const spare = Math.round(width / this.zoom() - wanted);
    if (spare > 40) run("pane.resize", { direction: "right", pane: from ?? pane, px: spare });
  }

  render(cx) {
    this.drawnAt = Date.now();
    this.onDraw?.();
    this.tick(cx);
    const view = this.scene(cx);
    this.fetchLacking(cx);
    return view;
  }

  scene(cx) {
    this.awaited(cx);
    const { painted } = this;
    if (painted) cx.timer.after(PAINT, () => painted());
    this.painted = null;
    const t = theme();
    return v_flex().id("herdbook").on_size_change((size, cx) => { this.sized(size); cx.notify(); }).size_full().min_h(0).overflow_hidden().bg(t.background).text_color(t.foreground).text_size(13).track_focus(this.list)
      .on_key_down((e, cx) => this.key(e, cx))
      .on_mouse_down("back", (_e, cx) => this.travel(cx, "back")).on_mouse_down("forward", (_e, cx) => this.travel(cx, "forward"))
      .child(this.header(t))
      .when(!this.place.open && !this.textShown(), (el) => el.child(this.tabs(t))) // they are the list's
      .children([this.notice(t, this.warning(t))].filter(Boolean))
      .when(this.finding && !this.textShown(), (el) => el.child(h_flex().h(34).flex_none().px(12).gap(8).items_center().border_b(1).border_color(t.border).child(icon("search", 13, t.muted)).child(Input.new(this.query).flex_1().text_size(13)).child(this.iconButton("unfilter", "close", "Show all  esc", t, () => this.unfilter()))))
      .when(Boolean(this.place.scope === "plan" && !this.place.open && this.spaces && this.plan()?.groups), (el) => el.child(this.file(t)))
      .child(div().id("body").relative().flex().flex_col().flex_1().min_h(0)
        // Dragging the scrollbar sends no event of its own.
        .on_window_mouse_move((e, cx) => { if (this.drag) this.dragTo(e, cx); else if (e.pressed_button === "left") this.scrolled(cx); })
        .on_window_mouse_up("left", (_e, cx) => { if (this.drag) this.drop(cx); else this.scrolled(cx); })
        .child(this.body(t))
        .when(Boolean(this.drag?.on && this.drag.at && !this.drag.out), (el) => el.child(this.ghost(t)))
        .when(Boolean(this.menu && !this.menu.by), (el) => el.child(this.sheet(t))))
      .child(this.foot(t));
  }
}

Object.assign(Herdbook.prototype, historyMethods, textMethods, wholeMethods, awayMethods);
