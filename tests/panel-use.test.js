// Uses the panel as a person would, with the real command behind it and
// stand-ins for Herdr. Needs a development build: mise run build.
import { test, before, beforeEach, mock } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { BIN, DIR } from "./host/use.js";
const { focus, handle } = await import("./host/gpui.js");
const { host } = await import("./host/herdr.js");
const { default: Panel } = await import("../mods/herdbook/main.js");

// Like Herdr's, a cx is good for the call it was made for, and a spawned one
// until its function is through. Kept and used later, it throws.
const drawing = { notify() {} };
function context() {
  let live = true;
  const use = (f) => (...args) => {
    if (!live) throw new TypeError("cx is no longer valid: it was captured during an earlier call and used later");
    return f(...args);
  };
  const own = {
    notify: use(() => drawing.notify()), stop_propagation: use(() => {}), focus_handle: use(handle),
    spawn: use((f) => {
      const inner = context();
      const p = Promise.resolve(f(inner.cx));
      p.catch((e) => { failed ??= e; }).finally(inner.end);
      return p;
    }),
    timer: {
      after: use((ms, f) => { const t = setTimeout(() => f(now()), ms); t.unref(); return { cancel: () => clearTimeout(t) }; }),
      every: use((ms, f) => { const t = setInterval(() => f(now()), ms); t.unref(); return { cancel: () => clearInterval(t) }; }),
    },
  };
  return { cx: own, end: () => { live = false; } };
}
// For one call: it ends before anything that call awaits goes on.
function now() {
  const { cx, end } = context();
  queueMicrotask(end);
  return cx;
}
Object.defineProperty(focus, "cx", { get: now });
let failed;
let panel;
const cli = (...args) => execFileSync(BIN, ["--dir", DIR, "--json", "--as", "auth/builder", ...args], { encoding: "utf8" });

// Draws until nothing is running any more.
async function settle() {
  for (let i = 0; i < 3; i++) {
    panel.render(now());
    while (panel.busy || [...panel.plans.values()].some((p) => p.reading) || [...panel.texts.values()].includes(null)) await new Promise((go) => setTimeout(go, 2));
    await new Promise((go) => setImmediate(go));
  }
  if (failed) { const e = failed; failed = null; throw e; }
}
const KEYS = { "?": "shift-/" };
async function press(...chords) {
  for (const k of chords) {
    panel.key({ key: k, keystroke: KEYS[k] ?? k, key_char: KEYS[k] ? k : undefined, modifiers: {} }, now());
    await settle();
  }
}
const drawn = (id) => {
  let found = null;
  const walk = (el) => { if (typeof el !== "object") return; if (el.id_ === id) found ??= el; el.kids.forEach(walk); };
  walk(panel.render(now()));
  return (last = found);
};
let last; // what was drawn last, without drawing again
async function click(id, event = {}) {
  const el = drawn(id);
  assert.ok(el?.on.on_click, `${id} can be clicked`);
  el.on.on_click({ click_count: 1, modifiers: {}, ...event }, now());
  await settle();
}
const words = () => { let out = ""; const walk = (el) => (typeof el === "object" ? el.kids.forEach(walk) : (out += `${el} `)); walk(panel.render(now())); return out; };
// The list as text: "a (b (c)) d*" where * is the selected one.
const picture = (scope = "auth") => {
  const draw = (tasks) => tasks.map((t) => `${t.status === "done" ? "x" : t.status === "doing" ? "/" : ""}${t.title}${t.id === panel.place.task ? "*" : ""}${t.kids.length ? ` (${draw(t.kids)})` : ""}`).join(" ");
  return draw(JSON.parse(cli("list", "--all")).spaces.find((s) => s.name === scope).tasks);
};
const id = (title) => panel.rows().find((r) => r.task?.title === title || r.name === title)?.id;

before(() => {
  host.spaces = [{ id: "s1", name: "tide", machine: null, active: false }, { id: "s2", name: "auth", machine: null, active: true }, { id: "s3", name: "docs", machine: null, active: false }, { id: "s4", name: "other", machine: null, active: false }];
  host.shared["space-hierarchy"] = { "": { parents: { s2: "s1", s3: "s1" } } };
});
beforeEach(async () => {
  for (const s of fresh()) for (const t of s.tasks) cli("remove", t.id);
  host.spaces.forEach((s) => (s.active = s.id === "s2"));
  Object.assign(host, { slow: 0, missing: false, full: false, calls: [], ran: [], panes: [], waiting: [], watchers: [] });
  localStorage.setItem("scope", '"space"');
  panel = new Panel();
  panel.init(null, now());
  panel.list.focus();
  await settle();
});
const fresh = () => JSON.parse(cli("list", "--all")).spaces;
const type = async (text) => { panel.field.type(text); await settle(); };

test("typing tasks one after the other, nesting on the way", async () => {
  await press("enter");
  await type("One\nTwo\n\tKid\nKid 2\n");
  assert.equal(picture(), "One Two (Kid Kid 2*)");
  await type("\n"); // an empty one steps out
  await type("Three\n");
  await press("escape");
  assert.equal(picture(), "One Two (Kid Kid 2) Three*");
  assert.equal(panel.edit, null);
  assert.ok(panel.list.is_focused());
});

test("what is typed while a task is saving isn't lost", async () => {
  await press("enter");
  host.slow = 300;
  panel.field.type("One\nTw");
  await new Promise((go) => setTimeout(go, 230));
  assert.match(words(), /Saving/);
  panel.field.type("o\n\tThree\nFo");
  cli("--space", "s2", "add", "From the agent");
  await settle();
  assert.equal(panel.field.value(), "Fo");
  const mine = () => picture().replace(/ ?From the agent ?/, ""); // it may come before or after
  assert.equal(mine(), "One Two (Three*)");
  await type("ur\n");
  await press("escape");
  assert.equal(mine(), "One Two (Three Four*)");
});

test("a new task can be worked on before it is saved", async () => {
  host.slow = 100;
  await press("enter");
  panel.field.type("One\nTwo\n");
  for (const keystroke of ["escape", "tab", "p", "space"]) panel.key({ keystroke, modifiers: {} }, now());
  await settle();
  assert.equal(picture(), "One (xTwo*)");
  assert.equal(panel.at().task.importance, "high");
});

test("clicking away keeps what was typed, escape doesn't", async () => {
  await press("enter");
  panel.field.type("Kept");
  panel.list.focus();
  await settle();
  assert.equal(picture(), "Kept*");
  assert.equal(panel.edit, null);
  await press("enter");
  panel.field.type("Dropped");
  await press("escape");
  await press("e");
  assert.equal(panel.field.value(), "Kept");
  panel.field.paste(" and\npasted");
  await type("\n");
  assert.equal(picture(), "Kept and pasted*");
});

const reread = async () => { host.watchers.splice(0).forEach((go) => go([`${DIR}/herdbook.db`])); await new Promise((go) => setTimeout(go, 5)); await settle(); };

test("moving, finishing and undoing", async () => {
  for (const t of ["A", "B", "C"]) cli("--space", "s2", "add", t);
  await reread();
  panel.select(id("B"));
  await press("tab");
  assert.equal(picture(), "A (B*) C");
  await press("alt-down");
  assert.equal(picture(), "A B* C", "past its parent");
  await press("alt-down", "alt-up", "alt-up");
  assert.equal(picture(), "B* A C");
  await press("space");
  assert.equal(picture(), "xB* A C");
  await press("space", "s", "p");
  assert.equal(picture(), "/B* A C");
  assert.equal(panel.at().task.importance, "high");
  await press("cmd-z");
  assert.equal(panel.at().task.importance, "normal");
  assert.match(words(), /Undid: Make “B” high importance Redo/);
  await press("shift-cmd-z");
  assert.equal(panel.at().task.importance, "high");
  await press("alt-cmd-z");
  assert.equal(picture(), "A B* C", "the whole run, but nothing of the agent's");
  await press("backspace");
  assert.equal(picture(), "A C*");
  await press("cmd-z");
  assert.equal(picture(), "A B* C", "and what comes back is selected");
});

test("an agent's change shows up and moves nothing", async () => {
  cli("--space", "s2", "add", "Mine");
  await reread();
  panel.select(id("Mine"));
  await press("enter");
  panel.field.type("Half a ti");
  cli("--space", "s2", "add", "From the agent");
  await reread();
  assert.equal(panel.field.value(), "Half a ti");
  assert.ok(id("From the agent"));
  await type("tle\n");
  await press("escape");
  assert.equal(picture(), "Mine Half a title* From the agent");
});

// A change while the panel only waits: it is drawn when it asks to be, as in Herdr.
async function until(text, ms = 2000) {
  const end = Date.now() + ms;
  let wanted = true;
  const before = drawing.notify;
  drawing.notify = () => { wanted = true; };
  try {
    while (Date.now() < end) {
      if (wanted) { wanted = false; if (text.test(words())) return true; }
      await new Promise((go) => setTimeout(go, 5));
    }
    return false;
  } finally { drawing.notify = before; }
}
const heard = () => host.watchers.splice(0).forEach((go) => go([`${DIR}/herdbook.db`]));

test("what another terminal adds shows up, however often and whenever", async () => {
  assert.equal(host.watchers.length, 1, "it listens once it has read the list");
  for (let i = 0; i < 12; i++) { cli("--space", "s2", "add", `From outside ${i}`); if (i % 3 === 0) heard(); }
  heard();
  assert.ok(await until(/From outside 11/));
  assert.equal(panel.rows().length, 12);
  cli("--space", "s2", "add", "Later");
  heard();
  assert.ok(await until(/Later/), "and it goes on listening");
});

test("what is written while the panel starts to listen isn't missed", async () => {
  panel = new Panel();
  panel.init(null, now());
  const listen = host.watchers.push;
  host.watchers.length = 0;
  host.watchers.push = (go) => { host.watchers.push = listen; cli("--space", "s2", "add", "In between"); return host.watchers.push(go); };
  assert.ok(await until(/In between/));
});

test("a watch that ends or is refused loses nothing", async () => {
  cli("--space", "s2", "add", "While it ended");
  mock.timers.enable({ apis: ["Date"], now: Date.now() + 60_000 }); // it had been listening for a minute
  host.watchers.splice(0).forEach((go) => go([]));
  await new Promise((go) => setImmediate(go));
  mock.timers.reset();
  assert.ok(await until(/While it ended/, 1000), "read again at once");

  host.full = true;
  heard();
  await new Promise((go) => setTimeout(go, 50));
  cli("--space", "s2", "add", "While there was no room");
  assert.ok(await until(/While there was no room/, 4000), "and every few seconds while there is no room");
});

test("a list that can't be read any more says so, and is tried again", async () => {
  cli("--space", "s2", "add", "Before");
  heard();
  assert.ok(await until(/Before/));
  host.missing = true;
  heard();
  assert.ok(await until(/can't be read/), "the old list doesn't pass for a current one");
  assert.match(words(), /Before/, "and stays");
  host.missing = false;
  cli("--space", "s2", "add", "After");
  assert.ok(await until(/After/, 5000));
});

test("scopes, following the space, and back and forward", async () => {
  cli("--space", "s1", "add", "Top");
  cli("--space", "s2", "add", "Here");
  cli("--space", "s4", "add", "Elsewhere");
  await reread();
  assert.match(words(), /^tide \/ auth This space 1 Project 2 All 3/);
  await press(".");
  assert.deepEqual(panel.rows().map((r) => r.name ?? r.task.title), ["tide", "Top", "auth", "Here", "docs"]);
  await press(".");
  assert.deepEqual(panel.rows().map((r) => r.name ?? r.task.title), ["tide", "Top", "auth", "Here", "other", "Elsewhere"], "without the empty ones");
  await click(`go-${id("other")}`);
  assert.match(words(), /^other This space 1 All 3/);
  await click("back");
  assert.equal(panel.place.scope, "all");
  await press("[", "[");
  assert.match(words(), /^tide \/ auth/);
  await press("]");
  assert.equal(panel.place.scope, "project");
  await press("[");
  await click("up"); // its project's name
  assert.equal(panel.place.scope, "project");
  host.spaces.forEach((s) => (s.active = s.id === "s4"));
  await settle();
  assert.match(words(), /^other Project|^other/);
  await press("[");
  assert.equal(panel.place.space, panel.spaces.find((s) => s.name === "auth").id);
});

test("reading a text, and back", async () => {
  const made = JSON.parse(cli("--space", "s2", "add", "Decide"));
  execFileSync(BIN, ["--dir", DIR, "body", made.id], { input: "# Why\n\nBecause." });
  await reread();
  await click(`text-${made.id}`);
  assert.match(words(), /^auth \/ Task/);
  assert.ok(drawn(`body-${made.id}`));
  await press("escape");
  assert.equal(panel.place.open, null);
  await press("alt-right");
  assert.equal(panel.place.open, made.id);
});

test("dragging", async () => {
  for (const t of ["A", "B", "C"]) cli("--space", "s2", "add", t);
  cli("--space", "s3", "add", "D");
  await reread();
  const bounds = { x: 100, y: 50, width: 360, height: 600 };
  const drag = async (what, over, part, x) => {
    drawn(`task-${id(what)}`).on["on_mouse_down:left"]({ click_count: 1, position: { x: 150, y: 60 }, local_position: { x: 50, y: 10 }, modifiers: {} }, now());
    const move = () => drawn("body").on.on_window_mouse_move({ pressed_button: "left", position: { x: 100 + x, y: 90 }, bounds }, now());
    move();
    const row = drawn(`task-${id(over)}`) ?? drawn(`space-${id(over)}`);
    row.on.on_mouse_move({ local_position: { x, y: 30 * part }, bounds: { ...bounds, height: 30 } }, now());
    move();
    assert.ok(drawn("body"), "drawn while dragging");
    drawn("body").on["on_window_mouse_up:left"]({}, now());
    await settle();
  };
  await drag("C", "A", 0.5, 50);
  assert.equal(picture(), "A (C*) B");
  await drag("B", "C", 0.9, 72);
  assert.equal(picture(), "A (C B*)");
  await drag("B", "C", 0.9, 94);
  assert.equal(picture(), "A (C (B*))", "further right is deeper");
  await drag("B", "A", 0.1, 50);
  assert.equal(picture(), "B* A (C)");
  await press("cmd-z", ".");
  await drag("A", "docs", 0.9, 50);
  assert.equal(picture("docs"), "A* (C (B)) D");
  // A click without moving drags nothing.
  drawn(`task-${id("A")}`).on["on_mouse_down:left"]({ click_count: 1, position: { x: 150, y: 60 }, local_position: { x: 50, y: 10 }, modifiers: {} }, now());
  drawn("body").on["on_window_mouse_up:left"]({}, now());
  assert.equal(panel.drag, null);
});

test("assigning and moving with the menus", async () => {
  cli("--space", "s2", "add", "A");
  await reread();
  panel.select(id("A"));
  await press("a", "down");
  assert.match(words(), /Assign to You auth\/builder Nobody/);
  await press("enter");
  assert.equal(panel.at().task.assignee, "auth/builder");
  await press("a", "up", "enter");
  assert.equal(panel.at().task.assignee, null);
  await press("m", "enter");
  assert.equal(picture("tide"), "A");
  await press("?");
  assert.match(words(), /Nest and un-nest/);
  await press("escape");
  assert.equal(panel.menu, null);
});

test("folding, hiding and filtering", async () => {
  await press("enter");
  await type("A\n\tB\n\tC\n");
  await press("escape");
  await press("left", "left");
  assert.equal(panel.at().task.title, "B");
  assert.equal(panel.rows().length, 2, "C is folded away");
  await press("left", "left", "right", "right");
  assert.equal(panel.at().task.title, "B");
  await press("space", "d");
  assert.equal(panel.at().task.title, "A");
  assert.deepEqual(panel.rows().map((r) => r.task.title), ["A"]);
  await press("d", "/");
  panel.query.type("c");
  await settle();
  assert.deepEqual(panel.rows().map((r) => r.task.title), ["A", "B", "C"]);
  panel.query.type("zz");
  await settle();
  assert.match(words(), /No task matches/);
  await press("escape");
  assert.equal(panel.finding, false);
  assert.ok(panel.list.is_focused());
});

test("a closed space stays, and takes nothing new", async () => {
  cli("--space", "s3", "add", "Left over");
  const all = host.spaces;
  host.spaces = all.filter((s) => s.id !== "s3");
  await press(".");
  await reread();
  assert.match(words(), /docs closed/);
  panel.select(id("Left over"));
  await press("enter");
  assert.equal(panel.edit, null);
  assert.match(words(), /This space is closed/);
  await press("space");
  assert.equal(picture("docs"), "xLeft over*");
  host.spaces = all;
});

test("a project keeps the tasks of its closed top space", async () => {
  cli("--space", "s1", "add", "From the top");
  cli("--space", "s2", "add", "Here");
  const all = host.spaces;
  host.spaces = all.filter((s) => s.id !== "s1");
  await reread();
  assert.match(words(), /^tide \/ auth This space 1 Project 2/);
  await press(".");
  assert.ok(id("From the top"));
  host.spaces = all;
});

test("the key that hides the panel knows where the keyboard is and was", async () => {
  await settle();
  assert.equal(host.shared["herdbook.keyboard"], true);
  assert.equal(host.shared["herdbook.terminal"], "t7");
  await press("/");
  assert.equal(host.shared["herdbook.keyboard"], true, "in a text field too");
  handle().focus(); // somewhere else in the app
  await settle();
  assert.equal(host.shared["herdbook.keyboard"], false);
});

test("hiding the panel saves what is being typed first", async () => {
  host.panes = [{ pane: "p8", tab: "b2", mod: "herdbook" }, { pane: "p9", tab: "b1", mod: "herdbook" }];
  const hide = async () => { host.waiting.splice(0).forEach((go) => go("hide")); await new Promise((go) => setTimeout(go, 5)); };
  const closed = () => host.ran.filter(([name]) => name === "pane.close").map(([, args]) => args.pane);
  await press("enter");
  panel.field.type("Half typed");
  host.slow = 40;
  await hide();
  assert.deepEqual(closed(), [], "still saving");
  await settle();
  assert.equal(picture(), "Half typed*");
  assert.deepEqual(closed(), ["p9"]);

  host.ran = [];
  await press("enter");
  panel.field.type("Refused");
  host.missing = true;
  await hide();
  await settle();
  assert.deepEqual(closed(), [], "it stays, to say what went wrong");
});

test("a long list draws again when its scrollbar is dragged", async () => {
  for (let i = 0; i < 60; i++) panel.spaces.find((s) => s.herdr === "s2").tasks.push({ id: `n${i}`, title: `N ${i}`, body: null, status: "todo", assignee: null, importance: "normal", kids: [] });
  panel.spaces = [...panel.spaces];
  let drawn_ = 0;
  const before = drawing.notify;
  drawing.notify = () => drawn_++;
  const move = (pressed_button) => drawn("body").on.on_window_mouse_move({ pressed_button, position: { x: 1, y: 1 }, bounds: { x: 0, y: 0, width: 360, height: 600 } }, now());
  move("left");
  assert.equal(drawn_, 0, "nothing new in view");
  drawn("body");
  panel.scroll.offset = () => ({ x: 0, y: 1200 });
  const { on } = last;
  on.on_window_mouse_move({ pressed_button: undefined, position: { x: 1, y: 1 }, bounds: {} }, now());
  assert.equal(drawn_, 0, "a pointer passing by");
  on.on_window_mouse_move({ pressed_button: "left", position: { x: 1, y: 1 }, bounds: {} }, now());
  assert.equal(drawn_, 1);
  drawing.notify = before;
  // Jumping draws the view the row lands in, and little more.
  const jump = (to, offset) => {
    panel.scroll.offset = () => ({ x: 0, y: offset });
    panel.heights.clear();
    panel.select(to);
    panel.render(now());
    return [panel.range.from, panel.range.to];
  };
  const [from, to] = jump("n55", 0);
  assert.ok(from <= 56 - 20 && to > 55 && to - from < 34, `${from}–${to}`);
  const [start, end] = jump("n5", 1200);
  assert.ok(start <= 5 && end >= 5 + 20 && end - start < 34, `${start}–${end}`);
});

test("no command, then there is one", async () => {
  host.missing = true;
  panel = new Panel();
  panel.init(null, now());
  await settle();
  assert.match(words(), /isn't installed/);
  host.missing = false;
  await click("again");
  assert.match(words(), /This space 0/);
});

test("a refusal is shown", async () => {
  cli("--space", "s2", "add", "A");
  await reread();
  panel.select(id("A"));
  cli("remove", panel.place.task); // the panel doesn't know yet
  await press("p");
  assert.match(words(), /no task/);
});

// ---- the plan

const PLAN = `# Notes app

## Sign-in

About signing in.

- [x] S1.1 (P1) **Issue tokens.** They last an hour.
- [ ] S1.2 (P1, server) **Rotate tokens.** Keep the old one for a moment.
  - [x] Pick a format
  - [ ] Log the refused ones
- [ ] S1.3 **Drop the cookies.** Needs S1.2.

## Later

- [x] Rename the menu
`;
const git = (dir, ...args) => execFileSync("git", ["-C", dir, "-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", ...args], { env: { PATH: process.env.PATH, GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_SYSTEM: "/dev/null" }, stdio: "pipe" });
function writePlan(dir, text) {
  mkdirSync(join(dir, "docs"), { recursive: true });
  writeFileSync(join(dir, "docs/plan.md"), text);
  git(dir, "add", "-A");
  git(dir, "commit", "-q", "-m", "Plan");
}
// The project of "auth" has a plan while `f` runs.
async function withPlan(f) {
  const dir = mkdtempSync(join(tmpdir(), "herdbook-plan-"));
  const all = host.spaces;
  localStorage.setItem("folded", "[]");
  panel.folded.clear();
  try {
    git(dir, "init", "-q", "-b", "main");
    writePlan(dir, PLAN);
    host.spaces = all.map((s) => (s.id === "s1" ? { ...s, folder: dir } : s.id === "s4" ? { ...s, folder: DIR } : s));
    await settle();
    await look();
    await f(dir);
  } finally {
    host.spaces = all;
    rmSync(dir, { recursive: true, force: true });
  }
}
// As if enough time had passed to look at the plans again.
async function look() { for (const p of panel.plans.values()) p.at = 0; await settle(); }
const titles = () => panel.rows().map((r) => `${"  ".repeat(r.depth)}${r.item?.title ?? r.name ?? r.task.title}${r.id === panel.place.task ? "*" : ""}`);
const key = (k) => panel.rows().find((r) => r.item?.key === k).id;

test("the plan is a tab of its own, and read-only", async () => {
  assert.doesNotMatch(words(), /Plan/, "no tab without a plan");
  await withPlan(async () => {
    cli("--space", "s2", "add", "Mine");
    await reread();
    assert.match(words(), /^tide \/ auth This space 1 Project 1 All 1 Plan 3 /);
    await press(".", ".", ".");
    assert.deepEqual(titles(), ["Sign-in", "Rotate tokens*", "  Log the refused ones", "Drop the cookies"]);
    assert.match(words(), /docs\/plan.md on main read-only/);
    assert.match(words(), /S1.3 waits for S1.2/);
    for (const k of ["space", "s", "e", "tab", "shift-tab", "alt-up", "alt-down", "a", "p", "backspace", "shift-enter"]) {
      panel.note = null;
      await press(k);
      assert.match(words(), /The plan is read-only here/, k);
      assert.ok(!panel.edit && !panel.menu, k);
    }
    assert.equal(picture(), "Mine");
    panel.toggleDone(true);
    assert.equal(panel.target, panel.place.task, "what is selected stays in view");
    await settle();
    assert.deepEqual(titles(), ["Sign-in", "Issue tokens", "Rotate tokens*", "  Pick a format", "  Log the refused ones", "Drop the cookies", "Later", "Rename the menu"]);
    await press("d", "left");
    assert.deepEqual(titles(), ["Sign-in", "Rotate tokens*", "Drop the cookies"]);
    await press("left", "left");
    assert.deepEqual(titles(), ["Sign-in*"]);
    await press("enter", "/");
    panel.query.type("p1");
    await settle();
    assert.deepEqual(titles(), ["Sign-in*", "Issue tokens", "Rotate tokens"], "the filter also finds finished rows and labels");
    panel.select(key("S1.2"));
    await press("escape", "?");
    assert.match(words(), /Make it a task, or go to its task/);
    await press("escape", ".");
    assert.equal(panel.place.scope, "space");
    assert.equal(panel.at().task.title, "Mine", "what was selected among the tasks still is");
    await press("[");
    assert.equal(panel.place.scope, "plan");
    assert.equal(panel.place.task, key("S1.2"));
  });
});

test("reading a row of the plan", async () => {
  await withPlan(async () => {
    await press(".", ".", ".", "o");
    assert.match(words(), /^tide \/ Plan .* Rotate tokens Open · S1.2 · P1, server Sign-in, in docs\/plan.md on main/);
    const body = () => { let found = ""; const walk = (el) => { if (typeof el !== "object") return; if (/^body-/.test(el.id_)) found = el.id_; el.kids.forEach(walk); }; walk(panel.render(now())); return found; };
    assert.match(body(), /S1.2$/);
    assert.match(words(), /Pick a format Log the refused ones/);
    await press("down", "down");
    assert.match(words(), /Drop the cookies Open · S1.3 Sign-in, in docs\/plan.md on main Waits for S1.2/, "it follows the selection");
    await click("need-S1.2");
    assert.equal(panel.place.task, key("S1.2"));
    await press("up");
    assert.match(words(), /3 open, 2 finished/, "a heading can be read too");
    assert.match(body(), /#sign-in$/);
    await press("escape", "escape");
    assert.equal(panel.place.open, null);
    await click(`text-${key("S1.3")}`);
    assert.equal(panel.place.open, key("S1.3"));
  });
});

test("a row becomes a task, and they know each other", async () => {
  await withPlan(async () => {
    cli("--space", "s2", "add", "Mine");
    await reread();
    await press(".", ".", ".", "m");
    assert.match(words(), /Make it a task in auth this space tide docs/);
    await press("enter");
    assert.equal(picture(), "Rotate tokens Mine");
    assert.match(words(), /Made it a task in auth Undo/);
    assert.equal(panel.place.scope, "plan", "you stay where you are");
    assert.ok(drawn(`mine-${key("S1.2")}`));
    assert.equal(drawn(`make-${key("S1.2")}`), null);

    await press("m");
    assert.equal(panel.place.scope, "space");
    assert.equal(panel.at().task.title, "Rotate tokens");
    assert.match(words(), /S1.2 {2}Keep the old one for a moment/, "its line is the plan's");
    await press("s", "o");
    assert.match(words(), /^auth \/ Task .* docs\/plan.md, S1.2 open Show in plan/);
    assert.doesNotMatch(words(), /No text yet/);
    await click("to-plan");
    assert.equal(panel.place.scope, "plan");
    assert.equal(panel.place.task, key("S1.2"));
    await press("o");
    assert.match(words(), /A task in auth, in progress Go to it/);
    await click("to-task");
    assert.equal(panel.at().task.title, "Rotate tokens");

    await press("alt-cmd-z");
    await click("scope-plan");
    assert.equal(drawn(`mine-${key("S1.2")}`), null, "undone");
    // Somebody else was faster.
    cli("--space", "s3", "add", "--repo", panel.plan().from[1], "--plan", "S1.3");
    panel.select(key("S1.3"));
    await press("m", "down", "down", "enter");
    assert.match(words(), /S1.3 is a task already/);
    await reread();
    await click(`mine-${key("S1.3")}`);
    assert.match(words(), /^tide \/ docs/);
  });
});

test("what changes in the plan shows up", async () => {
  await withPlan(async (dir) => {
    await press(".", ".", ".", "m", "enter");
    panel.select(key("S1.3"));
    writePlan(dir, PLAN.replace("- [ ] S1.2", "- [x] S1.2").replace("- [ ] Log", "- [x] Log"));
    await look();
    assert.match(words(), /2 rows are finished in the plan. S1.3 can start/);
    assert.deepEqual(titles(), ["Sign-in", "Drop the cookies*"]);
    assert.equal(picture(), "Rotate tokens", "your own task stays open");
    const calls = host.calls.length;
    await look();
    assert.ok(host.calls.slice(calls).every((args) => args[4] !== "plan" || args.includes("--have")));

    writePlan(dir, "- [ ] Something else\n");
    await look();
    assert.deepEqual(titles(), ["Plan", "Something else*"]);
    await click("scope-space");
    assert.match(words(), /Not in the plan any more/);
    await press("o");
    assert.match(words(), /has no row S1.2. It was renamed or taken out/);
    await press("escape", ".", ".", ".");

    writePlan(dir, "No rows at all\n");
    await look();
    assert.doesNotMatch(words(), /Plan/);
    assert.equal(panel.place.scope, "space");
  });
});

test("the plan tab comes back with its project", async () => {
  await withPlan(async () => {
    await click("scope-plan");
    const to = async (id) => { host.spaces = host.spaces.map((s) => ({ ...s, active: s.id === id })); await settle(); };
    await to("s4");
    assert.equal(panel.place.scope, "space");
    assert.match(words(), /^other This space 0/);
    await to("s3");
    assert.equal(panel.place.scope, "plan");
    assert.match(words(), /^tide This space 0 .* Plan 3/);
    await press("[");
    assert.match(words(), /^other/);
    await press("[");
    assert.equal(panel.place.scope, "plan");

    // It is the tab the panel opens on next time.
    panel = new Panel();
    panel.init(null, now());
    panel.list.focus();
    await settle();
    assert.equal(panel.place.scope, "plan");
    assert.equal(titles().length, 4);
  });
});

test("a plan on another machine isn't looked for", async () => {
  const all = host.spaces;
  host.spaces = all.map((s) => ({ ...s, machine: "far", folder: "/srv/app" }));
  host.calls = [];
  await look();
  assert.ok(!host.calls.some((args) => args.includes("plan")));
  host.spaces = all;
});
