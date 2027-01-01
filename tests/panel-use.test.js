// Uses the panel as a person would, with the real command behind it and
// stand-ins for Herdr. Needs a development build: mise run build.
import { test, before, beforeEach, mock } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { BIN, DIR, HOLD, REVEALED, SENT, STUBS } from "./host/use.js";
import { mentioned } from "../mods/herdbook/lib.js";
const { focus, handle } = await import("./host/gpui.js");
const { host } = await import("./host/herdr.js");
const { default: Panel } = await import("../mods/herdbook/main.js");
const { default: Reader } = await import("../mods/herdbook-read/main.js");
const { default: Look } = await import("../mods/herdbook-look/main.js");
const { default: Focus } = await import("../mods/herdbook-focus/main.js");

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
// As the agent "builder" in the terminal t7.
const ask = (title, ...more) => JSON.parse(execFileSync(BIN, ["--dir", DIR, "--json", "--space", "s2", "ask", title, ...more], { encoding: "utf8", env: { ...process.env, HC_TERMINAL_ID: "t7" } })).id;
const task = (id) => { let found; const walk = (t) => { if (t.id === id) found = t; t.kids.forEach(walk); }; fresh().forEach((s) => s.tasks.forEach(walk)); return found; };

// Draws until nothing is running any more.
async function settle() {
  for (let i = 0; i < 3; i++) {
    panel.render(now());
    while (panel.busy || panel.txt?.doc?.asking || panel.hist?.reading || panel.menu?.loading || [...panel.plans.values()].some((p) => p.reading) || [...panel.texts.values()].includes(null)) await new Promise((go) => setTimeout(go, 2));
    await new Promise((go) => setImmediate(go));
  }
  if (failed) { const e = failed; failed = null; throw e; }
}
const KEYS = { "?": "shift-/", "{": "shift-[", "}": "shift-]" };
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
// A title with a number in front is drawn word by word, each with its blank.
const words = () => { let out = ""; const walk = (el) => (typeof el === "object" ? el.kids.forEach(walk) : (out += `${String(el).replace(/(?<=\S) $/, "")} `)); walk(panel.render(now())); return out; };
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
  rmSync(HOLD, { force: true });
  for (const s of fresh()) for (const t of s.tasks) cli("remove", t.id);
  host.spaces.forEach((s) => (s.active = s.id === "s2"));
  Object.assign(host, { pick: () => null, slow: 0, missing: false, deaf: false, full: false, calls: [], ran: [], panes: [], waiting: [], watchers: [], overlays: [], columns: 160, props: {}, home: null, focused: null, layout: null });
  for (const key of ["open", "unsent", "remarks", "held", "wish", "writing", "fit", "marks"]) delete host.shared[`herdbook.${key}`];
  localStorage.setItem("scope", '"space"');
  localStorage.setItem("text", "null");
  rmSync(join(DIR, "herdbook/drafts"), { recursive: true, force: true });
  for (const [key, value] of [["byStatus", false], ["sort", "importance"], ["lift", true], ["hideDone", false], ["folded", []]]) localStorage.setItem(key, JSON.stringify(value));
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

// ---- what is new

// As the agent does it, in the space on screen.
const theirs = (title, ...more) => JSON.parse(cli("--space", "s2", "add", title, ...more)).id;
const yours = (...args) => JSON.parse(execFileSync(BIN, ["--dir", DIR, "--json", "--as", "you", ...args], { encoding: "utf8" })).id;
const isNew = (id) => Boolean(task(id).new);
// Long enough to have looked at what is selected.
const rested = async () => { await new Promise((go) => setTimeout(go, 900)); await settle(); };
// What a row shows at its left.
const mark = (id) => { const el = drawn(`new-${id}`); return !el ? "" : el.$opacity === 0 ? "faded" : "$border" in el ? "ring" : "dot"; };
const clickRow = async (id) => {
  drawn(`task-${id}`).on["on_mouse_down:left"]({ click_count: 1, position: { x: 150, y: 60 }, local_position: { x: 50, y: 10 }, modifiers: {} }, now());
  panel.drag = null; // let go
  await settle();
};

test("what an agent adds has a dot, what you type hasn't", async () => {
  const a = theirs("Theirs");
  await reread();
  await press("enter");
  await type("Mine\n");
  await press("escape");
  assert.equal(mark(a), "dot");
  assert.equal(mark(id("Mine")), "");
  assert.match(words(), /1 new/);
  assert.equal(drawn(`new-${a}`).$absolute, true, "it takes no room, so no line moves");
});

test("passing a task with an arrow key isn't looking at it, resting on it is", async () => {
  const [a, b, c] = ["A", "B", "C"].map((t) => theirs(t));
  await reread();
  await press("down", "down", "up", "down", "up");
  assert.deepEqual([a, b, c].map(isNew), [true, true, true]);
  assert.equal(panel.place.task, b);
  await rested();
  assert.deepEqual([a, b, c].map(isNew), [true, false, true]);
  // The dot goes when you move on.
  assert.equal(mark(b), "dot");
  assert.match(words(), /3 new/);
  await press("down");
  assert.equal(mark(b), "faded");
  assert.match(words(), /2 new/);
});

test("being selected while you type elsewhere isn't being looked at", async () => {
  const a = theirs("A");
  await reread();
  focus.now = null; // the keyboard is in the terminal
  await settle();
  await rested();
  assert.equal(panel.place.task, a);
  assert.ok(isNew(a));
  panel.list.focus();
  await settle();
  await rested();
  assert.ok(!isNew(a));
});

test("a task you click, open or change has been looked at", async () => {
  const [a, b, c, d] = ["A", "B", "C", "D"].map((t) => theirs(t));
  await reread();
  focus.now = null;
  await clickRow(b);
  assert.ok(!isNew(b));
  panel.select(c);
  await press("o");
  assert.equal(panel.place.open, c);
  assert.ok(!isNew(c));
  await press("escape");
  panel.select(d);
  await press("space");
  assert.ok(!isNew(d));
  assert.ok(isNew(a), "the others are as they were");
});

test("marking one as seen writes once, and nothing reads in circles", async () => {
  const a = theirs("A");
  await reread();
  focus.now = null;
  host.calls = [];
  await clickRow(a);
  await clickRow(a);
  await reread();
  await reread();
  assert.equal(host.calls.filter((args) => args.includes("seen")).length, 1);
  assert.ok(host.calls.length <= 4, `${host.calls.length} commands`);
});

test("u goes to what is new, into folded places and other projects", async () => {
  const top = yours("--space", "s2", "add", "Uploads");
  const inside = theirs("Deep", "--under", top);
  const far = JSON.parse(cli("--space", "s4", "add", "Far")).id;
  await reread();
  panel.fold(top, true);
  panel.select(top);
  await settle();
  assert.equal(mark(top), "ring");
  assert.equal(mark(inside), "", "it isn't listed");
  assert.match(words(), /2 new/);
  await press("u");
  assert.equal(panel.place.task, inside, "this project's come first");
  assert.equal(mark(inside), "dot");
  assert.equal(mark(top), "faded");
  await press("u");
  assert.equal(panel.place.task, far);
  assert.equal(panel.place.scope, "all");
  assert.ok(!isNew(inside) && !isNew(far));
  await press("up", "u");
  assert.match(words(), /Nothing new/);
});

test("⇧U marks all as seen, and only its own Undo brings them back", async () => {
  const [a, b] = ["A", "B"].map((t) => theirs(t));
  await reread();
  await press("shift-u");
  assert.ok(!isNew(a) && !isNew(b));
  assert.match(words(), /Marked 2 as seen/);
  assert.doesNotMatch(words(), /\d new/);
  await press("cmd-z");
  assert.ok(!isNew(a) && !isNew(b), "what you saw isn't history");
  await press("shift-u");
  assert.match(words(), /Nothing new/);
  cli("--space", "s2", "add", "C");
  await reread();
  await press("shift-u");
  await click("unsee");
  assert.match(words(), /1 new/);
});

test("undoing a run brings back the dots that went out during it", async () => {
  const a = theirs("A");
  await reread();
  await press("enter");
  await type("Stray\n");
  await press("escape");
  await clickRow(a);
  assert.ok(!isNew(a));
  await press("alt-cmd-z");
  assert.ok(isNew(a));
});

test("the count says who added what, where and when, and goes there", async () => {
  const a = theirs("A");
  ask("How long?", "-o", "A day", "-o", "A week");
  await reread();
  await click("new");
  assert.match(words(), /How long\? builder asks · auth · just now .*A builder · auth · just now .*Mark all as seen ⇧U/);
  await click("item-1");
  assert.equal(panel.place.task, a);
  assert.equal(panel.menu, null);
  assert.ok(!isNew(a));
});

test("a question an agent shows you has been looked at, another task hasn't", async () => {
  const q = ask("How long?", "-o", "A day", "-o", "A week");
  const a = theirs("A");
  await reread();
  host.panes = PANES;
  focus.now = null;
  assert.equal(await point(a), "shown");
  assert.ok(isNew(a));
  assert.equal(await point(q), "shown");
  assert.ok(!isNew(q));
});

test("in the pane beside, a click or staying there is looking at it, following the list isn't", async () => {
  const list = panel;
  host.panes = [...PANES, BESIDE];
  const a = theirs("A");
  const b = theirs("B");
  await reread();
  focus.now = null; // the keyboard is with the agent
  list.select(a);
  await settle();
  const pane = (panel = new Reader());
  panel.init(null, now());
  await settle();
  assert.match(words(), /^tide \/ auth A Added/);
  await rested();
  assert.ok(isNew(a), "it only followed the list there");
  panel.list.focus();
  await settle();
  await rested();
  assert.ok(!isNew(a), "the keyboard stayed on it");
  focus.now = null;
  panel = list;
  list.select(b);
  await settle();
  panel = pane;
  await settle();
  assert.ok(isNew(b));
  drawn("herdbook-read").on["on_mouse_down:left"]({}, now());
  await settle();
  assert.ok(!isNew(b), "clicked");
});

// ---- from group to group

const selected = () => panel.at()?.task.title ?? panel.rows().find((r) => r.id === panel.place.task)?.name;

test("{ and } go from group to group, and the heading stays in sight on the way up", async () => {
  for (const [space, title] of [["s1", "Top"], ["s2", "One"], ["s2", "Two"], ["s4", "Else"]]) cli("--space", space, "add", title);
  await reread();
  await press(".", ".");
  panel.select(id("Two"));
  await press("{");
  assert.equal(selected(), "One", "to the top of this group first");
  await press("{");
  assert.equal(selected(), "Top");
  assert.equal(panel.scroll.asked.at(-1), 1, "the list scrolls to its heading, which is the first row");
  await press("{");
  assert.equal(selected(), "Top", "there is none before");
  await press("}", "}", "}");
  assert.equal(selected(), "Else");
  panel.fold(id("auth"), true);
  await press("{");
  assert.equal(selected(), "auth", "folded, so its heading");
  cli("start", id("Else"));
  await reread();
  await press("v"); // by status: what is in progress, then what is to do
  panel.select(panel.rows().findLast((r) => r.kind === "task").id);
  const todo = panel.rows().filter((r) => r.group === "by:todo" && r.kind === "task").map((r) => r.task.title);
  await press("{");
  assert.equal(selected(), todo[0]);
  await press("{");
  assert.equal(selected(), "Else");
  await press("}");
  assert.equal(selected(), todo[0]);
  await press("?");
  assert.match(words(), /Previous and next group\s+\{\s+\}/);
});

test("{ and } go from heading to heading in the plan, also from the pane", async () => {
  const list = panel;
  await withPlan(async () => {
    await press(".", ".", ".", "d", "}");
    assert.equal(titles().at(-1), "Rename the menu*");
    await press("{");
    assert.equal(panel.place.task, key("S1.1"));
    await press("?");
    assert.match(words(), /Previous and next heading\s+\{\s+\}/);
    await press("escape", "d"); // hiding them again: it is remembered
  });
  host.panes = [...PANES, BESIDE];
  panel = new Reader();
  panel.init(null, now());
  await settle();
  panel.list.focus();
  host.ran = [];
  await press("{", "}");
  assert.deepEqual(host.ran, [["herdbook.key {"], ["herdbook.key }"]]);
  panel = list;
});

// Where a row's surface starts, its arrow, and what it says. Each in px from the
// left edge of the panel.
const measure = (outer, id, depth = 0) => {
  const [row, arrow] = [drawn(`row-${id}`), drawn(`fold-${id}`)];
  const left = drawn(`${outer}-${id}`).$px;
  const first = row.kids.find((el) => !("$absolute" in el));
  return { left, says: left + 1 + row.$pl - depth * 24, mark: "$w" in first ? first.$w : first.$size + ("$mx" in first ? 2 * first.$mx : 0), ...(arrow && { arrow: arrow.$left - depth * 24, end: arrow.$left + arrow.$size - depth * 24 }) };
};

test("every row starts at the same place, and has its arrow in it", async () => {
  const seen = [];
  const look = () => {
    for (const { kind, id, depth } of panel.rows()) {
      const outer = { task: "task", plan: "plan", space: "space", asks: "head", group: "head", head: "head" }[kind];
      if (!outer) continue;
      const at = measure(outer, id, depth);
      assert.equal(at.left, 5, `${kind} ${id}`);
      assert.equal(at.says, 30, `${kind} ${id}: what it says`);
      assert.equal(at.mark, 14, `${kind} ${id}: the place of its mark, so names start where titles do`);
      if (at.arrow === undefined) continue;
      assert.ok(at.arrow > at.left && at.end < at.says, `${kind} ${id}: the arrow is from ${at.arrow} to ${at.end}`);
      seen.push(`${kind} ${depth}`);
    }
  };
  for (const [space, title] of [["s1", "Top"], ["s2", "One"]]) cli("--space", space, "add", title);
  const top = yours("--space", "s2", "add", "Uploads");
  const under = yours("add", "Large ones", "--under", top);
  yours("add", "Movies", "--under", under);
  ask("Which hash?");
  await reread();
  await press(".", ".");
  look();
  await press("v");
  look();
  await press("v");
  await withPlan(async () => { await press("."); look(); });
  for (const kind of ["space 0", "task 0", "task 1", "asks 0", "group 0", "head 0"]) assert.ok(seen.includes(kind), `${kind}: ${seen}`);
});

// What a row says, from left to right and then the line below. A button by what
// it does, and a fact by its id or its words.
const parts = (id) => {
  const all = (el) => (typeof el === "object" ? [...(el.id_ ? [el.id_] : []), ...el.kids.flatMap(all)] : [el]);
  return all(drawn(`row-${id}`)).filter((x) => x && !String(x).startsWith("svg")).map((x) => String(x).replace(/(?<=\S) $/, ""));
};

test("a number is in the first line of its title, and takes no place in other rows", async () => {
  const question = ask("Which hash?");
  const plain = yours("--space", "s2", "add", "Rotate tokens");
  cli("importance", plain, "low");
  await reread();
  const at = (id, what) => parts(id).findIndex((x) => x === what);
  const number = `#${task(question).ask.num}`;
  const tag = () => drawn(`number-${question}`);
  // What is beside the checkbox: in every row only what it says.
  const beside = (id) => drawn(`row-${id}`).kids.filter((el) => !("$absolute" in el)).length;
  assert.deepEqual([beside(question), beside(plain)], [2, 2]);
  // They wrap together, number first, so a line below starts where the number does.
  const line = (id) => drawn(`row-${id}`).kids.flatMap(function all(el) { return typeof el === "object" ? [el, ...el.kids.flatMap(all)] : []; }).find((el) => el.kids[0]?.id_ === `number-${id}`);
  assert.ok("$flex_wrap" in line(question));
  assert.deepEqual(line(question).kids.slice(1).map((el) => el.kids.join("")), ["Which ", "hash?"]);
  assert.ok(at(question, number) < at(question, `text-${question}`), "it isn't in the line below");
  assert.ok(at(plain, "Rotate tokens") > 0);
  const short = tag().$w;
  panel.get(question).task.ask.num = 128;
  assert.equal(tag().$w, short + 6.5 * (4 - number.length));
  await reread();
  // The buttons are beside the title, and what is always there is at the edge.
  assert.ok(at(plain, "Rotate tokens") < at(plain, `tools-${plain}`));
  // While the title is written, the number stays where it was.
  panel.select(question);
  await press("e");
  assert.equal(parts(question).filter((x) => x === number).length, 1);
  assert.ok(at(question, number) < at(question, `tools-${question}`), "in front of the field");
  await press("escape");
  // A finished title is struck through, and its number isn't.
  yours("answer", question, "sha256");
  await reread();
  assert.deepEqual(line(question).kids.map((el) => "$line_through" in el), [false, true, true]);
});

test("the row that is open in the pane has a straight left edge, which is its bar", async () => {
  const [one, two] = ["One", "Two"].map((title) => yours("--space", "s2", "add", title));
  await reread();
  panel.select(one);
  const shape = (id, outer = "task") => {
    const row = drawn(`row-${id}`);
    const bar = drawn(`${outer}-${id}`).kids.find((el) => el.$absolute && el.$w === 3);
    return { round: !("$rounded_l" in row), glow: outer === "task" ? !("$rounded_l" in drawn(`glow-${id}`)) : true, bar: bar ? [bar.$left, bar.$top, bar.$bottom] : null };
  };
  const plain = { round: true, glow: true, bar: null };
  assert.deepEqual([shape(one), shape(two)], [plain, plain], "nothing is open");
  panel.pair = "here";
  try {
    const { left } = measure("task", one);
    assert.deepEqual(shape(one), { round: false, glow: false, bar: [left, 0, 0] });
    assert.deepEqual(shape(two), plain);
    // A heading is never open there.
    await press("v");
    const head = panel.rows().find((r) => r.kind === "group").id;
    panel.select(head);
    assert.deepEqual(shape(head, "head"), plain);
    await press("v");
  } finally {
    panel.pair = undefined;
  }
});

test("in a narrow panel the facts of a row make room for its title", async () => {
  const long = yours("--space", "s2", "add", "Sign out one of the devices, and say when it was last used");
  const brief = yours("--space", "s2", "add", "Log it");
  for (const id of [long, brief]) { cli("assign", id, "builder"); yours("add", "Step", "--under", id); }
  await reread();
  // Where the count is: beside the buttons, or in the line below.
  const under = (id) => { const all = parts(id); const line = all.findIndex((x) => x === `text-${id}` || x === "to-text"); return line >= 0 && all.indexOf("0/1") > line; };
  panel.sized({ width: 368, height: 600 });
  assert.deepEqual([under(long), under(brief)], [false, false]);
  panel.sized({ width: 250, height: 600 });
  assert.deepEqual([under(long), under(brief)], [true, false], "only where the row gets shorter by it");
  assert.equal(parts(long).filter((x) => x === "who").length, 1);
  // While it is written, what is there stays where it is.
  panel.select(long);
  await press("e");
  panel.field.set_value("Short");
  assert.equal(under(long), true);
  await press("escape");
  panel.sized({ width: 368, height: 600 });
});

test("the mark of something new isn't on an arrow", async () => {
  // The arrow is drawn in the middle half of its icon of 11 px.
  const clear = (id, depth = 0) => {
    const dot = drawn(`new-${id}`);
    const { arrow, end, says } = measure("task", id, depth);
    const left = dot.$left - depth * 24;
    if (arrow !== undefined) assert.ok(left >= (arrow + end) / 2 + 11 / 4 + 1, `${id}: it starts at ${left}`);
    assert.ok(left + dot.$size <= says - 3, `${id}: it isn't on the box either`);
    return [left, dot.$top];
  };
  const top = yours("--space", "s2", "add", "Uploads");
  const deep = theirs("Deep", "--under", top);
  const plain = theirs("Plain");
  await reread();
  panel.fold(top, true);
  await settle();
  assert.equal(mark(top), "ring");
  assert.deepEqual(clear(top), clear(plain), "with an arrow or without, it is at the same place");
  panel.fold(top, false);
  await settle();
  assert.deepEqual(clear(deep, 1), clear(plain), "and as deep as its row");
  // In a heading it follows the name, where nothing moves for it.
  await press(".", ".");
  panel.fold(id("auth"), true);
  await settle();
  assert.equal(mark(id("auth")), "ring");
  assert.notEqual(drawn(`new-${id("auth")}`).$absolute, true);
});

// Herdr stops a drawing that takes too long. There can be hundreds of tasks,
// and any change anywhere draws the panel again.
test("drawing again doesn't go through the tasks again for what is new", async () => {
  const a = theirs("A");
  yours("--space", "s2", "add", "Mine");
  await reread();
  let asked = 0;
  const old = (i) => Object.defineProperty({ id: `old${i}`, title: `Old ${i}`, status: "todo", importance: "normal", ask: null, ...(i % 2 ? { new: { by: "tide/builder", at: i } } : {}) }, "kids", { enumerable: true, get() { asked++; return []; } });
  // In a space of its own, ahead of the others: it isn't on screen, and looking
  // any task up would go through it.
  panel.take([{ id: "elsewhere", name: "elsewhere", herdr: null, parent: null, tasks: Array.from({ length: 300 }, (_, i) => old(i)) }, ...panel.spaces]);
  focus.now = null;
  const twice = () => { asked = 0; panel.render(now()); panel.render(now()); return asked; };
  for (const selected of [a, id("Mine")]) {
    panel.list.focus();
    panel.select(selected);
    panel.render(now());
    assert.match(words(), /151 new/);
    const all = twice();
    // Other parts of a drawing look tasks up too. What is new must add nothing
    // to them, so this is the same drawing without it.
    Object.assign(panel, { rest() {}, newPill: () => [], markNew() {}, newMark: () => [] });
    const without = twice();
    for (const part of ["rest", "newPill", "markNew", "newMark"]) delete panel[part];
    assert.equal(all, without, "what is new went through the tasks again");
  }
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

test("what Herdr forgets holds nothing up", async () => {
  const passed = async (ms) => {
    for (let i = 0; i < 5; i++) await new Promise((go) => setImmediate(go));
    mock.timers.tick(ms);
    for (let i = 0; i < 5; i++) await new Promise((go) => setImmediate(go));
  };
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    host.deaf = true;
    panel.act(now(), () => ["add", "Never"]);
    await passed(39_000);
    assert.equal(panel.busy, 1, "a slow command gets its time");
    await passed(1000);
  } finally { mock.timers.reset(); }
  assert.equal(panel.busy, 0);
  assert.match(panel.note.text, /Herdr didn't say what became of it/);
  host.deaf = false;
  cli("--space", "s2", "add", "After"); // and nobody tells of it
  assert.ok(await until(/After/, 1000), "the list is read again, as it may have been done");
});

// As Herdr does on a busy computer: the command comes back, but what waited for
// it is stopped, and nothing after that runs.
function stopNext() {
  let back = false;
  panel.call = async (...args) => {
    delete panel.call;
    await panel.call(...args);
    back = true;
    return new Promise(() => {});
  };
  return () => back;
}

test("what Herdr stops halfway holds nothing up either", async () => {
  const sleep = setTimeout; // stays real: so does the command
  const wait = async (what) => {
    for (let i = 0; i < 2000 && !what(); i++) await new Promise((go) => sleep(go, 2));
    assert.ok(what(), String(what));
  };
  const [first, second] = ["First", "Second"].map((title) => JSON.parse(cli("--space", "s2", "add", title)).id);
  await reread();
  mock.timers.enable({ apis: ["setTimeout", "Date"], now: Date.now() });
  try {
    const back = stopNext();
    panel.act(now(), () => ["done", first], { id: first });
    panel.act(now(), () => ["done", second], { id: second });
    await wait(back);
    mock.timers.tick(9000);
    await new Promise((go) => setImmediate(go));
    assert.equal(panel.busy, 2, "it gets its time");
    assert.equal(task(second).status, "todo");
    mock.timers.tick(1000);
    assert.match(panel.note.text, /^Herdr stopped this halfway/);
    assert.ok(!panel.acting.has(first), "its box isn't busy any more");
    await wait(() => !panel.busy);
    assert.equal(panel.slow, false);
    assert.equal(task(second).status, "done", "the next one was waiting");
  } finally { mock.timers.reset(); }
  panel.render(now());
  await settle();
  assert.equal(panel.get(first).task.status, "done", "and the list is read again");
});

test("what is read beside it doesn't keep stopped work alive", async () => {
  const sleep = setTimeout;
  await withPlan(async () => {
    await press(".", ".", ".");
    assert.equal(panel.place.scope, "plan");
    mock.timers.enable({ apis: ["setTimeout", "Date"], now: Date.now() });
    try {
      const back = stopNext();
      panel.act(now(), () => ["--space", "s2", "add", "Beside the plan"]);
      for (let i = 0; i < 2000 && !back(); i++) await new Promise((go) => sleep(go, 2));
      const asked = new Set();
      for (let s = 0; s < 12 && panel.busy; s++) {
        mock.timers.tick(1000);
        for (const p of panel.plans.values()) p.at = 0; // it is looked at again and again
        panel.render(now());
        const reading = () => [...panel.plans.values()].some((p) => p.reading);
        for (let i = 0; i < 2000 && reading(); i++) await new Promise((go) => sleep(go, 2));
        asked.add(host.calls.filter((c) => c.includes("plan")).length);
      }
      assert.ok(asked.size > 5, "the plan was read all the while");
      for (let i = 0; i < 2000 && panel.busy; i++) await new Promise((go) => sleep(go, 2));
      assert.equal(panel.busy, 0);
    } finally { mock.timers.reset(); }
    await settle();
  });
});

test("a draft that takes long to write isn't taken for stopped work", async () => {
  const sleep = setTimeout;
  await tasks();
  await open();
  editor().put(`${editor().value()}- [ ] Kept\n`);
  const { doc, host: files } = panel.txt;
  const { write } = files;
  let go;
  files.write = async (...args) => { await new Promise((done) => (go = done)); return write(...args); };
  mock.timers.enable({ apis: ["setTimeout", "Date"], now: Date.now() });
  try {
    panel.leaveText(now());
    panel.act(now(), () => ["--space", "s2", "add", "After it"]);
    for (let i = 0; i < 500 && !go; i++) await new Promise((next) => sleep(next, 2));
    for (let i = 0; i < 3; i++) {
      mock.timers.tick(10_000);
      await new Promise((next) => sleep(next, 2));
    }
    assert.equal(panel.busy, 2, "what comes next waits for it");
    go();
    for (let i = 0; i < 2000 && panel.busy; i++) await new Promise((next) => sleep(next, 2));
    assert.equal(panel.busy, 0);
  } finally { mock.timers.reset(); files.write = write; go?.(); }
  await settle();
  assert.match(readFileSync(doc.draft, "utf8"), /Kept/);
  assert.match(picture(), /After it/);
});

test("a command that takes its time isn't taken for stopped", async () => {
  const sleep = setTimeout;
  mock.timers.enable({ apis: ["setTimeout", "Date"], now: Date.now() });
  try {
    host.deaf = true;
    panel.act(now(), () => ["add", "Slow"]);
    await new Promise((go) => sleep(go, 1));
    for (let i = 0; i < 3; i++) {
      mock.timers.tick(10_000);
      await new Promise((go) => sleep(go, 1));
      assert.equal(panel.busy, 1);
    }
    mock.timers.tick(10_000);
    await new Promise((go) => sleep(go, 1));
    assert.match(panel.note.text, /didn't say what became of it/, "the limit for commands is another one");
  } finally { mock.timers.reset(); host.deaf = false; }
});

test("a new task is there once if Herdr stops what saves it", async () => {
  const sleep = setTimeout;
  await press("enter");
  mock.timers.enable({ apis: ["setTimeout", "Date"], now: Date.now() });
  try {
    const back = stopNext();
    panel.field.type("Only once\n");
    for (let i = 0; i < 2000 && !back(); i++) await new Promise((go) => sleep(go, 2));
    mock.timers.tick(10_000);
  } finally { mock.timers.reset(); }
  await settle();
  assert.equal(panel.rows().filter((r) => r.task?.title === "Only once").length, 1);
  assert.deepEqual(panel.adding, []);
});

test("a plan and a history that Herdr stopped reading are read again", async () => {
  await withPlan(async () => {
    cli("--space", "s2", "add", "Mine");
    await reread();
    const plan = [...panel.plans.values()][0];
    Object.assign(plan, { reading: true, at: Date.now() - 49_000 });
    panel.render(now());
    await new Promise((go) => setImmediate(go));
    assert.ok([...panel.plans.values()].includes(plan), "it gets its time");
    plan.at -= 2000;
    await settle();
    assert.ok([...panel.plans.values()].every((p) => !p.reading && p.groups.length));
    fence();
    await press("z");
    assert.equal(panel.place.open, "history");
    Object.assign(panel.hist, { reading: true, asked: Date.now() - 51_000, entries: null, stale: false });
    await settle();
    assert.match(words(), /Add “Mine”/);
  });
});

test("a list that Herdr forgets to read is read again", async () => {
  const passed = async (ms) => {
    for (let i = 0; i < 5; i++) await new Promise((go) => setImmediate(go));
    mock.timers.tick(ms);
    for (let i = 0; i < 5; i++) await new Promise((go) => setImmediate(go));
    panel.render(now());
  };
  mock.timers.enable({ apis: ["setTimeout", "Date"], now: Date.now() });
  try {
    host.deaf = true;
    panel.stale = true;
    panel.render(now());
    await passed(1000);
    assert.match(words(), /Loading/);
    cli("--space", "s2", "add", "Meanwhile"); // nobody tells of it
    await passed(39_000);
    assert.equal(panel.busy, 0);
    assert.doesNotMatch(words(), /Loading/);
    assert.match(words(), /The list can't be read: Herdr didn't say what became of it/);
    host.deaf = false;
    await passed(3000);
  } finally { mock.timers.reset(); }
  assert.ok(await until(/Meanwhile/, 1000), "without anybody doing anything");
  assert.equal(panel.error, null);
});

test("a change that nobody tells of shows up within a minute", async () => {
  const [sleep, clock] = [setTimeout, performance]; // these stay real: so does the command
  const settled = async () => {
    for (const end = clock.now() + 10_000; clock.now() < end;) {
      panel.render(now());
      await new Promise((go) => sleep(go, 5));
      if (panel.watching && !panel.busy && !panel.stale) return;
    }
  };
  mock.timers.enable({ apis: ["setTimeout", "Date"], now: Date.now() });
  try {
    panel = new Panel();
    panel.init(null, now());
    await settled();
    cli("--space", "s2", "add", "Unheard");
    mock.timers.tick(59_000);
    await settled();
    assert.doesNotMatch(words(), /Unheard/);
    mock.timers.tick(1000);
    await new Promise((go) => sleep(go, 5));
    await settled();
    assert.match(words(), /Unheard/);
  } finally { mock.timers.reset(); }
});

test("scopes, following the space, and back and forward", async () => {
  cli("--space", "s1", "add", "Top");
  cli("--space", "s2", "add", "Here");
  cli("--space", "s4", "add", "Elsewhere");
  await reread();
  assert.match(words(), /^tide \/ auth (?:\d+ new )?This space 1 Project 2 All 3/);
  await press(".");
  assert.deepEqual(panel.rows().map((r) => r.name ?? r.task.title), ["tide", "Top", "auth", "Here", "docs"]);
  await press(".");
  assert.deepEqual(panel.rows().map((r) => r.name ?? r.task.title), ["tide", "Top", "auth", "Here", "other", "Elsewhere"], "without the empty ones");
  await click(`go-${id("other")}`);
  assert.match(words(), /^other (?:\d+ new )?This space 1 All 3/);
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
  assert.match(words(), /^tide \/ auth Decide Added/, "where it is, then all of its title, once");
  assert.equal(drawn("scope-space"), null, "the tabs are the list's");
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

test("a task is dragged into a chat", async () => {
  const made = JSON.parse(cli("--space", "s2", "add", "Rotate tokens")).id;
  cli("--space", "s2", "add", "Other");
  await reread();
  const path = join(DIR, `herdbook/tasks/${made}-rotate-tokens.md`);
  const written = async () => {
    for (let i = 0; i < 50 && !existsSync(path); i++) await new Promise((go) => setTimeout(go, 4));
    const text = readFileSync(path, "utf8");
    rmSync(path);
    return text;
  };
  const row = () => drawn(`task-${made}`);
  const press_ = () => row().on["on_mouse_down:left"]({ click_count: 1, position: { x: 150, y: 60 }, local_position: { x: 50, y: 10 }, modifiers: {} }, now());
  const bounds = { x: 100, y: 50, width: 360, height: 600 };
  const move = async (x) => { drawn("body").on.on_window_mouse_move({ pressed_button: "left", position: { x, y: 90 }, bounds }, now()); await settle(); };
  const release = async () => { drawn("body").on["on_window_mouse_up:left"]({}, now()); await settle(); };

  const tag = `<herdbook task="${made}">Rotate tokens</herdbook>`;
  assert.deepEqual(row().$drag_paths, [tag]);
  press_();
  await settle();
  assert.equal(existsSync(path), false, "nobody needs a file");
  await release();
  // Herdr copies what is dropped to another machine, so there it is a file, and it
  // has to be there by then. A tab you don't see doesn't matter.
  host.panes = [{ pane: "p1", tab: "b2", terminal: "m/t9" }];
  drawn(`row-${made}`).on.on_hover(true, now());
  await settle();
  assert.deepEqual(row().$drag_paths, [tag]);
  drawn(`row-${made}`).on.on_hover(false, now());
  host.panes = [{ pane: "p1", tab: "b1", terminal: "m/t9" }];
  drawn(`row-${made}`).on.on_hover(true, now());
  await settle();
  assert.deepEqual(row().$drag_paths, [path]);
  const before = picture();
  handle().focus();
  await settle(); // you were in the terminal
  press_();
  assert.match(await written(), new RegExp(`Rotate tokens  \\^${made}\\n\\nA task from Herdbook, in auth`));
  await move(200);
  assert.match(words(), /Drop it here to move it, or on a chat to mention it/);
  await move(20);
  assert.equal(panel.drag.to, null);
  host.ran = [];
  await release();
  await new Promise((go) => setTimeout(go, 80));
  assert.equal(picture(), before, "nothing moves");
  // What you type next is for the chat. In the list, it would change your tasks.
  assert.deepEqual(host.ran, [["pane.focus", { terminal: "t7" }]]);

  // In a filtered list it can't be moved, but it can be mentioned.
  await press("/");
  panel.query.type("Rotate");
  await settle();
  press_();
  await written();
  await move(200);
  assert.match(words(), /Drop it on a chat to mention it/);
  await release();
  assert.match(words(), /Clear the filter to rearrange tasks/);
  press_();
  await move(200);
  await move(20);
  panel.note = null;
  await release();
  assert.doesNotMatch(words(), /Clear the filter/);
  await new Promise((go) => setTimeout(go, 80));

  // The title of what is open can be dragged as well.
  await press("escape");
  await written();
  panel.enter(now(), made);
  await settle();
  assert.deepEqual(drawn("title").$drag_paths, [path]);
  drawn("title").on["on_mouse_down:left"]({ click_count: 1, position: { x: 150, y: 60 } }, now());
  await written();
  host.ran = [];
  drawn("title").on["on_window_mouse_up:left"]({ position: { x: 150, y: 60 }, bounds }, now());
  await new Promise((go) => setTimeout(go, 80));
  assert.deepEqual(host.ran, [], "a click on it");
  drawn("title").on["on_mouse_down:left"]({ click_count: 1, position: { x: 150, y: 60 } }, now());
  panel.list.focus();
  drawn("title").on["on_window_mouse_up:left"]({ position: { x: 20, y: 60 }, bounds }, now());
  await new Promise((go) => setTimeout(go, 80));
  assert.deepEqual(host.ran, [["pane.focus", { terminal: "t7" }]]);
  // Without one of another machine, it is a tag again.
  host.panes = [{ pane: "p1", tab: "b1", terminal: "t7" }];
  drawn("title").on["on_mouse_down:left"]({ click_count: 1, position: { x: 150, y: 60 } }, now());
  await settle();
  assert.deepEqual(drawn("title").$drag_paths, [tag]);
  host.panes = [];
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

// The agent in t7 runs `herdbook listen`.
const listen = (...args) => execFileSync(BIN, ["--dir", DIR, "listen", ...args], { env: { ...process.env, HC_TERMINAL_ID: "t7" } });
const runs = (pid) => writeFileSync(join(STUBS, "get-t7"), JSON.stringify({ state: "live", foreground: { pid } }));
const pause = (ms) => new Promise((go) => setTimeout(go, ms));
const sent = () => (existsSync(SENT) ? readFileSync(SENT, "utf8") : "");

test("the assign menu says who is listening, and assigning tells them", async () => {
  cli("--space", "s2", "add", "A");
  await reread();
  panel.select(id("A"));
  rmSync(SENT, { force: true });
  const agent = spawn("sleep", ["600"], { stdio: "ignore" });
  try {
    runs(agent.pid);
    await press("a");
    await pause(300); // long enough for the answer
    assert.match(words(), /Assign to You auth\/builder Nobody/);
    await press("escape");
    listen();
    await press("a");
    assert.ok(await until(/You auth\/builder listening Nobody/), words());
    // Asked as the menu opens, and not while it is drawn.
    const asked = () => host.calls.filter((c) => c.includes("who")).length;
    const before = asked();
    words();
    words();
    assert.equal(asked(), before);
    await press("down", "enter");
    assert.equal(panel.at().task.assignee, "auth/builder");
    for (let i = 0; i < 1000 && !sent(); i++) await pause(10);
    assert.match(sent(), /^send -- t7 <herdbook task="\w+">Assigned to you: “A”<\/herdbook>\n$/);
    // By the task's menu and the mouse, too.
    panel.listening = new Set();
    panel.actions(id("A"));
    await click(`item-${panel.menu.items.findIndex((i) => i.label === "Assign")}`);
    assert.ok(await until(/auth\/builder listening/), words());
    await press("escape");
    // It ends, and another program takes its place: the word goes.
    await new Promise((go) => agent.on("exit", go).kill());
    runs(process.pid);
    await press("a");
    assert.ok(await until(/You auth\/builder Nobody/), words());
  } finally {
    agent.kill();
    listen("off");
  }
});

test("the assign menu calls agents by their tabs, and the command agrees", async () => {
  cli("--space", "s2", "add", "B");
  await reread();
  panel.select(id("B"));
  rmSync(SENT, { force: true });
  const ls = join(STUBS, "herdr-app"), was = readFileSync(ls, "utf8");
  const agent = spawn("sleep", ["600"], { stdio: "ignore" });
  try {
    // Nobody named a pane. One tab has a slash in its name, two agents share
    // another, and one tab has only its number.
    const tabs = [{ name: "sign-in / tests", terminals: [{ terminal: "t7", app: "codex", name: null }] }];
    writeFileSync(ls, `#!/bin/sh\necho '${JSON.stringify({ spaces: [{ id: "s2", name: "auth", tabs }] })}'\n`);
    const here = (address, tab_name, app = "codex") => ({ address, space: "s2", space_name: "auth", pane_name: null, tab_name, app });
    host.agents = [here("t7", "sign-in / tests"), here("t8", "pair"), here("t9", "pair", "claude-code"), here("t10", "4")];
    runs(agent.pid);
    listen();
    await press("a");
    assert.ok(await until(/auth\/sign-in \/ tests listening/), words());
    assert.match(words(), /Assign to You auth\/sign-in \/ tests listening auth\/pair auth\/codex Nobody/);
    await press("down", "enter");
    assert.equal(panel.at().task.assignee, "auth/sign-in / tests");
    for (let i = 0; i < 1000 && !sent(); i++) await pause(10);
    assert.match(sent(), /^send -- t7 <herdbook task="\w+">Assigned to you: “B”<\/herdbook>\n$/);
  } finally {
    delete host.agents;
    writeFileSync(ls, was);
    agent.kill();
    listen("off");
  }
});

test("a line below the last task adds the next one", async () => {
  assert.ok(!drawn("another"), "an empty list has a button");
  await click("do-New task");
  await type("One\nLast\n");
  await press("escape");
  panel.select(id("One"));
  await press("shift-enter");
  await type("Kid");
  assert.ok(drawn("another"), "the field is further up");
  // What is being typed is kept, and the new one goes to the end all the same.
  await click("another");
  assert.ok(!drawn("another"), "the field has taken its place");
  assert.ok(drawn("draft"));
  await type("Two\n");
  assert.ok(!drawn("another"));
  await press("escape");
  assert.equal(picture(), "One (Kid) Last Two*");
  assert.ok(drawn("another"));
  await press("/");
  assert.ok(!drawn("another"), "a filtered list isn't the place to add");
  await press("escape");
  await press(".");
  assert.ok(!drawn("another"), "here every space has its own +");
  await press(".", ".");
  for (const name of ["Two", "Last", "One"]) { panel.select(id(name)); await press("space"); }
  await press("d");
  assert.match(words(), /Everything here is done/);
  await click("do-New task");
  await type("Three\n");
  assert.match(picture(), /Three/);
  await press("escape", "d");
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
  panel.place.scope = "space";
  assert.ok(!drawn("another"));
  panel.place.scope = "project";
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
  assert.match(words(), /^tide \/ auth (?:\d+ new )?This space 1 Project 2/);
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
  await click("do-Try again");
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
    assert.match(words(), /^tide \/ auth (?:\d+ new )?This space 1 Project 1 All 1 Plan 3 /);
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
    assert.match(words(), /^tide \/ Plan Rotate tokens Open · S1.2 · P1, server Sign-in, in docs\/plan.md on main/);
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
    assert.match(words(), /^tide \/ auth Rotate tokens Added .* docs\/plan.md, S1.2 open Show in plan .*In progress Edit text Mark as done/);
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

// ---- decisions

const LASTING = ["-o", "A week: simple", "-o", "A day: safer", "--recommend", "2"];

// For what another program does in its own time.
async function shows(what) {
  for (let i = 0; i < 200 && !what.test(words()); i++) { await new Promise((go) => setTimeout(go, 50)); await reread(); }
  assert.match(words(), what);
}
test("a question is answered in the list", async () => {
  const id = ask("How long?", ...LASTING);
  await reread();
  assert.match(words(), /\? #\d+ How long\? builder asks, 2 options/);
  panel.select(id);
  // It isn't ticked off. There is no terminal here, so it opens in the panel.
  await press("space");
  assert.equal(panel.place.open, id);
  assert.match(words(), /Decision #\d+ .*Waiting on you .*A day .*Recommended .*safer .*Goes back to builder Send answer/);
  await press("cmd-enter");
  assert.match(words(), /Choose an option first/);
  await press("1", "1", "2");
  assert.equal(panel.unsent(id).choice, "A day");
  writeFileSync(HOLD, "");
  await press("cmd-enter");
  assert.deepEqual(task(id).answer, { option: 1, choice: "A day", text: null, by: "you" });
  assert.equal(task(id).status, "done");
  assert.match(words(), /Answered just now .*Going to builder in a moment Take it back/);
  assert.deepEqual(host.shared["herdbook.unsent"], {});
  rmSync(HOLD);
  await shows(/builder knows Take it back/);
  writeFileSync(HOLD, "");
  await click("take-back");
  assert.equal(task(id).answer, null);
  assert.match(words(), /Waiting on you .*builder will hear that it is open again Send answer/);
  rmSync(HOLD);
  await shows(/Waiting on you .*Goes back to builder Send answer/);
  assert.match(readFileSync(SENT, "utf8"), /Answer to #\d+ “How long\?”: A day<[^]*The answer to #\d+ “How long\?” was taken back/);
  await press("escape");
  assert.equal(panel.place.open, null);
  assert.ok(panel.list.is_focused());
});

test("an answer in one's own words, and a note", async () => {
  const id = ask("How long?", ...LASTING);
  await reread();
  panel.select(id);
  await press("o");
  panel.say.focus();
  panel.say.type("Two weeks\nfor now");
  await settle();
  await press("escape");
  assert.ok(panel.list.is_focused(), "back to the list, with the text kept");
  assert.equal(panel.place.open, id);
  await press("escape");
  assert.equal(host.shared["herdbook.unsent"][id].text, "Two weeks\nfor now");
  await press("o");
  assert.equal(panel.say.value(), "Two weeks\nfor now");
  await press("1");
  panel.say.focus();
  panel.say.handlers.submit({ secondary: false }, now());
  await settle();
  assert.equal(task(id).answer, null, "Enter alone is a new line");
  const sent = () => host.calls.filter((args) => args.includes("answer")).length;
  const before = sent();
  panel.say.handlers.submit({ secondary: true }, now()); // the field may report ⌘↩ as well
  await press("cmd-enter");
  assert.equal(sent(), before + 1);
  assert.deepEqual(task(id).answer, { option: 0, choice: "A week", text: "Two weeks\nfor now", by: "you" });
  assert.equal(panel.say.value(), "");
});

// The part of a page or of the list that was last asked to be in view, by the
// ids of what is in it.
const broughtUp = (handle) => {
  let area = null;
  const walk = (el) => { if (typeof el !== "object") return; if (el.$track_scroll === handle) area = el; el.kids.forEach(walk); };
  handle.asked.length = 0;
  walk(panel.render(now()));
  const ids = (el) => (typeof el !== "object" ? [] : [el.id_, ...el.kids.flatMap(ids)].filter(Boolean));
  assert.ok(area, "it is on screen");
  return handle.asked.length ? ids(area.kids[handle.asked.at(-1)]) : null;
};

test("the cursor stays in view while a note grows", async () => {
  const [one, two] = [ask("How long?", ...LASTING), ask("How short?", ...LASTING)];
  await reread();
  panel.go(now(), { task: one, open: one });
  const top = broughtUp(panel.page);
  assert.ok(top && !top.includes("note"), "it starts at its top");
  assert.equal(broughtUp(panel.page), null, "and then stays where you scroll to");
  await press("1");
  assert.equal(broughtUp(panel.page), null, "choosing moves nothing");
  panel.say.focus();
  assert.equal(broughtUp(panel.page), null);
  panel.say.type("a");
  const part = broughtUp(panel.page);
  assert.ok(part.includes("note") && !part.includes("option-0"), "the field alone: with the options it could be too high to fit");
  assert.equal(broughtUp(panel.page), null, "once for each change");
  // Where little fits, the field scrolls by itself before it is higher than that.
  assert.deepEqual(panel.say.rows, [1, 10]);
  panel.page.viewport_size = () => ({ width: 368, height: 130 });
  panel.say.type("b");
  assert.deepEqual(panel.say.rows, [1, 5]);
  panel.go(now(), { task: two, open: two });
  assert.ok(!broughtUp(panel.page).includes("note"), "the next one starts at its top");
  await settle();
});

test("the cursor stays in view while a title or a text grows", async () => {
  await press("enter");
  await type("One\n");
  broughtUp(panel.scroll);
  assert.equal(broughtUp(panel.scroll), null);
  panel.field.type("Two");
  assert.ok(broughtUp(panel.scroll).includes("field"));
  await type("\n");
  await press("escape");
  panel.rename(now(), id("One"));
  panel.turnTo(now(), "text");
  broughtUp(panel.scroll);
  panel.notes.type("Because");
  assert.ok(broughtUp(panel.scroll).includes(`task-${id("One")}`));
  await press("escape");
  // All of a text, on the task's page.
  panel.go(now(), { task: id("Two"), open: id("Two") });
  await settle();
  panel.compose(now(), id("Two"));
  broughtUp(panel.page);
  full().type("Because");
  assert.ok(broughtUp(panel.page).includes("whole"));
  await settle();
});

test("keeping or changing what an agent went on with", async () => {
  const id = ask("Which hash?", "-o", "SHA-256", "-o", "Argon2", "--assume", "1");
  await reread();
  assert.match(words(), /#\d+ Which hash\? builder went with “SHA-256”/);
  panel.select(id);
  await press("o");
  assert.match(words(), /builder went with “SHA-256” and kept working.*Keep “SHA-256”/);
  await press("2");
  assert.match(words(), /Change to “Argon2”/);
  await press("2", "cmd-enter");
  assert.equal(task(id).answer.option, 0);
  assert.match(words(), /Kept the choice in “Which hash\?”/);
});

test("a question that was asked anew drops the old choice", async () => {
  const id = ask("How long?", ...LASTING);
  await reread();
  panel.select(id);
  await press("o", "2");
  ask("", "--task", id, "-o", "An hour", "-o", "A week");
  await reread();
  assert.equal(panel.place.open, id);
  await press("cmd-enter");
  assert.match(words(), /Choose an option first/);
  assert.equal(task(id).answer, null);
});

test("going from one question to the next", async () => {
  await press("n");
  assert.match(words(), /Nothing is waiting on you/);
  const went = ask("Went on", "-o", "A", "--assume", "1");
  const first = ask("First", ...LASTING);
  const other = JSON.parse(cli("--space", "s3", "ask", "Elsewhere")).id;
  cli("--space", "s4", "ask", "Another project");
  await reread();
  const seen = [];
  for (let i = 0; i < 4; i++) { await press("n"); seen.push(panel.place.task); }
  assert.deepEqual(seen, [first, other, went, first], "those that wait come first");
  assert.equal(panel.place.scope, "project");
  await press("1", "cmd-enter");
  assert.match(words(), /Next, 1 left/);
  await click("next");
  assert.equal(panel.place.open, other);
});

test("what waits on you is at the top until it is answered", async () => {
  const up = JSON.parse(cli("--space", "s2", "add", "Sign-in")).id;
  cli("--space", "s2", "add", "Other");
  cli("start", up);
  const nested = ask("How long?", "--under", up, ...LASTING);
  const urgent = ask("Which hash?", "--importance", "high");
  await reread();
  const order = () => panel.rows().map((r) => r.task?.title ?? r.name ?? r.id).join(", ");
  assert.equal(order(), "Waiting on you, Which hash?, How long?, Tasks, Sign-in, Other");
  assert.match(words(), /Waiting on you 2 .*Which hash\? .*#\d+ How long\? Sign-in {2}· {2}builder asks, 2 options .*Tasks 2 /);

  // It sorts itself, so its rows stay and nothing goes between them.
  panel.select(nested);
  const before = picture();
  for (const k of ["alt-up", "tab", "shift-tab"]) {
    panel.note = null;
    await press(k);
    assert.match(words(), /sorted by importance/, k);
  }
  assert.equal(picture(), before);
  await press("enter");
  await type("New\n");
  await press("escape");
  assert.equal(order(), "Waiting on you, Which hash?, How long?, Tasks, Sign-in, Other, New", "a new task goes to the others");
  panel.select(nested);
  await press("shift-enter");
  await type("Ask support\n");
  await press("escape");
  assert.match(order(), /How long\?, Ask support, Tasks/);

  // The arrow keys pass the heading that nothing can be done with.
  panel.select(up);
  await press("up");
  assert.equal(panel.at().task.title, "Ask support");
  await press("down");
  assert.equal(panel.place.task, up);
  await press("left", "left");
  assert.equal(panel.place.task, up);

  // More important comes first. A question is shown before n leaves it.
  panel.select(nested);
  await press("p");
  assert.match(order(), /^Waiting on you, How long\?, Ask support, Which hash\?/, "both are, and it is older");
  await press("n");
  assert.equal(panel.place.open, nested);

  // Answered, it is back in its place, also when that is folded.
  await press("escape");
  panel.fold(up, true);
  panel.select(nested);
  await press("2", "cmd-enter");
  await press("escape");
  assert.equal(order(), "Waiting on you, Which hash?, Tasks, Sign-in, How long?, Ask support, Other, New");
  assert.equal(panel.place.task, nested);
  await press("n");
  assert.equal(panel.place.open, urgent);

  // Folded, it says how many there are, and n opens it.
  await press("escape", "home");
  assert.equal(panel.place.task, "asks");
  await press("enter");
  assert.match(order(), /^Waiting on you, Tasks/);
  assert.match(words(), /Waiting on you 1 /);
  await press("o");
  assert.match(order(), /^Waiting on you, Which/);
  await press("left", "n");
  await press("escape");
  assert.match(order(), /^Waiting on you, Which/);
  cli("answer", urgent, "Any");
  await reread();
  assert.match(order(), /^Sign-in, /, "with nothing left, the group is gone");
});

test("a question can be dragged to a chat, and nowhere else", async () => {
  const id = ask("How long?");
  const other = JSON.parse(cli("--space", "s2", "add", "Other")).id;
  cli("--space", "s2", "add", "Last");
  await reread();
  const bounds = { x: 100, y: 50, width: 360, height: 600 };
  const drag = async (what, over) => {
    drawn(`task-${what}`).on["on_mouse_down:left"]({ click_count: 1, position: { x: 150, y: 60 }, local_position: { x: 50, y: 10 }, modifiers: {} }, now());
    const move = () => drawn("body").on.on_window_mouse_move({ pressed_button: "left", position: { x: 200, y: 90 }, bounds }, now());
    move();
    drawn(over).on.on_mouse_move({ local_position: { x: 50, y: 27 }, bounds: { ...bounds, height: 30 } }, now());
    move();
    const text = words();
    drawn("body").on["on_window_mouse_up:left"]({}, now());
    await settle();
    return text;
  };
  const before = picture();
  assert.match(await drag(id, `task-${other}`), /Drop it on a chat to mention it/);
  assert.match(words(), /sorted by importance/);
  for (const over of [`task-${id}`, "head-asks"]) await drag(other, over);
  assert.equal(picture().replace("*", ""), before.replace("*", ""));
});

const PANES = [{ pane: "p1", terminal: "t7", tab: "b1", zoomed: false }, { pane: "p2", mod: "herdbook", tab: "b1" }];
const BESIDE = { pane: "p3", mod: "herdbook-read", tab: "b1" };

test("a pane opens beside the agent if there is room", async () => {
  const id = ask("How long?", ...LASTING);
  await reread();
  panel.select(id);
  host.panes = PANES;
  host.columns = 140;
  await press("o");
  assert.equal(panel.place.open, id, "no room");
  await press("o");
  assert.equal(panel.place.open, null);
  host.columns = 160;
  host.ran = [];
  await press("o");
  assert.deepEqual(host.ran, [["pane.split", { direction: "right", pane: "p1", mod: "herdbook-read" }], ["pane.focus", { pane: "p2" }]]);
  assert.deepEqual(host.shared["herdbook-read.fit"], { b1: "p1" });
  assert.equal(panel.place.open, null);
  assert.ok(panel.list.is_focused());

  // It follows the selection, and goes with the panel.
  host.panes = [...PANES, BESIDE];
  const next = JSON.parse(cli("--space", "s2", "add", "Next")).id;
  await reread();
  await press("down"); // past the heading
  assert.deepEqual(host.shared["herdbook.open"], { tab: "b1", id: next });
  host.ran = [];
  await press("o");
  await press("escape");
  panel.command(now(), "hide");
  await settle();
  const close = (pane) => ["pane.close", { pane }];
  assert.deepEqual(host.ran, [close("p3"), close("p3"), close("p3"), close("p2")]);
});

// As `herdbook focus` does it, with the mod it opens. Returns what the agent hears.
const WISH = join(DIR, "herdbook/focus.json");
let asked = 0;
async function point(what, { terminal = "t7", by = "auth/builder", at = Date.now() + ++asked } = {}) {
  mkdirSync(join(DIR, "herdbook"), { recursive: true });
  // Replaced at once, as the command does it. The last answer may still be reading it.
  writeFileSync(`${WISH}.asked`, JSON.stringify({ [Array.isArray(what) ? "ids" : "id"]: what, terminal, by, at }));
  renameSync(`${WISH}.asked`, WISH);
  host.ran = [];
  host.props = { overlay: "o1" };
  const cx = now();
  const { after } = cx.timer;
  let late;
  cx.timer.after = (...args) => (late = after(...args));
  new Focus().init(null, cx);
  host.props = {};
  for (const end = performance.now() + 5000; performance.now() < end && !host.ran.some(([what]) => what === "overlay.close");) await new Promise((go) => setTimeout(go, 2));
  late.cancel(); // what a mod left behind goes when it closes
  assert.deepEqual(host.ran.pop(), ["overlay.close", "o1"], "open, the next one would only close it");
  assert.equal(host.closedAfter, null, "and before the agent hears anything");
  for (let i = 0; i < 40 && (!toldAgent() || panel.pointing); i++) { await settle(); await new Promise((go) => setTimeout(go, panel.pointing ? 20 : 2)); }
  return toldAgent();
}
const toldAgent = () => JSON.parse(readFileSync(WISH, "utf8")).answer ?? null;

test("an agent points at a task, and the list shows it", async () => {
  const add = (...args) => JSON.parse(cli(...args)).id;
  const top = add("--space", "s2", "add", "Uploads");
  const part = add("--space", "s2", "add", "When they fail", "--under", top);
  const mine = add("--space", "s2", "add", "Mine");
  await reread();
  panel.fold(top, true);
  panel.select(mine);
  handle().focus(); // you are in the terminal
  host.panes = PANES;
  assert.equal(await point(part), "shown");
  // Beside the terminal of that agent, and the keyboard stays where it was.
  assert.deepEqual(host.ran, [["pane.split", { direction: "right", pane: "p1", mod: "herdbook-read" }], ["pane.focus", { terminal: "t7" }]]);
  assert.ok(!panel.list.is_focused());
  assert.equal(panel.place.task, part);
  assert.deepEqual(host.shared["herdbook.open"], { tab: "b1", id: part });
  assert.deepEqual(host.shared["herdbook.wish"], {}, "once");
  assert.match(words(), /auth\/builder shows you this task/);
  // Back leads to where you were.
  panel.list.focus();
  await press("[");
  assert.equal(panel.place.task, mine);

  // One that was added a moment ago, in a place that isn't on screen.
  host.panes = [...PANES, BESIDE];
  const far = add("--space", "s1", "add", "Far away");
  await press("/");
  panel.query.set_value("Mine");
  handle().focus();
  await settle();
  assert.equal(await point(far), "shown");
  assert.equal(panel.place.task, far);
  assert.equal(panel.finding, false);
  assert.deepEqual(host.ran, [], "the pane is there");
  assert.equal(localStorage.getItem("scope"), '"space"', "the tab you like is still yours to choose");
  assert.equal(await point("zzz"), null);
  assert.equal(panel.place.task, far);
  // Nobody came to see it for long: what you do now has nothing to do with it.
  assert.equal(await point(mine, { at: Date.now() - 61 * 60_000 }), null);
  assert.equal(panel.place.task, far);
  assert.deepEqual(host.shared["herdbook.wish"], {});
});

test("pointing at a task waits while you type", async () => {
  const [a, b] = ["A", "B"].map((title) => JSON.parse(cli("--space", "s2", "add", title)).id);
  await reread();
  host.panes = [...PANES, BESIDE];
  panel.select(a);
  await press("e");
  assert.equal(await point(b), "typing");
  assert.equal(panel.place.task, a);
  assert.ok(panel.edit);
  await press("escape");
  await settle();
  assert.equal(panel.place.task, b);
  assert.equal(toldAgent(), "typing", "the agent has gone on since");

  // And while you write in the pane beside it.
  host.shared["herdbook.writing"] = true;
  assert.equal(await point(a), "typing");
  assert.equal(panel.place.task, b);
  host.shared["herdbook.writing"] = false;
  await settle();
  assert.equal(panel.place.task, a);
});

// How strong the light behind each of them is, 0 or 1.
const lit = (...ids) => ids.map((id) => drawn(`glow-${id}`)?.$opacity);

test("an agent highlights tasks, and somebody takes that away", async () => {
  const add = (...args) => JSON.parse(cli("--space", "s2", "add", ...args)).id;
  const top = add("Uploads");
  const part = add("When they fail", "--under", top);
  const [mine, other] = [add("Mine"), add("Other")];
  await reread();
  panel.fold(top, true);
  panel.select(mine);
  handle().focus(); // you are in the terminal
  host.panes = PANES;
  assert.deepEqual(lit(part, mine, other), [undefined, 0, 0]);

  // Herdr fades only what was there before, so it is drawn without light first.
  const seen = [];
  const { render } = panel;
  panel.render = function (cx) {
    const out = render.call(this, cx);
    const walk = (el) => { if (typeof el !== "object") return; if (el.id_ === `glow-${part}`) seen.push(el.$opacity); el.kids.forEach(walk); };
    walk(out);
    return out;
  };
  assert.equal(await point([part, other]), "shown");
  delete panel.render;
  assert.equal(seen[0], 0);
  assert.deepEqual(lit(part, mine, other), [1, 0, 1]);
  assert.deepEqual(host.ran, [], "nothing opens");
  assert.equal(panel.place.task, mine);
  assert.ok(!panel.list.is_focused());
  assert.equal(panel.trail.past.length, 0, "you were here already");
  assert.match(words(), /2 highlighted by builder Clear/);

  // Every list has them, also one that comes later.
  const first = panel;
  panel = new Panel();
  panel.init(null, now());
  await settle();
  assert.deepEqual(lit(part, mine, other), [1, 0, 1]);
  panel = first;

  // A new one takes the place of that agent's last one, and of nobody else's.
  assert.equal(await point([mine], { terminal: "t8", by: "auth/reviewer" }), "nowhere");
  host.panes = [...PANES, { pane: "p8", terminal: "t8", tab: "b1", zoomed: false }];
  assert.equal(await point([mine], { terminal: "t8", by: "auth/reviewer" }), "shown");
  assert.equal(await point([part]), "shown");
  assert.deepEqual(lit(part, mine, other), [1, 1, 0]);
  assert.match(words(), /2 highlighted Clear/, "by two of them");
  assert.equal(await point([]), "off");
  assert.deepEqual(lit(part, mine, other), [0, 1, 0]);
  assert.equal(await point([]), "none");

  await click("unmark");
  assert.deepEqual(lit(part, mine, other), [0, 0, 0]);
  assert.deepEqual(host.shared["herdbook.marks"], {});
  assert.doesNotMatch(words(), /highlighted/);
  await point([part, other]);
  panel.list.focus();
  await press("x");
  assert.deepEqual(lit(part, other), [0, 0]);
  await press("x");
  assert.match(words(), /Nothing is highlighted here/);
});

test("highlighted tasks come into view, whatever hides them", async () => {
  const add = (space, ...args) => JSON.parse(cli("--space", space, "add", ...args)).id;
  const far = add("s1", "Far away");
  const top = add("s2", "Uploads");
  const part = add("s2", "When they fail", "--under", top);
  const mine = add("s2", "Mine");
  const past = add("s2", "Finished");
  cli("done", past);
  await reread();
  host.panes = PANES;
  localStorage.setItem("hideDone", "true");
  panel.hideDone = true;
  panel.select(mine);
  await press("/");
  panel.query.set_value("Mine");
  handle().focus();
  await settle();
  // One is in another space, one is finished, and there is a filter.
  assert.equal(await point([far, past, "zzz"]), "shown");
  assert.deepEqual(lit(far, past, mine), [1, 1, 0]);
  assert.deepEqual([panel.place.scope, panel.finding, panel.hideDone], ["project", false, false]);
  assert.equal(localStorage.getItem("scope"), '"space"', "the tab you like is still yours to choose");
  assert.equal(localStorage.getItem("hideDone"), "true", "and so is what you hide");
  assert.match(words(), /2 highlighted by builder/);
  panel.list.focus();
  await press("[");
  assert.equal(panel.place.scope, "space");
  assert.match(words(), /1 highlighted by builder/, "those that this list is about");
  await press("x");
  assert.deepEqual(host.shared["herdbook.marks"].t7.ids, [far], "and no others");

  // By status, a task with something to do under it isn't listed.
  await press("v");
  assert.equal(await point([mine, part]), "shown");
  assert.equal(panel.byStatus, true);
  assert.deepEqual(lit(mine, part), [1, 1]);
  assert.equal(await point([mine, top]), "shown");
  assert.equal(panel.byStatus, false);
  assert.deepEqual(lit(mine, top, part), [1, 1, 0]);

  // A task that is open gives way to the list, and "back" leads to it again.
  panel.enter(now(), mine);
  await settle();
  assert.equal(panel.place.open, mine);
  assert.doesNotMatch(words(), /highlighted/, "there is no list to see it in");
  assert.equal(await point([part]), "shown");
  assert.equal(panel.place.open, null);
  await press("[");
  assert.equal(panel.place.open, mine);
  await press("[");

  // The words at the foot bring them back, and one that is deleted is gone.
  panel.fold(top, true);
  await settle();
  assert.equal(drawn(`glow-${part}`), null);
  await click("marked");
  await settle();
  assert.deepEqual(lit(part), [1]);
  cli("remove", part);
  await reread();
  assert.doesNotMatch(words(), /highlighted/);
});

test("a decision has its number in the list, and is found by it", async () => {
  const plain = JSON.parse(cli("--space", "s2", "add", "Rotate tokens")).id;
  const ids = ["Which hash?", "How long?"].map((title) => ask(title));
  await reread();
  const [first, second] = ids.map((id) => task(id).ask.num);
  assert.match(words(), new RegExp(`#${first} Which hash\\? .*#${second} How long\\? .*Rotate tokens`));
  const found = async (text) => {
    panel.finding = true;
    panel.query.set_value(text);
    await settle();
    return panel.rows().filter((r) => r.kind === "task").map((r) => r.id);
  };
  assert.deepEqual(await found(`#${second}`), [ids[1]]);
  assert.deepEqual(await found(String(first)), [ids[0]]);
  assert.deepEqual(await found(`#${first}${second}0`), []);
  assert.deepEqual(await found(plain), [plain]);
  assert.deepEqual(await found("tokens"), [plain]);
  assert.deepEqual(await found("undefined"), [], "a task without a number");
  await press("v");
  assert.deepEqual(await found(`#${second}`), [ids[1]], "by status too");
});

test("a highlight waits while you type", async () => {
  const [a, b] = ["A", "B"].map((title) => JSON.parse(cli("--space", "s2", "add", title)).id);
  await reread();
  host.panes = PANES;
  panel.select(a);
  await press("e");
  assert.equal(await point([a, b]), "typing");
  assert.ok(panel.edit);
  assert.equal(host.shared["herdbook.marks"], undefined);
  await press("escape");
  for (let i = 0; i < 10 && !host.shared["herdbook.marks"]; i++) { await settle(); await new Promise((go) => setTimeout(go, 20)); }
  assert.deepEqual(lit(a, b), [1, 1]);

  // Taken back before you saw it, it never comes. What others want you to see does.
  assert.equal(await point([]), "off");
  await press("e");
  assert.ok(panel.edit);
  assert.equal(await point([a, b]), "typing");
  host.panes = [...PANES, { pane: "p8", terminal: "t8", tab: "b1", zoomed: false }];
  assert.equal(await point([], { terminal: "t8" }), "none");
  assert.deepEqual(host.shared["herdbook.wish"].b1.ids, [a, b]);
  assert.equal(await point([]), "off");
  assert.deepEqual(host.shared["herdbook.wish"], {});
  await press("escape");
  await settle();
  assert.deepEqual(lit(a, b), [0, 0]);
});

test("pointing at a task where no list is open", async () => {
  const id = JSON.parse(cli("--space", "s2", "add", "A")).id;
  await reread();
  panel.enter(now(), id); // another list, in a tab of its own
  const agent = { pane: "p1", terminal: "t7", tab: "b1", zoomed: false };
  const split = ["pane.split", { direction: "right", pane: "p1", mod: "herdbook" }];
  const list = panel;
  const quiet = { render() {}, busy: 0, plans: new Map(), texts: new Map() };
  panel = quiet; // nothing takes the wish yet

  // You are in another tab: it is there when you come back, and only then.
  host.panes = [agent, { pane: "p9", terminal: "t9", tab: "b9", zoomed: false }];
  host.focused = { pane: "p9", terminal: "t9", tab: "b9" };
  assert.equal(await point(id), "tab");
  assert.deepEqual(host.ran, [split, ["pane.focus", { pane: "p9" }]]);
  assert.deepEqual(host.shared["herdbook.fit"], { b1: "p1" });
  panel = new Panel();
  panel.init(null, now());
  await settle();
  assert.ok(host.shared["herdbook.wish"].b1, "it is for the other tab");
  host.focused = null;
  host.panes = PANES;
  host.ran = [];
  await settle();
  // The list came for this one task, so it opens there and brings no second pane.
  assert.equal(panel.place.open, id);
  assert.deepEqual(host.ran, []);
  panel.list.focus();
  await press("[");
  assert.equal(panel.place.open, null);
  assert.equal(panel.place.task, id);

  panel = quiet;
  host.panes = [{ ...agent, zoomed: true }];
  assert.equal(await point(id), "zoomed");
  assert.equal(await point(id, { terminal: "t8" }), "nowhere");
  assert.deepEqual(host.ran, []);
  assert.deepEqual(host.shared["herdbook.wish"], {});
  // A layout with a place for the list shows that, also beside one that is zoomed.
  host.layout = { type: "row", children: [{ type: "block", id: "term" }, { type: "stack", id: "side", hidden: true, active: "files", children: [{ type: "block", id: "tasks", content: { mod: "herdbook" } }] }] };
  assert.equal(await point(id), null);
  assert.deepEqual(host.ran, [["layout.select", { stack: "side", child: "tasks" }], ["layout.show", { id: "side" }]]);
  panel = list;
});

test("the pane shows what is selected in the list", async () => {
  const list = panel;
  const id = ask("How long?", ...LASTING, "--file", "/dev/null");
  host.panes = [...PANES, BESIDE];
  await reread();
  list.select(id);
  await settle();
  // Both see what is chosen here or there, and what is written.
  panel = new Reader();
  panel.init(null, now());
  await settle();
  assert.match(words(), /^tide \/ auth How long\? Decision #\d+ · Waiting on you/);
  // It got half of the terminal's room. The border to move is the terminal's:
  // the pane's own right one is the list's.
  host.shared["herdbook-read.fit"] = { b1: "p1", b9: "p9" };
  host.ran = [];
  panel.sized({ width: 800 });
  panel.sized({ width: 440 });
  assert.deepEqual(host.ran, [["pane.resize", { direction: "right", pane: "p1", px: 360 }]]);
  assert.deepEqual(host.shared["herdbook-read.fit"], { b9: "p9" }, "one in a tab you haven't seen yet still has to");
  await click("option-1");
  assert.equal(list.unsent(id).choice, "A day");
  panel.say.focus();
  panel.say.type("Please");
  panel.list.focus(); // the pane's own
  await settle();
  panel = list;
  list.list.focus();
  await press("1", "cmd-enter");
  assert.deepEqual(task(id).answer, { option: 0, choice: "A week", text: "Please", by: "you" });
});

test("what is about the list, the pane passes on", async () => {
  const list = panel;
  host.panes = [...PANES, BESIDE];
  const a = JSON.parse(cli("--space", "s2", "add", "A")).id;
  const b = JSON.parse(cli("--space", "s2", "add", "B")).id;
  await reread();
  list.select(a);
  await settle();
  const pane = (panel = new Reader());
  panel.init(null, now());
  await settle();
  assert.match(words(), /^tide \/ auth A Added/);
  panel.list.focus();
  host.ran = [];
  await press("down", "escape", "space");
  assert.deepEqual(host.ran, [["herdbook.key down"], ["pane.close", { pane: "p3" }], ["herdbook.focus"]]);
  assert.equal(task(a).status, "done", "what is open can be finished there");
  panel = list;
  panel.command(now(), "key", "down");
  await settle();
  assert.equal(panel.place.task, b);
  panel = pane;
  await settle();
  assert.match(words(), /^tide \/ auth B Added/);
  // Another tab has a list of its own.
  host.shared["herdbook.open"] = { tab: "b2", id: a };
  await settle();
  assert.match(words(), /^tide \/ auth B Added/);
  host.shared["herdbook.open"] = { tab: "b1", id: "history" };
  await settle();
  assert.match(words(), /History/);
  // The app starts again, and the list has last spoken to the other tab's pane.
  host.shared["herdbook.open"] = { tab: "b2", id: a };
  panel = new Reader();
  panel.init(null, now());
  await settle();
  assert.match(words(), /^tide \/ auth B Added/, "it shows the last task again, not the history");
  host.shared["herdbook.open"] = { tab: "b1", id: "zzz" };
  await settle();
  assert.match(words(), /Nothing to read here/);
});

test("finishing what is open, and its place among the tasks", async () => {
  const top = JSON.parse(cli("--space", "s2", "add", "Uploads")).id;
  const part = JSON.parse(cli("--space", "s2", "add", "When they fail", "--under", top)).id;
  const mid = JSON.parse(cli("--space", "s2", "add", "Retry them", "--under", part)).id;
  const id = JSON.parse(cli("--space", "s2", "add", "After the laptop was asleep", "--under", mid)).id;
  await reread();
  panel.select(id);
  await press("o");
  assert.match(words(), /^tide \/ auth \/ … After the laptop was asleep Added .*To do Edit text Mark as done/);
  assert.equal(drawn("between").$tooltip, "Uploads / When they fail / Retry them", "there is no room for them");
  panel.sized({ width: 600 });
  assert.match(words(), /^tide \/ auth \/ … \/ Retry them After/);
  assert.equal(drawn("between").$tooltip, "Uploads / When they fail");
  await click("start"); // nor was there for this
  assert.match(words(), /In progress Edit text e Mark as done/);
  panel.hideDone = true; // the row goes from the list, and the task stays open
  await click("done");
  assert.equal(task(id).status, "done");
  assert.match(words(), /· finished just now .*Done Edit text e Reopen space/);
  await press("space");
  assert.equal(task(id).status, "todo");
  await click("in-task");
  assert.equal(panel.place.open, mid);
  assert.match(words(), /^tide \/ auth \/ … \/ When they fail Retry them/);
  await click("between"); // the last one that is left out
  assert.equal(panel.place.open, top);
  assert.match(words(), /^tide \/ auth Uploads/);
  await click("in-space");
  assert.deepEqual([panel.place.open, panel.place.scope, panel.place.task], [null, "space", top]);
});

test("a task says which project and space it is in", async () => {
  const add = (space, title) => JSON.parse(cli("--space", space, "add", title)).id;
  const [here, there, alone] = [add("s2", "Here"), add("s3", "There"), add("s4", "Alone")];
  host.shared["space.colors"] = { s1: "#123456", s2: "ansi1" };
  await reread();
  const color = () => drawn("in-project").kids[0].$bg;
  // The same from every tab.
  for (const scope of ["space", "project", "all"]) {
    panel.go(now(), { scope, space: panel.get(here).space, task: here });
    await press("o");
    assert.match(words(), /^tide \/ auth Here Added just now by builder /, scope);
  }
  assert.equal(color(), "#123456", "the project's");
  // Elsewhere, who made it is from another space. The project's list keeps the
  // space you were in.
  const auth = panel.place.space;
  await press("escape");
  panel.select(there);
  await press("o");
  assert.match(words(), /^tide \/ docs There Added just now by auth\/builder /);
  await click("in-project");
  assert.deepEqual([panel.place.scope, panel.place.space, panel.place.task, panel.place.open], ["project", auth, there, null]);
  await press("o");
  await click("in-space");
  assert.deepEqual([panel.place.scope, panel.place.space, panel.place.task], ["space", panel.get(there).space, there]);
  // A project that is one space is named once.
  panel.go(now(), { scope: "all", task: alone });
  await press("o");
  assert.match(words(), /^other Alone Added/);
  assert.notEqual(color(), "#123456");
  await click("in-project");
  assert.deepEqual([panel.place.scope, panel.place.space, panel.place.task], ["space", panel.get(alone).space, alone]);
  delete host.shared["space.colors"];
});

test("the pane is named after what is in it, and its path leads to the list", async () => {
  const list = panel;
  const [a, b] = [JSON.parse(cli("--space", "s2", "add", "A")).id, ask("How long?", ...LASTING)];
  const mine = { ...BESIDE, name: null };
  host.panes = [...PANES, mine];
  await reread();
  const pane = new Reader();
  const named = async (id) => {
    panel = list;
    list.select(id);
    await settle();
    panel = pane;
    host.ran = [];
    await settle();
    const names = host.ran.filter(([what]) => what === "pane.rename").map(([, { name }]) => name);
    if (names.length) mine.name = names.at(-1);
    return names;
  };
  panel = pane;
  pane.init(null, now());
  assert.deepEqual(await named(a), ["Task"], "once");
  assert.deepEqual(await named(b), [`Decision #${task(b).ask.num}`]);
  mine.name = "My own";
  assert.deepEqual(await named(a), [], "yours stays");
  host.ran = [];
  await click("in-project");
  await click("in-space");
  assert.deepEqual(host.ran, [[`herdbook.project ${a}`], [`herdbook.space ${a}`]]);
  panel = list;
  panel.command(now(), "project", a);
  await settle();
  assert.deepEqual([panel.place.scope, panel.place.task], ["project", a]);
  assert.ok(panel.list.is_focused());
  assert.equal(host.shared["herdbook.open"].id, a, "it stays open beside it");
});

test("pictures in a text, and of options", async () => {
  const dir = mkdtempSync(join(tmpdir(), "herdbook-pictures-"));
  const png = (name, w, h) => { const b = Buffer.alloc(24); b.write("\x89PNG\r\n\x1a\n\0\0\0\rIHDR", "latin1"); b.writeUInt32BE(w, 16); b.writeUInt32BE(h, 20); writeFileSync(join(dir, name), b); return join(dir, name); };
  const [line, button, wide] = [png("line.png", 800, 200), png("button.png", 100, 50), png("wide.png", 2000, 500)];
  writeFileSync(join(dir, "notes.md"), "Today:\n\n![As it is](wide.png)\n\nAnd ![](https://example.com/x.png).");
  const id = ask("Which?", "-o", "A line", "-o", "A button", "--picture", `1=${line}`, "--picture", `2=${button}`, "--file", join(dir, "notes.md"));
  rmSync(dir, { recursive: true });
  host.home = join(DIR, "..");
  await reread();
  panel.select(id);
  await press("o");
  panel.width = 432;
  assert.match(words(), /Today:|As it is/);
  const image = (i) => drawn(`picture-${i}`).kids[0];
  const size = (i) => [image(i).$w, image(i).$h];
  assert.deepEqual([size(0), size(1), size(2)], [[374, 94], [100, 50], [398, 100]], "no wider than there is room, and never larger than they are");
  assert.match(image(0).path, new RegExp(`^${DIR.split("/").pop()}/herdbook/[0-9a-f]{16}-800x200.png$`));
  await press("c");
  const { mod, props } = host.overlays.pop();
  assert.equal(mod, "herdbook-look");
  assert.deepEqual([props.at, props.open, props.all.map((p) => [p.label, p.option])], [null, true, [["A line", 0], ["A button", 1], ["As it is", undefined]]]);
  await click("picture-2");
  assert.equal(host.overlays.pop().props.at, 2);

  // The large view. A choice there is one for the list.
  const list = panel;
  host.props = { ...props, overlay: "o1" };
  panel = new Look();
  panel.init(null, now());
  panel.render(now());
  panel.size = { width: 1600, height: 900 };
  assert.match(words(), /Which\? One at a time c Close esc 1 A line 2 A button/);
  assert.equal(drawn("look-2"), null, "only the options stand side by side");
  host.ran = [];
  const key = (keystroke) => panel.key({ keystroke }, now());
  key("2");
  assert.deepEqual(host.ran, [["herdbook.key 2"]]);
  key("right");
  assert.match(words(), /1 of 3 .*1 A line $/);
  key("left");
  assert.match(words(), /3 of 3 .*As it is $/);
  key("c");
  assert.ok(drawn("look-0") && drawn("look-1"));
  host.props = null;
  panel = list;
  // Outside the app's folder there is nothing it could draw.
  host.home = null;
  assert.match(words(), /Picture: As it is/);
});

test("a movie plays in the browser", async () => {
  const dir = mkdtempSync(join(tmpdir(), "herdbook-movies-"));
  const file = (name, bytes) => { writeFileSync(join(dir, name), bytes); return join(dir, name); };
  const still = Buffer.alloc(24); still.write("\x89PNG\r\n\x1a\n\0\0\0\rIHDR", "latin1"); still.writeUInt32BE(100, 16); still.writeUInt32BE(200, 20);
  const [last, one, two, body] = [file("last.png", still), ...["one", "two", "body"].map((n) => file(`${n}.mp4`, `\0\0\0\x18ftypisom ${n}`))];
  file("notes.md", `![Now](body.mp4){still=last.png}`);
  const id = ask("Which motion?", "-o", "Slide", "-o", "Fade", "--picture", `1=${one}`, "--still", `1=${last}`, "--picture", `2=${two}`, "--still", `2=${last}`, "--file", join(dir, "notes.md"));
  // Stands in for the browser.
  const opened = join(dir, "opened");
  for (const name of ["open", "xdg-open"]) writeFileSync(join(dir, name), `#!/bin/sh\necho "$1" >> "${opened}"\n`, { mode: 0o755 });
  const { PATH } = process.env;
  process.env.PATH = `${dir}:${PATH}`;
  const list = panel;
  try {
    host.home = join(DIR, "..");
    await reread();
    panel.select(id);
    await press("o");
    const plays = async (go) => {
      go();
      const mine = panel;
      assert.ok(mine.playing, "it says that it is on its way");
      while (mine.playing) await new Promise((go) => setTimeout(go, 5));
      const page = readFileSync(readFileSync(opened, "utf8").trim().split("\n").at(-1), "utf8");
      return [...page.matchAll(/<b>(.*?)<\/b>/g)].map((m) => m[1]);
    };
    const click = (i) => drawn(`picture-${i}`).on.on_click({}, now());
    assert.deepEqual(await plays(() => click(1)), ["1. Slide", "2. Fade"], "all options, to be compared");
    assert.deepEqual(await plays(() => click(2)), ["Now"], "one in the text plays by itself");
    assert.equal(host.overlays.length, 0);

    await press("c");
    const { props } = host.overlays.pop();
    host.props = { ...props, overlay: "o1" };
    panel = new Look();
    panel.init(null, now());
    panel.render(now());
    panel.size = { width: 1600, height: 900 };
    assert.match(words(), /Play in the browser p/);
    assert.deepEqual(await plays(() => panel.key({ keystroke: "p" }, now())), ["1. Slide", "2. Fade"]);
    assert.equal(panel.trouble, null);

    // A page isn't played.
    const { options } = panel;
    panel.options = options.map((p) => ({ ...p, movie: `${"a".repeat(16)}.page` }));
    assert.match(words(), /Open in the browser p/);
    assert.equal(drawn(`play-${"a".repeat(16)}.page`).$tooltip, "Open in the browser");
    panel.options = options;
    execFileSync(BIN, ["--dir", DIR, "body", id], { input: "Without it" });
    panel.at = 2;
    panel.play(now());
    while (panel.playing) await new Promise((go) => setTimeout(go, 5));
    assert.match(words(), /this task has no such movie/);
  } finally {
    process.env.PATH = PATH;
    host.props = host.home = null;
    panel = list;
    rmSync(dir, { recursive: true });
  }
});

// A task with checks in its text, and its page.
async function checked(text = "Try it.\n\n## Phone\n- [ ] It **asks** once\n  Lock it first.\n- [x] It ends\n- [ ] - and `more`\n\nAfter that, write to us.") {
  const id = JSON.parse(cli("--space", "s2", "add", "Try the sign-in", `--text=${text}`)).id;
  await reread();
  panel.select(id);
  return id;
}

test("the checks in a text are ticked with a click, and taken back one by one", async () => {
  const id = await checked();
  assert.match(words(), /Try the sign-in .*1\/3/, "its row says how many");
  await press("o");
  assert.match(words(), /Try it\. ## Phone 1\/3 It +asks +once Add a note Lock it first\. It ends Add a note • and +more Add a note After that, write to us\. To do 1\/3/);
  const was = task(id).body;

  // The box changes at once, before the command has run.
  drawn("check-0").on.on_click({}, now());
  assert.equal(panel.isTicked(id, panel.get(id).task.checks[0], 0), true);
  assert.match(words(), /## Phone 2\/3/);
  await settle();
  assert.equal(task(id).body, was.replace("- [ ] It **asks**", "- [x] It **asks**"));
  assert.match(words(), /Ticked “It \*\*asks\*\* once” in “Try the sign-in”/);
  assert.equal(task(id).status, "todo");

  // Twice in a row is there and back, however slow it is.
  drawn("check-2").on.on_click({}, now());
  drawn("check-2").on.on_click({}, now());
  await settle();
  assert.match(task(id).body, /- \[ \] - and/);
  await click("check-2");
  assert.match(task(id).body, /- \[x\] - and/);
  await click("check-1");
  assert.match(task(id).body, /- \[ \] It ends/);
  await press("cmd-z");
  assert.match(task(id).body, /- \[x\] It ends/, "only the last one");
  assert.match(task(id).body, /- \[x\] - and/);
  assert.equal(panel.ticking.size, 0);
});

test("the keys go into the checks and out again", async () => {
  const id = await checked();
  await press("o");
  assert.equal(panel.atCheck(), null);
  await press("right");
  assert.equal(panel.atCheck(), 0);
  await press("space");
  assert.match(task(id).body, /- \[x\] It \*\*asks/);
  assert.equal(task(id).status, "todo", "the task itself isn't finished by it");
  await press("down", "down", "down");
  assert.equal(panel.atCheck(), 2);
  await press("up", "space", "left");
  assert.match(task(id).body, /- \[ \] It ends/);
  assert.equal(panel.atCheck(), null);
  assert.equal(panel.place.open, id, "its page is still there");
  await press("right");
  assert.equal(panel.atCheck(), 1, "at the first open one");
  await press("escape");
  assert.equal(panel.place.open, id);
  await press("space");
  assert.equal(task(id).status, "done");

  // On another page there is nothing to go into.
  await press("[");
  panel.select(id);
  assert.equal(panel.atCheck(), null);
});

test("a tick goes to the check that was seen, also when an agent has changed the text", async () => {
  const id = await checked("- [ ] One\n- [ ] Two");
  await press("o");
  cli("edit", id, "--text=- [ ] Zero\n- [ ] One\n- [ ] Two");
  await click("check-0");
  assert.equal(task(id).body, "- [ ] Zero\n- [x] One\n- [ ] Two");
  assert.match(words(), /1\/3/);
  cli("edit", id, "--text=- [ ] Another");
  const two = panel.get(id).task.checks.findIndex((c) => c.text === "Two");
  await click(`check-${two}`);
  assert.match(words(), /isn't in it any more/);
  assert.equal(task(id).body, "- [ ] Another");
  assert.equal(panel.ticking.size, 0);
});

test("without checks a text and its keys are as before", async () => {
  const id = await checked("Nothing to tick\n\n```\n- [ ] code\n```");
  await press("o", "right");
  assert.equal(panel.atCheck(), null);
  assert.equal(drawn("checks"), null);
  await press("space");
  assert.equal(task(id).status, "done");
});

const noteIn = (text) => `Try it.\n\n## Phone\n- [ ] It **asks** once\n  Lock it first.\n${text}- [x] It ends\n- [ ] - and \`more\`\n\nAfter that, write to us.`;
const asYou = (...args) => execFileSync(BIN, ["--dir", DIR, "--as", "you", "--space", "s2", ...args], { encoding: "utf8" });
const unsaved = () => host.shared["herdbook.remarks"] ?? {};

test("a note at a check is written right there, and saved by leaving it", async () => {
  const id = await checked();
  const was = task(id).body;
  await press("o");
  assert.equal(drawn("add-note-0").$opacity, 0, "its room is there before the mouse is");
  drawn("check-0").on.on_hover(true, now());
  assert.equal(drawn("add-note-0").$opacity, 1);
  assert.equal(drawn("add-note-1").$opacity, 0);
  await click("add-note-0");
  assert.equal(task(id).body, was, "it isn't ticked by it");
  assert.equal(focus.now, panel.remark);
  assert.equal(drawn("add-note-0").$opacity, 0);
  panel.remark.type("It asked\ntwice");
  // The page follows the field, which is a part of its own.
  panel.page.asked.length = 0;
  panel.render(now());
  assert.equal(panel.page.asked.length, 1);
  assert.ok(panel.page.asked[0] > 0);
  await press("j"); // a letter like any other, for the field
  assert.equal(panel.place.task, id);

  // What was written is there at once, before the command has run.
  panel.list.focus();
  assert.match(words(), /Lock it first\. You It asked\ntwice It ends/);
  assert.equal(task(id).body, was);
  await settle();
  const note = "  > **You:** It asked\n  > twice\n";
  assert.equal(task(id).body, noteIn(note));
  assert.match(words(), /Added a note at “It \*\*asks\*\* once” in “Try the sign-in” Undo/);
  assert.match(words(), /Lock it first\. You It asked\ntwice It ends/);
  assert.doesNotMatch(words(), /> \*\*You/);
  assert.deepEqual([unsaved(), panel.penned.size, panel.noting], [{}, 0, null]);

  // A click on it goes on with it, and nothing left of it takes it away.
  await click("note-0");
  assert.equal(panel.remark.value(), "It asked\ntwice");
  panel.remark.set_value("");
  await press("escape");
  assert.equal(task(id).body, was);
  assert.equal(focus.now, panel.list);
  assert.match(words(), /Removed the note at “It \*\*asks\*\* once” in “Try the sign-in” Undo/);
  await press("cmd-z");
  assert.equal(task(id).body, noteIn(note));
  // Opened and left as it was, it isn't written.
  await click("note-0");
  await press("escape");
  await press("cmd-z");
  assert.equal(task(id).body, was);
});

test("the keys write a note at the check they are at", async () => {
  const id = await checked();
  await press("o", "right");
  assert.match(words(), /space tick ↩ note/);
  assert.equal(drawn("add-note-0").$opacity, 1);
  await press("enter");
  assert.match(words(), /⌘↩ or esc save the note/);
  panel.remark.type("- not yet");
  panel.remark.type("\n", { secondary: true }); // ⌘↩, which first breaks the line
  await settle();
  assert.equal(task(id).body, noteIn("  > **You:** - not yet\n"));
  assert.equal(focus.now, panel.list);
  assert.equal(panel.atCheck(), 0, "and they are still there");
  await press("down", "space");
  assert.match(task(id).body, /- \[ \] It ends/);
});

test("what was noted isn't lost when the text changes under it", async () => {
  const id = await checked("- [ ] One\n- [ ] Two");
  await press("o");
  await click("add-note-1");
  panel.remark.type("Slow");
  cli("edit", id, "--text=- [ ] Zero\n- [ ] One\n- [ ] Two");
  await reread();
  assert.equal(panel.noting.n, 2);
  assert.match(words(), /One Add a note Two/);
  await press("escape");
  assert.equal(task(id).body, "- [ ] Zero\n- [ ] One\n- [ ] Two\n  > **You:** Slow");

  // Its check goes away while somebody writes: the field stays under their fingers.
  await click("note-2");
  panel.remark.type("er");
  cli("edit", id, "--untick", "--text=- [ ] Zero");
  await reread();
  assert.equal(focus.now, panel.remark);
  assert.match(words(), /this check isn't in it any more: “Two”/);
  assert.ok(drawn("remark"));
  await press("escape");
  assert.equal(task(id).body, "- [ ] Zero");
  assert.match(words(), /Not saved Slower Discard it/);
  // It comes back with its check.
  cli("edit", id, "--text=- [ ] Two\n- [ ] Zero");
  await reread();
  assert.match(words(), /Two Add a note Not saved Slower Zero/);
  await click("note-0");
  assert.equal(panel.remark.value(), "Slower");
  await press("escape");
  assert.equal(task(id).body, "- [ ] Two\n  > **You:** Slower\n- [ ] Zero");
  assert.deepEqual(unsaved(), {});
});

test("a note that the command refuses stays, and can be thrown away", async () => {
  const id = await checked("- [ ] One\n- [ ] Two");
  await press("o");
  await click("add-note-1");
  panel.remark.type("Slow");
  cli("edit", id, "--text=- [ ] One"); // and the panel hasn't seen it yet
  await press("escape");
  assert.match(words(), /isn't in it any more/);
  assert.deepEqual(Object.values(unsaved()), ["Slow"]);
  assert.equal(panel.penned.size, 0);
  await reread();
  assert.match(words(), /Not saved Slow Discard it/);
  await click("discard-0");
  assert.doesNotMatch(words(), /Slow/);
  assert.deepEqual(unsaved(), {});
  assert.equal(task(id).body, "- [ ] One");
});

test("a note is kept when the panel goes away while it is written", async () => {
  const id = await checked("- [ ] One");
  await press("o");
  await click("add-note-0");
  panel.remark.type("Half a");
  panel.close();
  assert.deepEqual(unsaved(), { [`${id}/0/One`]: "Half a" });
  panel.noting = null; // as in the next one
  panel.list.focus();
  assert.match(words(), /One Add a note Not saved Half a/);
  await click("note-0");
  panel.remark.type(" note");
  await press("escape");
  assert.equal(task(id).body, "- [ ] One\n  > **You:** Half a note");
  assert.deepEqual(unsaved(), {});
});

test("what agents note is there with their name, and isn't yours to change", async () => {
  const id = await checked("- [ ] One\n- [ ] Two");
  asYou("note", id, "1", "You", "first");
  cli("note", id, "1", "Fixed");
  await reread();
  await press("o");
  assert.match(words(), /One Add a note You You first builder Fixed Two/);
  assert.equal(drawn("note-0-1").on.on_click, undefined);
  await click("note-0");
  assert.equal(panel.remark.value(), "You first");
  assert.match(words(), /One Add a note builder Fixed Two/, "the field is in its place");
  await press("escape");
});

// Most texts are read there. It has keys of its own, and knows its tab.
const inPane = async (id) => {
  panel = new Reader();
  panel.init(null, now());
  panel.pair = "b1";
  panel.wanted = id;
  await settle();
  panel.list.focus();
  await settle();
};

test("the checks work in the pane too, with the mouse and with the keys", async () => {
  const id = await checked();
  const body = (one, ends = " ", two = "") => `Try it.\n\n## Phone\n- [x] It **asks** once\n  Lock it first.\n${one}- [${ends}] It ends\n${two}- [ ] - and \`more\`\n\nAfter that, write to us.`;
  await inPane(id);
  await click("check-0");
  await click("add-note-0");
  panel.remark.type("Twice");
  await press("escape");
  assert.equal(task(id).body, body("  > **You:** Twice\n", "x"));
  await click("check-1");

  host.ran = [];
  await press("right");
  assert.equal(panel.atCheck(), 1, "at the first open one");
  await press("down", "up", "enter");
  panel.remark.type("Late\n", { secondary: true });
  await settle();
  await press("space", "down", "home", "left");
  assert.equal(task(id).body, body("  > **You:** Twice\n", "x", "  > **You:** Late\n"));
  assert.equal(panel.atCheck(), null);
  assert.deepEqual(host.ran, [], "the list hears nothing of it");
  await press("down");
  assert.deepEqual(host.ran, [["herdbook.key down"]], "and now these are for it again");
});

test("a question can have checks as well", async () => {
  const id = ask("Ship it?", "-o", "Yes", "-o", "No");
  asYou("edit", id, "--text=Try it:\n\n- [ ] One\n- [ ] Two");
  await reread();
  await inPane(id);
  await click("check-1");
  await press("right", "enter");
  panel.remark.type("Odd");
  panel.page.asked.length = 0;
  panel.render(now());
  const [note] = panel.page.asked;
  await press("escape", "1", "left");
  assert.equal(task(id).body, "Try it:\n\n- [ ] One\n  > **You:** Odd\n- [x] Two");
  assert.equal(panel.unsent(id).choice, "Yes");
  // Each of the two fields is followed by itself.
  panel.say.focus();
  panel.say.type("Mine");
  panel.page.asked.length = 0;
  panel.render(now());
  assert.ok(panel.page.asked[0] > note);
  await press("cmd-enter");
  assert.deepEqual([task(id).answer.choice, task(id).answer.text], ["Yes", "Mine"]);
});

test("files dropped on a check go into its note", async () => {
  const id = await checked("- [ ] One\n- [ ] Two");
  await press("o");
  drawn("check-1").on.on_drop({ paths: [given("odd.txt")] }, now());
  await arrived();
  assert.equal(panel.noting.n, 1);
  assert.match(panel.remark.value(), /^\[odd\.txt\]\(/);
  await press("escape");
  assert.match(task(id).body, /- \[ \] Two\n  > \*\*You:\*\* \[odd\.txt\]\(/);
});

test("ticking several options", async () => {
  const id = ask("What next?", "--many", "-o", "One", "-o", "Two, and more", "-o", "Three", "--recommend", "1,3");
  await reread();
  assert.match(words(), /#\d+ What next\? builder asks, pick any of 3/);
  panel.select(id);
  await press("o");
  assert.match(words(), /Pick any number All Recommended None One Recommended 1 Two, and more 2 Three Recommended 3/);
  await press("cmd-enter");
  assert.match(words(), /Tick something first/);
  assert.equal(task(id).answer, null);

  const has = (...titles) => assert.deepEqual(panel.unsent(id).ticked, titles);
  const click = async (what) => { drawn(what).on.on_click({}, now()); await settle(); };
  await press("2");
  await click("option-0");
  has("Two, and more", "One");
  assert.match(words(), /Send 2 of 3/);
  await press("2", "1");
  assert.deepEqual(host.shared["herdbook.unsent"], {}, "taking the last one away doesn't say that it is none");
  await click("tick-recommended");
  has("One", "Three");
  await click("tick-all");
  has("One", "Two, and more", "Three");
  await press("0");
  has();
  assert.match(words(), /Send “None of them”/);
  await press("3", "2");
  await press("cmd-enter");
  assert.deepEqual(task(id).answer.picked, [{ option: 1, title: "Two, and more" }, { option: 2, title: "Three" }]);
  assert.doesNotMatch(words(), /Pick any number/);
  assert.match(words(), /Answered just now/);
  await press("[");
  assert.match(words(), /→ Two, and more, Three/);

  // Where only one can be chosen, there is nothing to tick.
  const one = ask("Which?", "-o", "A", "-o", "B");
  await reread();
  panel.show(now(), one);
  await settle();
  await press("0");
  assert.equal(panel.unsent(one).ticked, undefined);
  assert.equal(drawn("tick-all"), null);

  // The large view shows the same ticks.
  const list = panel;
  host.shared["herdbook.unsent"] = { q: { choice: "A", ticked: ["B", "C"] } };
  const marks = (many) => {
    host.props = { id: "q", list: "herdbook", many, all: ["A", "B", "C"].map((label, option) => ({ file: "x", width: 1, height: 1, label, option })) };
    panel = new Look();
    panel.init(null, now());
    return panel.options.filter((p) => panel.chosen(p)).map((p) => p.label);
  };
  assert.deepEqual([marks(true), marks(false)], [["B", "C"], ["A"]]);
  host.ran = [];
  for (const many of [false, true]) { marks(many); panel.open = true; panel.key({ keystroke: "0" }, now()); }
  assert.deepEqual(host.ran, [["herdbook.key 0"]], "none is an answer only where several can be ticked");
  host.props = null;
  host.shared["herdbook.unsent"] = {};
  panel = list;
});

test("Markdown in options and notes", async () => {
  const id = ask("How long?", "-o", "A week: **simple**, see https://x.example/a", "-o", "A day: safer", "-o", "Never: use `refresh`", "-o", "Later: <b>");
  await reread();
  panel.select(id);
  await press("o");
  assert.match(words(), /3 Never use\s+refresh 4/, "its marks are gone");
  assert.equal(drawn(`body-${id}-option-2/0`), null, "and it is drawn word by word, so a click there chooses");
  assert.equal(drawn(`body-${id}-option-3/0`).$selectable, false, "what can't be drawn that way is left to the app");
  assert.equal(drawn(`body-${id}-option-1/0`), null, "nothing in it to read");
  assert.ok(drawn(`link-${id}-option-0/0-0`), "a link has its card");
  cli("answer", id, "-o", "2", "Not **now**\nbut soon");
  await reread();
  assert.equal(drawn(`body-${id}-answer/0`).kids[0], "Not **now**  \nbut soon");
});

test("an answer that is held up says why", async () => {
  const id = ask("How long?", "-o", "A week", "-o", "A day");
  await reread();
  panel.select(id);
  await press("o");
  await press("1");
  writeFileSync(HOLD, "");
  await press("cmd-enter");
  const { notify } = drawing;
  mock.timers.enable({ apis: ["Date", "setTimeout"], now: Date.now() });
  try {
    panel.expected = null; // its timer runs on the real clock
    assert.match(words(), /Going to \S+ in a moment/);
    let drawn = 0;
    drawing.notify = () => drawn++;
    mock.timers.tick(task(id).finished + 5000 - Date.now());
    assert.equal(drawn, 0);
    mock.timers.tick(100);
    assert.equal(drawn, 1, "by itself, without a click");
    assert.match(words(), /Held up, maybe by unsent text in \S+’s chat/);
  } finally {
    drawing.notify = notify;
    mock.timers.reset();
    rmSync(HOLD);
  }
  await shows(/builder knows/);
});

test("a row's buttons show where the pointer is", async () => {
  const [a, b] = ["One", "Two"].map((title) => JSON.parse(cli("--space", "s2", "add", title)).id);
  await reread();
  const shown = () => [a, b].map((id) => drawn(`tools-${id}`).$opacity);
  const point = (id, on) => drawn(`row-${id}`).on.on_hover(on, now());
  assert.deepEqual(shown(), [0, 0]);
  point(a, true);
  assert.deepEqual(shown(), [1, 0]);
  // From one row to the next, whichever the app reports first.
  point(b, true);
  point(a, false);
  assert.deepEqual(shown(), [0, 1]);
  await click(`edit-${b}`);
  assert.deepEqual(shown(), [0, 0], "not while typing");
  panel.field.set_value("");
  panel.field.type("Three");
  await click(`edit-${a}`);
  assert.equal(task(b).title, "Three", "what was typed is saved");
  assert.equal(panel.field.value(), "One");
  await press("escape");
  point(b, false);
  assert.deepEqual(shown(), [0, 0]);
});

test("a link shows what its page says about itself", async () => {
  const [known, unknown] = ["http://93.184.216.34/tokens", "https://docs.example/unknown"];
  const id = JSON.parse(cli("--space", "s2", "add", "Read about tokens")).id;
  const write = (text) => execFileSync(BIN, ["--dir", DIR, "body", id], { input: text });
  write(`See [the **guide**](${known}), or ${unknown}.\n\n- \`code\`\n\n\`\`\`\n${known}\n\`\`\``);
  await reread();
  panel.select(id);
  await press("o");
  const links = () => { const out = []; const walk = (el) => { if (typeof el !== "object") return; if (el.card) out.push(el); el.kids.forEach(walk); }; walk(panel.render(now())); return out; };
  const card = (i) => { let out = []; const walk = (el) => (typeof el === "object" ? el.kids.forEach(walk) : out.push(el)); walk(links()[i].card); return out; };
  assert.equal(links().length, 2, "not the one in the code");
  assert.deepEqual(card(0), ["http://93.184.216.34/tokens"], "where it leads is there at once");
  assert.equal(links()[0].card.kids[0].kids.length, 3, "and the rest is on its way");
  execFileSync(BIN, ["--dir", DIR, "fetch", "--", known]);
  write(`Now see [the **guide**](${known}), or ${unknown}.`);
  await reread();
  for (let i = 0; i < 1000 && card(0).length < 3; i++) await new Promise((go) => setTimeout(go, 2));
  assert.deepEqual(card(0), ["Tokens, explained", "How they work", "http://93.184.216.34/tokens"]);
  assert.deepEqual(card(1), ["docs.example/unknown"]);
  const opened = [];
  links()[0].kids[0].on.on_click({}, { stop_propagation() {}, open_url: (url) => opened.push(url) });
  assert.deepEqual(opened, [known]);
  // The same in the pane, which is where most texts are read.
  const list = panel;
  panel = new Reader();
  panel.init(null, now());
  panel.wanted = id;
  await settle();
  for (let i = 0; i < 500 && card(0).length < 3; i++) await new Promise((go) => setTimeout(go, 2));
  assert.deepEqual(card(0), ["Tokens, explained", "How they work", "http://93.184.216.34/tokens"]);
  panel = list;
});

// Everything a task says, by its title.
const said = (title) => task(id(title)).body;
const note = async (text, held) => { panel.notes.type(text, held); await settle(); };
// The editor in which all of a task's text is written, and typing into it.
const full = () => panel.wholeText.editor;
const writeFull = async (text, held) => { full().type(text, held); await settle(); };

test("a description is added below the title while a task is made", async () => {
  await press("enter");
  assert.match(words(), /Add a description ⇧↩/);
  panel.field.type("Rotate");
  panel.field.type("\n", { shift: true }); // the title keeps no line break
  await settle();
  assert.match(words(), /Rotate ⌘↩/, "the field is below now");
  await note("Because\n\n- of this");
  await note("\n", { secondary: true });
  assert.equal(said("Rotate"), "Because\n\n- of this");
  assert.match(words(), /Rotate Because.*Add a description ⇧↩/, "and the next one can be typed");
  await type("No more\n");
  await press("escape");
  assert.equal(said("No more"), null);
  assert.doesNotMatch(words(), /Add a description/, "left empty, it goes away");
  assert.equal(picture(), "Rotate No more*");
});

test("title and description are changed together, and undone together", async () => {
  const a = cli("--space", "s2", "add", "--text", "Old", "--", "One") && JSON.parse(cli("list", "--all")).spaces.find((s) => s.name === "auth").tasks[0].id;
  await press("cmd-shift-z"); // reads the list
  panel.stale = true;
  await settle();
  panel.select(a);
  await press("e");
  assert.match(words(), /Old ⇧↩/);
  panel.field.type("!");
  drawn("to-text").on["on_mouse_down:left"]({}, now());
  await settle();
  assert.equal(panel.edit.on, "text", "a click goes there, and saves nothing yet");
  assert.equal(task(a).title, "One");
  await note(" and new");
  await press("escape");
  assert.equal(panel.edit.on, "title", "Escape drops nothing");
  panel.list.focus(); // and leaving keeps it
  await settle();
  assert.deepEqual([task(a).title, task(a).body], ["One!", "Old and new"]);
  await press("cmd-z");
  assert.deepEqual([task(a).title, task(a).body], ["One", "Old"], "in one step");
  await press("e");
  drawn("to-text").on["on_mouse_down:left"]({}, now());
  panel.notes.set_value("");
  panel.list.focus();
  await settle();
  assert.deepEqual([task(a).title, task(a).body], ["One", null]);
});

test("what an agent writes meanwhile isn't replaced by a title", async () => {
  await press("enter");
  await type("One\n");
  await press("escape", "e");
  cli("edit", id("One"), "--text", "From the agent");
  await type("!\n");
  assert.equal(said("One!"), "From the agent");
});

test("a description without a title isn't lost", async () => {
  await press("enter");
  drawn("to-text").on["on_mouse_down:left"]({}, now());
  await note("Look at this\nand that");
  panel.list.focus();
  await settle();
  assert.equal(said("Look at this"), "and that");
});

test("Enter works even if the field doesn't tell of it", async () => {
  await press("enter");
  const { submit } = panel.field.handlers;
  delete panel.field.handlers.submit;
  await type("One\n");
  await new Promise((go) => setTimeout(go, 70));
  await settle();
  panel.field.handlers.submit = submit;
  await press("escape");
  assert.equal(picture(), "One*");
});

test("a question and a long text aren't written in the list", async () => {
  const q = ask("Which one?", "-o", "This: because");
  cli("--space", "s2", "add", "--text", "a\n".repeat(9), "--", "Long");
  panel.stale = true;
  await settle();
  for (const one of [q, id("Long")]) {
    panel.select(one);
    await press("e");
    assert.ok(!drawn("to-text"));
    panel.field.type("\n", { shift: true });
    await settle();
    assert.equal(panel.edit, null, "so ⇧↩ is done with the title");
  }
  panel.select(q);
  panel.compose(now(), q);
  assert.equal(panel.edit, null, "what a question says is the asker's");
});

test("a long text is written in the pane", async () => {
  const long = "Why\n".repeat(12).trim();
  cli("--space", "s2", "add", "--text", long, "--", "Long");
  const { id } = JSON.parse(cli("list", "--all")).spaces.find((s) => s.name === "auth").tasks[0];
  panel = new Reader();
  panel.init(null, now());
  host.shared["herdbook.open"] = { tab: panel.tab(), id };
  await settle();
  panel.list.focus();
  await press("e");
  assert.equal(full().value(), long);
  assert.ok(drawn("whole") && drawn("save") && !drawn("done"));
  assert.equal(host.shared["herdbook.writing"], true, "nothing takes its place meanwhile");
  await writeFull("\nMore");
  await writeFull("\n", { secondary: true });
  assert.equal(task(id).body, `${long}\nMore`);
  assert.ok(!drawn("whole") && drawn("done"));
  await press("cmd-z");
  assert.equal(task(id).body, long);
  // Escape keeps it, and so does closing the pane.
  await press("e");
  await writeFull(" 1");
  await press("escape");
  assert.equal(task(id).body, `${long} 1`);
  await click("compose");
  await writeFull("2");
  host.panes = [...PANES, BESIDE];
  host.ran = [];
  const closed = () => host.ran.some(([name]) => name === "pane.close");
  host.missing = true;
  panel.leave(now());
  assert.ok(!closed(), "not before it is saved");
  await settle();
  assert.ok(!closed(), "and not if that fails");
  host.missing = false;
  panel.stale = true;
  await settle();
  assert.equal(full().value(), `${long} 12`, "and nothing is lost");
  assert.ok(drawn("whole"));
  panel.leave(now());
  await settle();
  assert.equal(task(id).body, `${long} 12`);
  assert.ok(closed());
});

// What is listed, from top to bottom. A group's name comes with its count.
const listed = () => panel.rows().map((r) => r.task?.title ?? (r.kind === "add" ? "+" : r.name ? `${r.name} ${r.count}:` : `${r.count} more`)).join(" ");
// Picks from the menu, by what the item says.
const choose = async (label) => {
  const at = panel.menu.items.findIndex((item) => item.label === label);
  assert.ok(at >= 0, `${label} is in the menu`);
  await click(`item-${at}`);
};
const ticked = () => panel.menu.items.filter((item) => item.on).map((item) => item.label);
const added = (title, ...more) => JSON.parse(cli("--space", "s2", "add", ...more, "--", title)).id;

test("the list by status, from the menu or with a key", async () => {
  const up = added("Sign-in");
  const a = added("Rotate", "--under", up);
  added("Log", "--under", a);
  added("Drop cookies", "--under", up);
  cli("start", up);
  cli("start", a);
  cli("done", added("Issue", "--under", up));
  ask("How long?", "--under", up, ...LASTING);
  ask("Which hash?", ...LASTING, "--assume", "1");
  await reread();
  const outline = listed();
  await click("view");
  assert.deepEqual(ticked(), ["Outline, arranged by hand", "Outline: waiting on you at the top", "Finished tasks"]);
  await choose("By status");
  assert.equal(panel.menu, null);
  // Of what is in progress only the deepest, and nothing that waits for what is under it.
  assert.equal(listed(), "Waiting on you 1: How long? Assumed 1: Which hash? In progress 1: Rotate To do 2: Drop cookies Log + Done 1: Issue");
  assert.match(words(), /Rotate 0\/1 now Sign-in /, "each says where it is kept, and since when");
  await press("shift-v");
  assert.deepEqual(ticked(), ["By status", "Sort by importance", "Outline: waiting on you at the top", "Finished tasks"]);
  await press("escape");
  const everything = () => { panel.viewMenu(); const { items } = panel.menu; panel.menu = null; return items.map((item) => item.label); };
  const found = everything();
  assert.equal(found.length, 8);
  assert.equal(found.at(-1), "Edit as text, or paste a list");

  const again = new Panel();
  again.init(null, now());
  assert.equal(again.byStatus, true, "it is remembered");
  await press("v");
  assert.equal(listed(), outline);
  assert.deepEqual(everything(), found, "the menu has the same in either view");
  // Sorting is something the list by status does, so it goes there.
  await press("shift-v", "2");
  assert.equal(panel.menu, null);
  assert.deepEqual([panel.byStatus, panel.sort], [true, "changed"]);
  await press("shift-v", "v");
  assert.equal(listed(), outline);
  await press("shift-v", "d");
  assert.equal(panel.hideDone, true);
});

test("the view button opens its menu and closes it", async () => {
  added("A");
  await reread();
  const at = (x, y) => ({ position: { x, y }, click_count: 1, modifiers: {} });
  // What the app tells for one press and its release: first what was pressed
  // outside of, then the element itself. Once also the other way around.
  const push = async (id, e, order = ["out", "down"]) => {
    const [button, menu] = [drawn(id), drawn("menu")];
    for (const what of order) what === "out" ? menu?.on.on_mouse_down_out?.(e, now()) : button.on["on_mouse_down:left"]?.(e, now());
    await click(id, e);
  };
  for (const order of [["out", "down"], ["down", "out"]]) {
    await push("view", at(300, 20), order);
    assert.equal(panel.menu?.by, "view");
    assert.equal(drawn("sheet"), null, "not at the bottom");
    assert.equal(panel.list.is_focused(), true, "its keys work");
    panel.over = id("A");
    assert.equal(drawn(`tools-${id("A")}`).$opacity, 0, "the rows behind it don't answer to the pointer");
    await push("view", at(300, 20), order);
    assert.equal(panel.menu, null, "the same button closes it");
  }
  await push("view", at(301, 22));
  drawn("menu").on.on_mouse_down_out(at(40, 400), now());
  assert.equal(panel.menu, null, "and so does a press anywhere else");
  await push("view", at(301, 22));
  assert.equal(panel.menu?.by, "view", "after which it opens again");
  await press("escape");
  assert.equal(panel.menu, null);
  await press("shift-v");
  await push("filter", at(330, 20));
  assert.deepEqual([panel.menu, panel.finding], [null, true], "another button closes it too");
  panel.unfilter();
  panel.actions(id("A"));
  assert.ok(drawn("sheet"), "a task's menu is where it was");
  await click("view");
  assert.equal(panel.menu.by, "view", "it takes the place of another menu");
});

test("what is important comes first, or what is new", async () => {
  const wait = () => new Promise((go) => setTimeout(go, 3));
  const up = added("Sign-in", "--importance", "high");
  await wait();
  for (const [title, ...more] of [["Under it", "--under", up], ["Low", "--importance", "low"], ["Old"], ["New"], ["High", "--importance", "high"]]) { added(title, ...more); await wait(); }
  ask("First?");
  await wait();
  ask("Second?");
  await wait();
  await reread();
  await press("v");
  assert.equal(listed(), "Waiting on you 2: First? Second? To do 5: High Under it New Old Low +", "importance carries down, a little weaker");
  assert.ok(drawn(`got-${id("Under it")}`));
  assert.ok(drawn(`when-${id("Old")}`));
  panel.width = 300;
  assert.equal(drawn(`when-${id("Old")}`), null, "the title needs the room more");
  panel.sort = "changed";
  assert.ok(drawn(`when-${id("Old")}`), "unless it is what they are sorted by");
  Object.assign(panel, { width: 400, sort: "importance" });
  cli("edit", id("Low"), "Low!");
  await reread();
  await press("shift-v");
  await choose("Sort by last changed");
  assert.match(listed(), /^Waiting on you 2: Second\? First\? To do 5: Low! High New Old Under it/);
  panel.select(id("New"));
  await press("n");
  assert.equal(panel.place.task, id("Second?"), "n goes in the same order");
  await press("escape", "shift-v");
  await choose("Sort by created");
  assert.match(listed(), /To do 5: High New Old Low! Under it/);
  panel.select(id("New"));
  await press("alt-up");
  assert.match(words(), /Sorted by created\. Press v for the outline/);
  await press("tab");
  assert.match(listed(), /To do 5: High New Old/, "nothing is arranged by hand");
});

test("what waits on you is at the top, or where it belongs", async () => {
  const up = added("Sign-in");
  added("Kid", "--under", up);
  const q = ask("How long?", "--under", up, ...LASTING);
  added("Last kid", "--under", up);
  await reread();
  assert.equal(listed(), "Waiting on you 1: How long? Tasks 3: Sign-in Kid Last kid");
  panel.select(q);
  await press("shift-v");
  await choose("Outline: waiting on you at the top");
  assert.equal(listed(), "Sign-in Kid How long? Last kid", "no group, and no other heading");
  assert.equal(panel.place.task, q);
  assert.match(words(), /n goes through it/);
  panel.select(id("Kid"));
  await press("n");
  assert.equal(panel.place.task, q);
  await press("escape", "alt-up");
  assert.equal(picture(), "Sign-in (How long?* Kid Last kid)", "it can be moved there");
  panel.select(id("Kid"));
  await press("tab");
  assert.equal(picture(), "Sign-in (How long? (Kid*) Last kid)", "and others go under it");
  await press("shift-v");
  assert.ok(!ticked().includes("Outline: waiting on you at the top"));
  await choose("Outline: waiting on you at the top");
  assert.match(listed(), /^Waiting on you 1: How long\? Kid Tasks/);
  await press("v", "shift-v");
  await choose("Outline: waiting on you at the top");
  assert.match(words(), /In the outline \(v\), what waits on you is now listed where it belongs/);
  assert.match(listed(), /^Waiting on you 1:/, "by status they have a group of their own");
});

test("adding tasks by status", async () => {
  added("Old", "--importance", "high");
  await reread();
  await press("v");
  await press("enter");
  assert.equal(panel.drawn.map((r) => r.kind).join(" "), "group task draft", "where the line was");
  await type("One\nTwo\n");
  assert.equal(listed(), "To do 3: Old Two One +");
  await type("\tThree");
  assert.match(words(), /Sorted by importance/);
  await type("\n");
  await press("escape");
  assert.equal(picture().replace("*", ""), "Old One Two Three", "in the outline they are in the order they were typed");
  panel.select(id("One"));
  await press("shift-enter");
  assert.match(words(), /Under One/);
  await type("Part\n\n"); // an empty one ends it
  assert.equal(panel.edit, null);
  assert.doesNotMatch(listed(), /One/, "now its part comes first");
  assert.equal(picture().replace("*", ""), "Old One (Part) Two Three");
  await click("another");
  await press("escape");
  await click("add-todo");
  assert.ok(panel.edit.draft);
  await press("escape");
});

test("finishing by status selects what is next", async () => {
  for (const t of ["C", "B", "A"]) { added(t); await new Promise((go) => setTimeout(go, 3)); }
  await reread();
  await press("v");
  assert.equal(listed(), "To do 3: A B C +");
  panel.select(id("A"));
  await press("space");
  assert.equal(listed(), "To do 2: B C + Done 1: A");
  assert.equal(panel.place.task, id("B"));
  await press("space", "space");
  assert.equal(listed(), "To do 0: + Done 3: C B A");
  await press("cmd-z");
  assert.equal(panel.place.task, id("C"), "undone, it is shown");
  await press("s");
  assert.equal(listed(), "In progress 1: C To do 0: + Done 2: B A");
  assert.equal(panel.place.task, id("C"));
  await press("d");
  assert.equal(listed(), "In progress 1: C To do 0: +");
});

test("only the latest finished ones, until all are asked for", async () => {
  for (let i = 1; i <= 8; i++) { cli("done", added(`T${i}`)); await new Promise((go) => setTimeout(go, 3)); }
  const old = panel.spaces;
  await reread();
  assert.notEqual(old, panel.spaces);
  await press("v");
  assert.equal(listed(), "To do 0: + Done 8: T8 T7 T6 T5 T4 3 more");
  await press("end", "enter");
  assert.equal(listed(), "To do 0: + Done 8: T8 T7 T6 T5 T4 T3 T2 T1");
  assert.equal(panel.place.task, id("T3"), "it goes on from there");
  await press("v", "v");
  assert.match(listed(), /3 more$/);
  await click("row-more");
  assert.match(listed(), /T1$/);
  // Groups fold like spaces do.
  panel.select("by:done");
  await press("left");
  assert.equal(listed(), "To do 0: + Done 8:");
  panel.reveal(id("T8") ?? task(panel.spaces.find((s) => s.name === "auth").tasks[0].id).id);
  assert.match(listed(), /Done 8: T8/);
});

test("dragging to another group changes the status", async () => {
  const [a, b] = [added("A"), added("B")];
  const q = ask("How long?");
  await reread();
  await press("v");
  cli("start", b);
  await reread();
  const status = (id) => task(id).status;
  const drag = async (what, over) => {
    drawn(`task-${what}`).on["on_mouse_down:left"]({ click_count: 1, position: { x: 150, y: 60 }, local_position: { x: 50, y: 10 }, modifiers: {} }, now());
    const bounds = { x: 100, y: 50, width: 360, height: 600 };
    const move = () => drawn("body").on.on_window_mouse_move({ pressed_button: "left", position: { x: 200, y: 90 }, bounds }, now());
    move();
    drawn(over).on.on_mouse_move({ local_position: { x: 50, y: 15 }, bounds: { ...bounds, height: 30 } }, now());
    move();
    drawn("body").on["on_window_mouse_up:left"]({}, now());
    await settle();
  };
  await drag(a, `task-${b}`);
  assert.equal(status(a), "doing");
  await drag(a, "head-by:todo");
  assert.equal(status(a), "todo");
  const changes = JSON.parse(cli("history")).length;
  await drag(a, "head-by:todo");
  await drag(q, "head-by:todo");
  assert.match(words(), /when you answer it/);
  assert.equal(JSON.parse(cli("history")).length, changes, "nothing else is changed");
  cli("done", b);
  await reread();
  await drag(a, `task-${b}`);
  assert.equal(status(a), "done");
  await drag(a, "head-by:todo");
  assert.equal(status(a), "todo", "and back");
  await drag(a, "head-asks");
  assert.equal(status(a), "waiting");
  assert.equal(listed(), "Waiting on you 2: How long? A To do 0: + Done 1: B");
  await drag(a, "head-by:todo");
  assert.equal(status(a), "todo", "unlike a question, it leaves by hand");
});

test("every status, from its menu", async () => {
  const [a, b, c, q] = [added("A"), added("B"), added("C"), ask("How long?", ...LASTING)];
  await reread();
  const status = (id) => task(id).status;
  panel.select(a);
  await press("shift-s");
  assert.deepEqual(ticked(), ["To do"]);
  assert.match(words(), /Status In progress 1 To do 2 Done 3 Waiting on you until you act 4 Landed merged, not out yet 5 Parked kept, not now 6 Dropped decided against 7/);
  assert.ok(drawn("sheet"), "in the list it is at the bottom, as other menus are");
  await press("4");
  assert.equal(panel.menu, null);
  assert.equal(status(a), "waiting");
  assert.equal(listed(), "Waiting on you 2: How long? A Tasks 2: B C", "it is with the questions");
  assert.equal(panel.place.task, a);
  panel.select(b);
  await press("n", "n");
  assert.equal(panel.place.open, a, "and among what waits");
  await press("escape", "escape");
  // The one it has already changes nothing.
  const changes = JSON.parse(cli("history")).length;
  panel.select(a);
  await press("shift-s", "enter");
  assert.equal(JSON.parse(cli("history")).length, changes);
  await press("s");
  assert.equal(status(a), "doing", "s starts it");

  // By status, one after another can be put aside.
  await press("v");
  panel.select(b);
  await press("shift-s", "6");
  assert.equal(panel.place.task, c, "the next one is selected");
  await press("shift-s", "7");
  assert.equal(listed(), "Waiting on you 1: How long? In progress 1: A To do 0: + Parked 1: B Done 1: C");
  assert.deepEqual([status(b), status(c)], ["parked", "dropped"]);
  assert.ok(task(c).finished);
  assert.equal(drawn(`tick-${b}`).$tooltip, "Parked: kept, not now");
  await press("cmd-z", "cmd-z");
  assert.deepEqual([status(b), status(c)], ["todo", "todo"]);
  // A folded group opens for it.
  panel.select(b);
  await press("shift-s", "6");
  panel.fold("by:parked", true);
  panel.select(c);
  await press("shift-s", "6");
  assert.match(listed(), /Parked 2: (B C|C B)/);
  panel.select(c);
  await press("space", "space");
  assert.equal(status(c), "todo", "finished, and reopened");

  // A question can only be dropped, and that is no answer.
  panel.select(q);
  await press("shift-s");
  assert.deepEqual(panel.menu.items.map((item) => [item.label, item.about]), [["Dropped", "without an answer"]]);
  await press("1");
  assert.deepEqual([status(q), task(q).answer], ["dropped", null]);
  await press("v");
  panel.select(q);
  await press("o");
  assert.match(words(), /Dropped just now .*Closed without an answer/);
  await click("take-back");
  assert.equal(status(q), "todo");
});

test("the status of an open task has its menu right there", async () => {
  const list = panel;
  const [a, b] = [added("A"), added("B")];
  await reread();
  list.select(a);
  await press("o");
  const e = { position: { x: 40, y: 500 }, click_count: 1, modifiers: {} };
  const push = async () => {
    const [button, menu] = [drawn("status"), drawn("menu")];
    menu?.on.on_mouse_down_out?.(e, now());
    button.on["on_mouse_down:left"](e, now());
    await click("status", e);
  };
  await push();
  assert.equal(panel.menu.by, "status");
  assert.equal(drawn("sheet"), null, "not at the bottom of the panel");
  await push();
  assert.equal(panel.menu, null, "the same button closes it");
  await push();
  await press("5");
  assert.equal(task(a).status, "landed");
  assert.match(words(), /Landed Edit text Mark as done/);

  // It stays when something else changes. Once its task is gone it closes, so
  // the keys work again.
  await press("shift-s");
  cli("start", b);
  await reread();
  assert.equal(panel.menu?.by, "status");
  cli("remove", a);
  await reread();
  assert.deepEqual([panel.menu, panel.place.open], [null, null]);
  cli("undo");
  await reread();

  // The same in the pane beside an agent.
  host.panes = [...PANES, BESIDE];
  const pane = new Reader();
  const show = async (id) => { panel = list; panel.place.open = null; list.select(id); await settle(); panel = pane; await settle(); };
  panel = pane;
  pane.init(null, now());
  await show(a);
  pane.sized({ width: 440, height: 600 });
  pane.list.focus();
  await press("shift-s");
  assert.equal(pane.menu.by, "status");
  assert.ok(drawn("menu"));
  await show(b);
  assert.equal(pane.menu, null, "it was about the other one");
  await press("shift-s", "down", "down", "enter");
  assert.equal(task(b).status, "done");
  panel = list;
});

test("a task that isn't listed by status is shown in the outline", async () => {
  const up = added("Sign-in");
  const kid = added("Kid", "--under", up);
  await reread();
  await press("v");
  assert.equal(listed(), "To do 1: Kid +");
  panel.reveal(up);
  assert.equal(panel.byStatus, true, "not if nobody asked for it");
  panel.point(now(), { id: kid, by: "builder" });
  assert.equal(panel.byStatus, true);
  panel.point(now(), { id: up, by: "builder" });
  await settle();
  assert.equal(listed(), "Sign-in Kid");
  assert.equal(panel.place.task, up);
  assert.equal(localStorage.getItem("byStatus"), "true", "the next panel is by status again");
});

test("a filter finds everything by status too", async () => {
  const up = added("Sign-in");
  cli("done", added("Sign the kid in", "--under", up));
  added("Other");
  await reread();
  await press("v", "/");
  panel.query.set_value("sign");
  assert.equal(listed(), "To do 1: Sign-in Done 1: Sign the kid in");
  panel.query.set_value("zebra");
  assert.match(words(), /No task matches/);
  panel.unfilter();
  await press(".", ".");
  assert.equal(panel.place.scope, "all");
  assert.match(words(), /New task in auth/, "elsewhere it says in which space");
  assert.match(words(), /Other now auth /);
});

// Herdr stops a drawing that takes too long, and a busy computer makes any of
// them long. There can be hundreds of spaces, and most of them are closed.
test("drawing again doesn't go through all spaces again, with tasks highlighted or not", async () => {
  const id = added("Rotate");
  await reread();
  panel.go(now(), { scope: "all" });
  await settle();
  let asked = 0;
  const { spaces } = panel;
  const many = Array.from({ length: 300 }, (_, i) => ({ id: `old${i}`, name: `old ${i}`, herdr: `gone${i}`, parent: i % 3 ? `old${i - (i % 3)}` : null, tasks: [] }));
  const counted = [...spaces, ...many].map((s) => { const { parent, ...rest } = s; return Object.defineProperty(rest, "parent", { enumerable: true, get() { asked++; return parent; } }); });
  panel.take(counted);
  for (const marks of [{}, { t7: { by: "auth/builder", ids: [id] } }]) {
    host.shared["herdbook.marks"] = marks;
    panel.render(now());
    assert.equal(panel.lit.has(id), "t7" in marks);
    asked = 0;
    panel.render(now());
    panel.render(now());
    assert.ok(asked < 50, `they were looked at ${asked} times`);
  }
  // A change makes it work them out again, and once is enough.
  asked = 0;
  panel.take([...counted]);
  panel.render(now());
  assert.ok(asked < 3000, `they were looked at ${asked} times`);
  host.shared["herdbook.marks"] = {};
});

// ---- files

const FILES = mkdtempSync(join(tmpdir(), "herdbook-files-"));
process.on("exit", () => rmSync(FILES, { recursive: true, force: true }));
const png = Buffer.alloc(24); png.write("\x89PNG\r\n\x1a\n\0\0\0\rIHDR", "latin1"); png.writeUInt32BE(80, 16); png.writeUInt32BE(40, 20);
const given = (name, bytes = name) => { const path = join(FILES, name); writeFileSync(path, bytes); return path; };
const LINK = (name) => `\\[${name}\\]\\([0-9a-f]{16}_${name}\\)`;
const SHOT = "!\\[shot\\]\\([0-9a-f]{16}-80x40\\.png\\)";
const like = (...parts) => new RegExp(`^${parts.join("")}$`);
// Drops files on what has this id. Not with the mouse: what Herdr makes of that
// can only be tried by hand.
async function drop(on, ...paths) {
  const el = drawn(on);
  assert.ok(el?.on.on_drop, `files can be dropped on ${on}`);
  el.on.on_drop({ paths }, now());
  await arrived();
}
const arrived = async () => {
  while (panel.coming) await new Promise((go) => setTimeout(go, 2));
  await settle();
};
const page = () => { let at; const walk = (el) => { if (typeof el !== "object") return; if (el.on.on_drop && el.kids.some((k) => String(k.id_).startsWith("reading-"))) at = el; el.kids.forEach(walk); }; walk(panel.render(now())); return at; };
const token = (text) => /\[[^\]]*\]\([^)]*\)/.exec(text)[0];
const dropHere = async (...paths) => { page().on.on_drop({ paths }, now()); await arrived(); };

test("files dropped on a task go to the end of its text", async () => {
  const [a, b] = [added("Rotate", "--text", "Why"), added("Log")];
  await reread();
  await drop(`task-${a}`, given("notes.txt"));
  assert.match(task(a).body, like("Why ", LINK("notes.txt")));
  await drop(`task-${b}`, given("shot.png", png), given("log.txt"));
  assert.match(task(b).body, like(SHOT, "\n", LINK("log.txt")));
  assert.match(words(), /Undo/);
  await press("cmd-z");
  assert.equal(task(b).body, null);
  // Elsewhere in the list nobody can say where they should go.
  await drop("rows", given("log.txt"));
  assert.match(words(), /Drop it on a task/);
  // A task that is dragged to another place in the list comes as a path too.
  await drop(`task-${a}`, `/${mentioned(b, "Log")}`);
  await drop(`task-${a}`, ...panel.mention(b));
  assert.match(task(a).body, like("Why ", LINK("notes.txt")));
  assert.doesNotMatch(words(), /weren't attached|No such file/, "and nobody tried to copy it");
});

test("files dropped while writing land where the cursor is", async () => {
  host.home = join(DIR, "..");
  const id = added("Rotate", "--text", "One two");
  await reread();
  panel.select(id);
  await press("o", "e");
  full().set_selected_range({ start: 3, end: 3 });
  await dropHere(given("shot.png", png));
  assert.match(full().value(), like("One\n", SHOT, "\n two"));
  assert.ok(panel.edit, "it goes on");
  assert.equal(task(id).body, "One two", "and is saved with the rest");
  assert.ok(drawn("preview-0"), "the field shows the picture");
  full().type("!");
  panel.commit(now(), false);
  await settle();
  assert.match(task(id).body, like("One\n", SHOT, "\n two!"));

  // In the list, below a title. A picture takes more room than there is, so it is
  // saved at once only when nobody writes.
  const other = added("Log", "--text", "See");
  await reread();
  await press("escape", "escape");
  panel.select(other);
  await press("e");
  await drop("rows", given("notes.txt"));
  assert.match(panel.notes.value(), like("See ", LINK("notes.txt")), "also while the title has the cursor");
  await press("escape");
  assert.equal(task(other).body, "See");
  await press("enter");
  await type("New");
  await drop("rows", given("notes.txt"));
  await type("\n");
  assert.match(fresh().flatMap((s) => s.tasks).find((t) => t.title === "New").body, like(LINK("notes.txt")), "a new task too");
});

test("going to get a file saves the text, and the file lands where the cursor was", async () => {
  const id = added("Rotate", "--text", "One two");
  await reread();
  panel.select(id);
  await press("o", "e");
  full().type(" three  ");
  full().set_selected_range({ start: 4, end: 4 });
  panel.list.focus(); // as when another app comes to the front
  await settle();
  assert.equal(panel.edit, null);
  assert.equal(task(id).body, "One two three");
  await dropHere(given("notes.txt"));
  assert.match(task(id).body, like("One ", LINK("notes.txt"), " two three"));
  await dropHere(given("log.txt"));
  assert.match(task(id).body, like("One ", LINK("notes.txt"), " ", LINK("log.txt"), " two three"), "the next one comes after it");
  // Nobody remembers for long where they were.
  panel.parted.when -= 11 * 60_000;
  await dropHere(given("late.txt"));
  assert.match(task(id).body, like("One ", LINK("notes.txt"), " ", LINK("log.txt"), " two three ", LINK("late.txt")));
  // Somebody else has written there since, and the place means nothing now.
  cli("edit", id, "--text", "Something else");
  await reread();
  await dropHere(given("notes.txt"));
  assert.match(task(id).body, like("Something else ", LINK("notes.txt")));
});

test("files on a note go to the agent with the answer", async () => {
  host.home = join(DIR, "..");
  const id = ask("How long?", ...LASTING);
  await reread();
  panel.select(id);
  // On its row, it waits in the note until that is sent.
  await drop(`task-${id}`, given("notes.txt"));
  assert.match(host.shared["herdbook.unsent"][id].text, like(LINK("notes.txt")));
  await press("o");
  assert.match(panel.say.value(), like(LINK("notes.txt")));
  await dropHere(given("shot.png", png));
  assert.match(panel.say.value(), like(LINK("notes.txt"), "\n", SHOT, "\n"));
  assert.ok(drawn("preview-0"));
  await press("1", "cmd-enter");
  assert.match(task(id).answer.text, like(LINK("notes.txt"), "\n", SHOT));
  assert.ok(drawn("picture-0"), "what was sent shows it");
  await click("picture-0");
  assert.equal(host.overlays.at(-1).props.all.length, 1);
  assert.equal(host.overlays.at(-1).props.at, 0);
  while (!existsSync(SENT) || !readFileSync(SENT, "utf8").includes("notes.txt")) await new Promise((go) => setTimeout(go, 20));
  assert.match(readFileSync(SENT, "utf8"), new RegExp(`\\[notes.txt\\]\\(${DIR}/herdbook/`), "with the whole path");
  await dropHere(given("log.txt"));
  assert.match(words(), /Take it back first/);
});

test("the Attach button asks for files, and the field stays open", async () => {
  const id = added("Rotate", "--text", "See");
  await reread();
  panel.select(id);
  await press("o", "e");
  let there;
  let asked = 0;
  host.pick = () => { asked++; panel.list.focus(); there = panel.edit; panel.list.focus(); return [given("notes.txt"), given("log.txt")]; };
  await Promise.all([click("attach"), click("attach")]);
  await arrived();
  assert.equal(asked, 1, "one window at a time");
  assert.ok(there, "the system's window takes the keyboard, and that isn't leaving");
  assert.equal(host.asked.multiple, true);
  assert.match(full().value(), like("See\n", LINK("notes.txt"), "\n", LINK("log.txt"), "\n"));
  assert.ok(!panel.list.is_focused(), "one can go on writing");
  host.pick = () => null;
  await click("attach");
  await arrived();
  assert.ok(panel.edit);
  panel.list.focus();
  await settle();
  assert.equal(panel.edit, null, "leaving saves again");
  assert.match(task(id).body, /log/);
});

// The field is filled while the page is drawn, and takes no chips until that is over.
test("a file on an unsent note is one piece there when its question is opened again", async () => {
  const [a, b] = [ask("How long?", ...LASTING), ask("How often?", ...LASTING)];
  await reread();
  panel.go(now(), { task: a, open: a });
  await settle();
  await dropHere(given("notes.txt", "x"));
  const { text } = host.shared["herdbook.unsent"][a];
  panel.go(now(), { task: b, open: b });
  await settle();
  assert.deepEqual([panel.say.value(), panel.say.tokens], ["", []]);
  panel.go(now(), { task: a, open: a });
  await settle();
  assert.equal(panel.say.value(), text);
  assert.deepEqual(panel.say.selected_range(), { start: text.length, end: text.length }, "the next one comes after it");
  assert.deepEqual(panel.say.tokens.map(({ range, token }) => [text.slice(range.start, range.end), token.label]), [[token(text), "notes.txt"]]);
});

// Only where the system can say what was copied, and never what a person did.
test("pasting a picture attaches it", { skip: process.platform !== "darwin" }, async () => {
  const [board, picture] = [`herdbook-panel-${process.pid}`, given("copied.png", png)];
  const copy = (what) => execFileSync("osascript", ["-l", "JavaScript", "-e", `ObjC.import('AppKit'); const b = $.NSPasteboard.pasteboardWithName('${board}'); b.clearContents; ${what}`]);
  process.env.HERDBOOK_PASTEBOARD = board;
  try {
    copy(`b.setDataForType($.NSData.dataWithContentsOfFile('${picture}'), 'public.png')`);
    const [id, asked] = [added("Rotate", "--text", "See"), ask("How long?", ...LASTING)];
    await reread();
    panel.select(id);
    await press("o", "e");
    full().handlers.paste_other({}, now());
    await arrived();
    assert.match(full().value(), /^See\n!\[Pasted picture\]\([0-9a-f]{16}-80x40\.png\)\n$/);
    panel.list.focus();
    await settle();
    panel.go(now(), { task: asked, open: asked });
    await settle();
    panel.say.focus();
    panel.say.handlers.paste_other({}, now());
    await arrived();
    assert.match(panel.say.value(), /^!\[Pasted picture\]/);
    copy("b.releaseGlobally");
    panel.say.handlers.paste_other({}, now());
    await arrived();
    assert.match(words(), /nothing to attach/);
  } finally {
    delete process.env.HERDBOOK_PASTEBOARD;
  }
});

test("one file that can't be attached doesn't stop the others", async () => {
  const id = added("Rotate");
  await reread();
  await drop(`task-${id}`, join(FILES, "gone.txt"), given("notes.txt"), FILES);
  assert.match(task(id).body, like(LINK("notes.txt")));
  assert.match(words(), /2 files weren't attached. gone.txt: /);
  // It shows that it is going on, and another drop waits for its turn.
  host.slow = 300;
  const el = drawn(`task-${id}`);
  el.on.on_drop({ paths: [given("a.txt"), given("b.txt")] }, now());
  el.on.on_drop({ paths: [given("c.txt")] }, now());
  await new Promise((go) => setTimeout(go, 450));
  assert.match(words(), /Attaching 2 of 2/);
  while (host.calls.filter((c) => c.includes("edit")).length < 3) await new Promise((go) => setTimeout(go, 20));
  await arrived();
  assert.match(task(id).body, new RegExp(["notes", "a", "b", "c"].map((n) => LINK(`${n}.txt`)).join("[^]*")));
});

test("a click on a file shows it in its folder", async () => {
  const id = added("Rotate");
  await reread();
  await drop(`task-${id}`, given("notes.txt"));
  panel.select(id);
  await press("o");
  let link;
  const walk = (el) => { if (typeof el !== "object") return; if (String(el.id_).startsWith("file-")) link = el; el.kids.forEach(walk); };
  walk(panel.render(now()));
  link.on.on_click({}, now());
  while (!existsSync(REVEALED)) await new Promise((go) => setTimeout(go, 5));
  assert.match(readFileSync(REVEALED, "utf8"), new RegExp(process.platform === "darwin" ? "^-R .*_notes\\.txt$" : "/herdbook$", "m"));
  // In a text the app draws by itself, a click only gives the address.
  const opened = [];
  const text = panel.markdown("x", "y");
  text.on.on_link_click("file:///etc/hosts", { ...now(), open_url: (url) => opened.push(url) });
  assert.deepEqual(opened, []);
});

test("without a backup of the day the panel says so, once", async () => {
  const folder = `${DIR}/herdbook/backups`;
  mkdirSync(`${DIR}/herdbook`, { recursive: true });
  rmSync(folder, { recursive: true, force: true });
  writeFileSync(folder, "in the way");
  try {
    await press("enter");
    await type("One\n");
    await press("escape");
    assert.equal(picture(), "One*", "the change is made");
    assert.match(words(), /No backup of the list: /);
    panel.note = null;
    await press("space");
    assert.doesNotMatch(words(), /No backup/, "not with every change");

    // An agent's change could not make one either: a panel that opens says it.
    panel = new Panel();
    panel.init(null, now());
    await settle();
    assert.match(words(), /No backup of the list: /);
  } finally {
    rmSync(folder, { force: true });
    rmSync(`${DIR}/herdbook/backup-failed`, { force: true });
  }
});

// ---- labels

const labels = (id) => task(id).labels;
const items = () => panel.menu.items.map((item) => item.label);
// Enter in the field, which tells it by itself.
const enter = async () => { panel.tags.handlers.submit({}, now()); await settle(); };
const typing = async (text) => { panel.tags.set_value(""); panel.tags.type(text); await settle(); };

test("labels are picked in a menu at the row, and saved as one change", async () => {
  const id = added("Rotate tokens", "--label", "ci");
  added("Other", "--label", "docs");
  await reread();
  panel.select(id);
  await press("t");
  assert.equal(panel.writing, panel.tags, "the keyboard is in its field");
  assert.ok(drawn("menu"), "beside the row");
  assert.deepEqual(items(), ["ci", "docs"]);
  assert.deepEqual(ticked(), ["ci"]);
  await choose("docs");
  await choose("ci");
  await typing("Needs  Review");
  assert.deepEqual(items(), ["New label “Needs Review”"]);
  await press("enter"); // the key is the field's
  await enter();
  assert.equal(panel.tags.value(), "", "for the next one");
  assert.deepEqual(ticked(), ["docs", "Needs Review"]);
  assert.deepEqual(labels(id), ["ci"], "nothing is saved while it is open");
  await press("escape");
  assert.equal(panel.menu, null);
  assert.ok(panel.list.is_focused());
  assert.deepEqual(labels(id), ["docs", "Needs Review"]);
  await press("cmd-z");
  assert.deepEqual(labels(id), ["ci"], "all of them at once");
});

test("the labels menu finds by any part, moves with the arrows and keeps what is typed to itself", async () => {
  const id = added("Rotate tokens", "--label", "server", "--label", "security");
  const other = added("Other", "--label", "docs");
  await reread();
  panel.select(id);
  await press("t", "j", "k");
  assert.equal(panel.place.task, id, "letters are typed, not moves");
  await typing("se");
  assert.deepEqual(items(), ["server", "security", "New label “se”"]);
  await press("down");
  await enter();
  assert.deepEqual(ticked(), ["server"], "security, the second, is off");
  await typing("DOCS");
  assert.deepEqual(items(), ["docs"], "it is one whatever its case");
  await enter();
  panel.list.focus(); // the keyboard goes elsewhere
  await settle();
  assert.equal(panel.menu, null);
  assert.deepEqual(labels(id), ["server", "docs"]);
  assert.deepEqual(labels(other), ["docs"]);
  await press("t", "escape");
  assert.equal(JSON.parse(cli("history", "--limit", "1"))[0].label, "Change the labels of “Rotate tokens”", "nothing changed, nothing recorded");
});

test("what closes the labels menu saves it, and leaves others' labels alone", async () => {
  const id = added("Rotate tokens", "--label", "ci");
  await reread();
  panel.select(id);
  await press("t");
  await typing("docs");
  await enter();
  cli("label", id, "agent"); // meanwhile
  await reread();
  drawn("menu").on.on_mouse_down_out({ position: { x: 1, y: 1 } }, now());
  await settle();
  panel.list.focus(); // as the press does
  assert.equal(panel.menu, null);
  assert.deepEqual(labels(id), ["ci", "agent", "docs"]);

  await press("t");
  await typing("ui");
  await enter();
  panel.go(now(), { scope: "project" }); // another view
  await settle();
  assert.ok(panel.list.is_focused(), "or the keys would go to a field that isn't there");
  assert.deepEqual(labels(id), ["ci", "agent", "docs", "ui"]);

  await press("t");
  await choose("ui");
  drawn("rows").on.on_scroll_wheel({ delta: { x: 0, y: -40 } }, now());
  await settle();
  assert.deepEqual(labels(id), ["ci", "agent", "docs"]);

  await press("t");
  await typing("gone");
  await enter();
  cli("remove", id);
  await reread();
  assert.equal(panel.menu, null);
  assert.ok(panel.list.is_focused());
  assert.ok(!panel.note?.bad, "nothing to complain about");
});

test("a task's page shows all its labels, and changes them", async () => {
  const id = added("Rotate tokens", "--label", "ci", "--label", "docs");
  await reread();
  panel.select(id);
  await press("o");
  assert.match(words(), /ci docs Change labels/);
  await click("labels");
  assert.deepEqual(ticked(), ["ci", "docs"]);
  await choose("ci");
  await click("labels"); // the button closes it again
  assert.equal(panel.menu, null);
  assert.deepEqual(labels(id), ["docs"]);
  await press("t");
  assert.ok(panel.menu, "and so does the key");
  await press("escape");
  assert.equal(panel.place.open, id, "escape closes the menu alone");
});

test("a press on a label shows only what has it, and says how to end that", async () => {
  const up = added("Sign-in");
  const a = added("Say how to move", "--under", up, "--label", "docs");
  added("Other", "--under", up, "--label", "api docs");
  await reread();
  const press_ = async () => click(`label-${a}-0`);
  await press_();
  assert.equal(panel.finding, true);
  assert.equal(panel.query.value(), "#docs");
  assert.deepEqual(panel.rows().map((r) => r.task.title), ["Sign-in", "Say how to move"]);
  assert.ok(panel.list.is_focused(), "the keys are still the list's");
  assert.ok(drawn("unfilter"), "with a way out");
  await press("down");
  assert.equal(panel.at().task.title, "Say how to move");
  await press_();
  assert.equal(panel.finding, false, "the same again shows all");
  await press_();
  await press("escape");
  assert.equal(panel.finding, false);
  await press_();
  await click("unfilter");
  assert.equal(panel.finding, false);

  // From its page, back to the list.
  panel.select(a);
  await press("o");
  await click("label-0");
  assert.equal(panel.place.open, null);
  assert.equal(panel.query.value(), "#docs");

  // Typed words find labels too.
  panel.query.set_value("docs");
  assert.deepEqual(panel.rows().map((r) => r.task.title), ["Sign-in", "Say how to move", "Other"]);
});

test("as many labels as fit, and a count", async () => {
  const id = added("Rotate tokens", "--label", "server", "--label", "security", "--label", "release blocker");
  await reread();
  panel.sized({ width: 280, height: 600 });
  assert.match(words(), /server security \+1 /);
  panel.sized({ width: 900, height: 600 });
  assert.match(words(), /server security release blocker /);
  assert.equal(drawn(`labels-${id}`), null);
});

test("a task made from a row of the plan has the row's labels, which aren't copied", async () => {
  await withPlan(async () => {
    await press(".", ".", ".");
    assert.match(words(), /P1 server/);
    panel.select(key("S1.2"));
    await press("t");
    assert.equal(panel.menu, null, "the plan is read-only");
    cli("--space", "s2", "add", "--plan", "S1.2", "--repo", host.spaces.find((s) => s.id === "s1").folder);
    await reread();
    await press(".");
    await look();
    const id = panel.rows().find((r) => r.task).id;
    assert.deepEqual(labels(id), [], "they are the plan's");
    panel.select(id);
    assert.match(words(), /P1 server/);
    panel.query.set_value("#server");
    panel.finding = true;
    assert.deepEqual(panel.rows().map((r) => r.id), [id]);
    panel.unfilter();
    await press("t");
    assert.deepEqual(panel.menu.items.map((item) => [item.label, item.on, item.about]), [["P1", true, "from the plan"], ["server", true, "from the plan"]]);
    await choose("server");
    await press("escape");
    assert.deepEqual(labels(id), []);
  });
});

test("the pane changes labels too, and filters the list", async () => {
  const id = added("Rotate tokens", "--label", "ci");
  host.panes = [...PANES, BESIDE];
  await reread();
  const list = panel;
  list.select(id);
  await settle();
  const pane = (panel = new Reader());
  panel.init(null, now());
  await settle();
  panel.list.focus();
  await press("t");
  await typing("docs");
  await enter();
  await press("escape");
  assert.deepEqual(labels(id), ["ci", "docs"]);
  await press("w");
  assert.equal(panel.menu.by, "waits");
  await press("escape");
  host.ran = [];
  await click("label-0");
  assert.deepEqual(host.ran, [["herdbook.only ci"]]);
  panel = list;
  await reread();
  panel.command(now(), "only", "ci");
  await settle();
  assert.equal(panel.query.value(), "#ci");
});

// Herdr stops a drawing that takes too long. Every row asks for its labels and
// for what it waits for, and both come from going through many tasks.
test("drawing again costs no more for labels and waiting, however long the list is", async () => {
  await withPlan(async () => {
    cli("--space", "s2", "add", "--plan", "S1.2", "--repo", host.spaces.find((s) => s.id === "s1").folder);
    await reread();
    await press(".", ".", "."); // the plan is read when it is first shown
    await look();
    await press(".");
    let asked = 0;
    const spy = (task) => {
      const counted = Object.fromEntries(["labels", "plan", "waits_for", "blocked_by"].map((key) => {
        const value = task[key];
        return [key, { enumerable: true, get: () => (asked++, value) }];
      }));
      return Object.defineProperties({ ...task, kids: task.kids.map(spy) }, counted);
    };
    const { spaces } = panel;
    const one = spaces.flatMap((s) => s.tasks)[0];
    // What two drawings ask of the tasks, with `n` more of them in the project.
    const drawing = async (n, how) => {
      const more = Array.from({ length: n }, (_, i) => ({ id: `more${i}`, name: `more ${i}`, herdr: null, parent: panel.members()[0].id, tasks: [spy({ ...one, id: `m${i}`, title: `One of many ${i}`, body: "x", plan: null, labels: ["docs"], waits_for: [one.id], blocked_by: [one.id] })] }));
      panel.menu = null;
      panel.take([...spaces.map((s) => ({ ...s, tasks: s.tasks.map(spy) })), ...more]);
      panel.go(now(), { scope: "project" });
      await settle();
      const row = panel.rows().find((r) => r.kind === "task").id;
      panel.select(row);
      if (how === "page") panel.go(now(), { open: row, task: row });
      else if (how) await press(how);
      panel.render(now());
      assert.equal(Boolean(panel.menu), how === "t" || how === "w");
      asked = 0;
      panel.render(now());
      panel.render(now());
      return asked;
    };
    for (const how of [null, "t", "w", "page"]) {
      const [few, many] = [await drawing(150, how), await drawing(600, how)];
      assert.ok(many <= few + 50, `${few} with 150 more tasks, ${many} with 600${how ? `, ${how}` : ""}`);
    }
  });
});

// ---- waiting for another task

const waitsOn = (id) => task(id).waits_for;
const found = async () => { panel.seek.handlers.submit({}, now()); await settle(); };
const sought = async (text) => { panel.seek.set_value(""); panel.seek.type(text); await settle(); };

test("what a task waits for is picked in a menu at the row, and saved as one change", async () => {
  const release = added("Release");
  added("Write notes", "--under", release);
  const review = added("Review");
  const audit = added("Audit");
  await reread();
  panel.select(review);
  await press("w");
  assert.equal(panel.writing, panel.seek, "the keyboard is in its field");
  assert.match(words(), /save and close/, "the keys of this menu");
  assert.deepEqual(items(), ["Release", "Audit", "Write notes"], "those beside it first");
  await found();
  await press("down");
  await found();
  assert.deepEqual(panel.menu.items.map((item) => item.on), [true, true, false]);
  assert.deepEqual(waitsOn(review), [], "not before the menu closes");
  await press("escape");
  assert.deepEqual(waitsOn(review), [release, audit]);
  assert.ok(panel.list.is_focused());
  assert.match(words(), /waits for “Release”, “Audit”/);
  await press("cmd-z");
  assert.deepEqual(waitsOn(review), [], "one change");
  assert.doesNotMatch(words(), /waits for/);
});

test("the menu of what to wait for offers nothing that would be refused", async () => {
  const whole = added("Whole");
  added("Part", "--under", whole);
  const first = added("First");
  cli("wait-for", first, whole);
  const later = added("Later");
  const old = added("Old one");
  cli("wait-for", later, old);
  cli("done", old);
  const number = task(ask("Which way?")).ask.num;
  await reread();
  panel.select(whole);
  await press("w");
  assert.deepEqual(items(), ["Later", "Which way?"], "not its part, not what waits for it, nothing finished");
  await press("escape");

  panel.select(later);
  await press("w");
  assert.deepEqual(items(), ["Old one", "Whole", "First", "Which way?", "Part"], "what it waits for, finished or not, comes first");
  assert.equal(panel.menu.items[0].about, "finished");
  await sought("fir");
  assert.deepEqual(items(), ["First"]);
  await sought(`#${number}`);
  assert.deepEqual(items(), ["Which way?"]);
  await sought(first);
  assert.deepEqual(items(), ["First"]);
  await sought("nothing like it");
  assert.match(words(), /No open task it could wait for/);
});

test("a task that waits says so until the others are over, and the foot says when it can start", async () => {
  const review = added("Review");
  const deploy = added("Deploy");
  cli("wait-for", deploy, review);
  await reread();
  await press("v");
  const waiting = "To do 1: Review + Waiting on another task 1: Deploy";
  assert.equal(listed(), waiting);
  panel.select(review);
  await press("space");
  assert.match(panel.note.text, /^Finished “Review”\. “Deploy” can start$/);
  assert.match(listed(), /^To do 1: Deploy \+/);
  await press("cmd-z");
  assert.equal(listed(), waiting, "reopened, it waits again");

  // The same when somebody else does it, however it goes.
  for (const over of [["done", review], ["status", review, "dropped"], ["remove", review]]) {
    panel.note = null;
    cli(...over);
    await reread();
    assert.equal(panel.note?.text, "“Deploy” can start", over[0]);
    cli("undo");
    await reread();
    assert.equal(listed(), waiting, `undo of ${over[0]}`);
  }

  // A group is no status to drag it from or to.
  const row = panel.rows().find((r) => r.name === "To do").id;
  panel.drag = { id: deploy, on: true, moving: new Set([deploy]) };
  panel.aim(now(), { id: row, part: 0.5, want: 0 });
  assert.equal(panel.drag.to, null);
  panel.drag = { id: review, on: true, moving: new Set([review]) };
  panel.aim(now(), { id: deploy, part: 0.5, want: 0 });
  assert.equal(panel.drag.to, null);
  panel.drag = null;
});

test("a task's page says what it waits for and what it holds up, each a way there", async () => {
  const review = added("Review");
  const deploy = added("Deploy");
  cli("wait-for", deploy, review);
  await reread();
  panel.go(now(), { open: deploy, task: deploy });
  await settle();
  assert.match(words(), /Waits for “Review” Change/);
  await click(`need-${review}`);
  assert.equal(panel.place.open, review);
  assert.match(words(), /Holds up “Deploy”/);
  assert.match(words(), /Wait for a task/);
  await click(`holds-${deploy}`);
  assert.equal(panel.place.open, deploy);
  await click("waits");
  assert.equal(panel.menu.by, "waits");
  assert.deepEqual(items(), ["Review"]);
  await found(); // ticked off
  await press("escape");
  assert.deepEqual(waitsOn(deploy), []);
  assert.doesNotMatch(words(), /Waits for/);
});

// ---- the history

const { historyRows, between, topsOf, dayName } = await import("../mods/herdbook/history.js");
const { DatabaseSync } = await import("node:sqlite");
// A command that the panel started may still be writing.
const openList = () => { const db = new DatabaseSync(join(DIR, "herdbook.db")); db.exec("pragma busy_timeout = 5000"); return db; };
// As the person, at a terminal of their own.
const mine = (...args) => JSON.parse(execFileSync(BIN, ["--dir", DIR, "--json", ...args], { encoding: "utf8" }));
const entries = () => mine("history", "-n", "200");
const numberOf = (label) => entries().find((e) => e.label === label).n;
// Puts an hour between all so far and what comes, and somebody else's change.
const fence = () => {
  const db = openList();
  db.exec("update change set at = at - 3600000");
  db.close();
  cli("--space", "s2", "add", "The agent's");
};
const has = (id) => Boolean(drawn(id));
const menu = () => (panel.menu?.items ?? []).map((item) => item.label);
const take = (label) => click(`item-${menu().indexOf(label)}`);

test("z shows the history where no pane fits, and what is undone there the list follows", async () => {
  fence();
  mine("--space", "s2", "add", "Rotate");
  mine("--space", "s2", "add", "A slip");
  await reread();
  await press("z");
  assert.equal(panel.place.open, "history");
  assert.match(words(), /^History Undo Redo .*Today .*Add “A slip” .*Add “Rotate” .*Add “The agent's” /);
  assert.match(words(), /⌘Z takes back your own changes only\. A backup is kept for each of the last 14 days\./);
  const rotate = numberOf("Add “Rotate”");
  await click(`change-${rotate}`);
  assert.deepEqual(menu(), ["Undo everything from here on", "Undo only this", "Show the task"]);
  assert.equal(panel.menu.items[0].about, "2 changes");
  await take("Undo everything from here on");
  assert.equal(picture(), "The agent's*", "the agent's stays");
  assert.match(words(), /Undid 2 changes/);
  assert.equal(panel.place.open, "history");
  assert.match(words(), /Add “Rotate” undone /, "it is read again");
  // Redo goes the other way: the one undone last comes first.
  await click(`change-${rotate}`);
  assert.deepEqual(menu(), ["Redo only this"]);
  await click(`change-${numberOf("Add “A slip”")}`);
  assert.deepEqual(menu().slice(0, 2), ["Redo everything up to here", "Redo only this"]);
  // The button closes it again.
  await click(`change-${numberOf("Add “A slip”")}`);
  assert.equal(panel.menu, null);
  await click("history-redo");
  assert.match(picture(), /^The agent's Rotate/);
  await press("escape");
  assert.equal(panel.place.open, null);
  assert.ok(panel.list.is_focused());
});

test("a change in the history, with the keys", async () => {
  fence();
  mine("--space", "s2", "add", "Rotate");
  await reread();
  await press("z", "down", "enter");
  assert.equal(panel.menu.by, `change-${numberOf("Add “Rotate”")}`);
  await press("enter");
  assert.equal(picture(), "The agent's*");
  assert.match(words(), /Undid: Add “Rotate” Undo /);
  await press("cmd-z");
  assert.equal(picture(), "The agent's Rotate*", "which ⌘Z takes back");
  assert.equal(panel.place.open, "history", "it stays, though the list went to that task");
  // Keys for tasks do nothing to what the history covers: space opens the menu
  // of the change the keys are on.
  await press("backspace", "p", "space");
  assert.equal(picture(), "The agent's Rotate*");
  assert.ok(panel.menu);
  await press("escape", "?");
  assert.match(words(), /Close the history/);
  await press("escape", "z");
  assert.equal(panel.place.open, null);
});

test("a run is one block that opens, with one button", async () => {
  fence();
  for (const title of ["One", "Two", "Three", "Four"]) mine("--space", "s2", "add", title);
  await reread();
  await press("z");
  const block = `run-${numberOf("Add “One”")}`;
  assert.match(words(), /4 changes .*Undo all 4/);
  assert.doesNotMatch(words(), /Add “Two”/, "closed");
  await click(block);
  assert.match(words(), /Add “Four” .*Add “Three” .*Add “Two” .*Add “One”/);
  await click(block);
  assert.doesNotMatch(words(), /Add “Two”/);
  await click(`all-${numberOf("Add “One”")}`);
  assert.equal(picture(), "The agent's*");
  assert.deepEqual(host.calls.findLast((args) => args.includes("undo")).slice(-2), ["undo", "--run"], "your latest run, as ⌥⌘Z undoes it");
  assert.match(words(), /Undid 4 changes/);
  assert.match(words(), /Redo all 4/);
  await click(`all-${numberOf("Add “One”")}`);
  assert.equal(picture(), "The agent's* One Two Three Four");
});

test("a run that others came after goes back as one change", async () => {
  fence();
  for (const title of ["One", "Two", "Three", "Four"]) mine("--space", "s2", "add", title);
  cli("--space", "s2", "add", "Since");
  mine("--space", "s2", "add", "Mine, later");
  await reread();
  await press("z");
  const one = numberOf("Add “One”");
  await click(`all-${one}`);
  assert.equal(picture(), "The agent's* Since Mine, later");
  assert.equal(host.calls.findLast((args) => args.includes("undo")).at(-2), "--only");
  assert.equal(entries()[0].label, "Undo 4 changes");
});

test("what can't be taken back any more says why", async () => {
  fence();
  const id = mine("--space", "s2", "add", "Rotate").id;
  mine("edit", id, "Rotate the tokens");
  cli("edit", id, "Renew them");
  await reread();
  await press("z");
  await click(`change-${entries().find((e) => e.by === "you" && e.label.startsWith("Edit")).n}`);
  assert.ok(menu().includes("Can't be undone: changed since"), menu().join(", "));
  const off = drawn(`item-${menu().indexOf("Can't be undone: changed since")}`);
  assert.equal(off.on.on_click, undefined);
});

test("the pane shows the history, and the list beside it goes on", async () => {
  const list = panel;
  host.panes = [...PANES];
  fence();
  const id = ask("How long?", ...LASTING);
  mine("--space", "s2", "add", "Rotate");
  await reread();
  list.select(id);
  await settle();
  host.ran = [];
  await press("z");
  assert.deepEqual(host.ran[0], ["pane.split", { direction: "right", pane: "p1", mod: "herdbook-read" }]);
  assert.equal(list.place.open, null);
  host.panes = [...PANES, BESIDE];
  await settle();
  assert.deepEqual(host.shared["herdbook.open"], { tab: "b1", id: "history" });
  // It opened for this, so it goes with it.
  host.ran = [];
  await press("z");
  assert.ok(host.ran.some(([what, of]) => what === "pane.close" && of.pane === "p3"));
  host.panes = [...PANES];
  await press("z");
  host.panes = [...PANES, BESIDE];
  await settle();
  // A key for the question that is selected brings the question back first, so
  // that nothing is chosen out of sight.
  await press("1");
  assert.deepEqual([list.hist.pane, host.shared["herdbook.open"].id, list.unsent(id).choice], [null, id, "A week"]);
  await press("z");
  assert.equal(host.shared["herdbook.open"].id, "history");

  const pane = (panel = new Reader());
  panel.init(null, now());
  await settle();
  assert.match(words(), /^History Undo Redo .*Add “Rotate”/);
  await click(`change-${numberOf("Add “Rotate”")}`);
  await take("Undo only this");
  assert.doesNotMatch(picture(), /Rotate/);
  assert.match(words(), /Add “Rotate” undone/);
  // What is about the list, it passes on.
  await click(`change-${numberOf("Add “The agent's”")}`);
  host.ran = [];
  await take("Show the task");
  assert.equal(host.ran[0][0].split(" ")[0], "herdbook.show");
  panel.list.focus();
  host.ran = [];
  await press("z");
  assert.deepEqual(host.ran, [["herdbook.history off"]]);
  panel = list;
  host.ran = [];
  panel.command(now(), "history", "off");
  await settle();
  assert.equal(panel.hist.pane, null);
  assert.equal(host.shared["herdbook.open"].id, panel.place.task, "the task was shown there meanwhile, so it stays for that");
  assert.ok(!host.ran.some(([what]) => what === "pane.close"));
  // A pane that is closed by hand takes the history with it.
  await press("z");
  host.panes = [...PANES];
  await settle();
  assert.equal(panel.hist.pane, null);
  void pane;
});

test("a pane that was there before shows the task again", async () => {
  host.panes = [...PANES, BESIDE];
  const id = added("Rotate");
  await reread();
  panel.select(id);
  await press("z");
  assert.equal(host.shared["herdbook.open"].id, "history");
  host.ran = [];
  await press("z");
  assert.deepEqual(host.shared["herdbook.open"], { tab: "b1", id });
  assert.ok(!host.ran.some(([what]) => what === "pane.close"));
  // Opening a task's text puts the history away too.
  await press("z");
  cli("--space", "s2", "ask", "How long?");
  await reread();
  await press("n");
  assert.equal(panel.hist.pane, null);
});

test("going back to a day's backup says what it would change first", async () => {
  // A short history, so that the day's end is in view.
  const db = openList();
  db.exec("delete from change");
  db.close();
  const kept = added("Kept");
  rmSync(join(DIR, "herdbook/backups"), { recursive: true, force: true });
  mine("--space", "s2", "add", "Since the backup");
  await reread();
  await press("z");
  const day = mine("backups").backups[0].day;
  assert.match(words(), /Daily backup \d+ open/);
  await click(`backup-${day}`);
  assert.deepEqual(menu().slice(0, 2), ["Go back to this list", "1 removed"]);
  assert.match(picture(), /Since the backup/, "nothing is changed yet");
  await take("Go back to this list");
  assert.doesNotMatch(picture(), /Since the backup/);
  assert.ok(task(kept));
  assert.match(words(), new RegExp(`Went back to the backup of ${day} Undo`));
  await click(`backup-${day}`);
  assert.deepEqual(menu(), ["The list reads as it did then"]);
});

test("the history's rows: days, runs that open, and each day's backup at its end", () => {
  const at = (day, hour, second = 0) => new Date(2026, 11, day, hour, 0, second).getTime();
  const one = (n, when, by = "you") => ({ n, at: when, by });
  const read = [one(9, at(30, 12, 3)), one(8, at(30, 12, 2)), one(7, at(30, 12, 1)), one(6, at(30, 12)), one(5, at(30, 11)), one(4, at(29, 10, 1), "auth/builder"), one(3, at(29, 10))];
  const backups = ["2026-12-27", "2026-12-30", "2026-12-29"].map((day) => ({ day, open: 1 }));
  const keys = (open, done) => historyRows(read, backups, open, done).map((row) => row.key);
  const shown = ["day-2026-12-30", "run-6", "change-5", "backup-2026-12-30", "day-2026-12-29", "change-4", "change-3"];
  // Older changes of the last day may still be to read, so its backup waits.
  assert.deepEqual(keys(new Set(), false), shown);
  assert.deepEqual(keys(new Set(), true), [...shown, "backup-2026-12-29", "day-2026-12-27", "backup-2026-12-27"]);
  assert.deepEqual(keys(new Set([6]), false).slice(1, 6), ["run-6", "change-9", "change-8", "change-7", "change-6"]);
  assert.deepEqual([at(30, 23), at(29, 1), at(27, 1), new Date(2027, 0, 2).getTime()].map((when) => dayName("2026-12-29", when)), ["Yesterday", "Today", "Tuesday 29 December", "Tuesday 29 December 2026"]);
  const tops = topsOf(historyRows(read, backups, new Set(), true));
  assert.deepEqual(between(tops, 0, 40, 0), { from: 0, to: 2 });
  assert.deepEqual(between(tops, tops.at(-1) + 100, 40, 0), { from: tops.length - 1, to: tops.length - 1 });
});

// Herdr stops a drawing that takes too long, and the history has thousands of
// rows: only those in view are drawn, and they aren't gone through each time.
test("drawing the history again costs what is in view", async () => {
  fence();
  await reread();
  await press("z");
  let asked = 0;
  const [first] = panel.hist.entries;
  const many = Array.from({ length: 5000 }, (_, i) => Object.defineProperty({ ...first, n: 100_000 - i, at: Date.now() - i * 60_000 }, "by", { enumerable: true, get() { asked++; return "you"; } }));
  Object.assign(panel.hist, { entries: many, done: true });
  panel.render(now());
  asked = 0;
  panel.render(now());
  panel.render(now());
  assert.ok(asked < 100, `they were looked at ${asked} times`);
  assert.ok(has(`change-${many[0].n}`));
  assert.ok(!has(`change-${many[200].n}`), "not in view");
});

// ---- the list as text

// ---- all of a task's text, in the Markdown editor

const setBody = (id, text) => execFileSync(BIN, ["--dir", DIR, "body", id], { input: text });
const changes = () => JSON.parse(cli("history")).length;
// A task with this text, open and being written.
const writing = async (text, title = "Rotate") => {
  const id = added(title);
  if (text) setBody(id, text);
  await reread();
  panel.select(id);
  await press("o", "e");
  return id;
};
const held = (id) => host.shared["herdbook.held"]?.[id];
const height = () => { let h; const walk = (el) => { if (typeof el !== "object") return; if (el.kids.some((k) => k.id_ === "editor")) h = el.$h; el.kids.forEach(walk); }; walk(drawn("whole")); return h; };
const submit = async () => { full().handlers.submit({ secondary: true }, now()); await settle(); };

test("a text with all it can hold opens as Markdown, and opening it changes not a byte", async () => {
  const id = added("Rotate");
  await reread();
  await drop(`task-${id}`, given("shot.png", png), given("notes.txt"));
  const dropped = task(id).body;
  for (const copy of ["0123456789abcdef-80x40.png", "0123456789abcdef.mp4"]) writeFileSync(join(DIR, "herdbook", copy), png);
  setBody(id, ["", "", "# Heading", "", "**bold** *italic* _also_ `code` ~~gone~~ <b>html</b> &amp;  ", "a hard break above", "", "> quote", "", "- [ ] box", "  - nested\twith a tab", "1. one", "", "```sh", "  indented   ", "", "", "```", "", "| a | b |", "|---|---|", "| 1 | 2 |", "",
    "[site](https://tokens.example/a_(b)) and <https://tokens.example/x>", "", dropped, "", "![Tür – 中文 🎉 «quoted»](0123456789abcdef-80x40.png) מימין", "![moving](0123456789abcdef.mp4){still=0123456789abcdef-80x40.png}", "", "a non-breaking\u00a0space\r", "and a line that ends as on Windows", "\\*not italic\\*"].join("\n"));
  const text = task(id).body;
  assert.ok(text.startsWith("\n\n# Heading") && text.includes(dropped) && text.includes("\r\n"), "the command keeps it so");
  await reread();
  const before = changes();
  panel.select(id);
  await press("o", "e");
  assert.equal(full().value(), text);
  assert.equal((full().tokens ?? []).length, 0, "no chips");
  await press("escape");
  await press("e");
  panel.list.focus(); // as a press on the button does first
  await settle();
  await press("e");
  await click("save");
  await press("e");
  await writeFull("\n", { secondary: true });
  await press("e");
  full().paste("\n    "); // an editor indents the line that ⌘↩ starts
  full().set_selected_range({ start: text.length + 5, end: text.length + 5 });
  await submit();
  await press("e");
  await press("cmd-enter");
  await press("e");
  await writeFull("x");
  full().put(text); // taken back
  await settle();
  await press("escape");
  assert.equal(task(id).body, text);
  assert.equal(changes(), before, "nothing was saved");
});

test("⌘↩ saves without the line it has started", async () => {
  const id = await writing();
  await writeFull("- a\n  - b");
  full().paste("\n  ");
  full().set_selected_range({ start: full().value().length, end: full().value().length });
  await submit();
  assert.equal(task(id).body, "- a\n  - b");
  await press("e");
  await writeFull("!");
  await press("cmd-enter"); // where the editor passes the key on
  assert.equal(task(id).body, "- a\n  - b!");
  assert.ok(!drawn("whole"));
});

test("from the line under a title to the whole text and back, nothing is lost", async () => {
  const id = added("Rotate", "--text", "See");
  await reread();
  panel.select(id);
  panel.rename(now(), id);
  panel.turnTo(now(), "text");
  panel.notes.type(" this");
  await drop("rows", given("notes.txt"));
  const typed = panel.notes.value();
  assert.match(typed, like("See this ", LINK("notes.txt")));
  assert.equal(panel.notes.tokens.length, 1);
  // "Edit text", before what was typed has been saved.
  panel.place.open = id;
  panel.compose(now(), id);
  assert.equal(full().value(), typed, "as plain Markdown");
  await settle();
  assert.equal(task(id).body, typed);
  await writeFull(" and more");
  await writeFull("\n", { secondary: true });
  assert.equal(task(id).body, `${typed} and more`, "and its own save is nobody else's change");
  await press("escape");
  panel.rename(now(), id);
  panel.turnTo(now(), "text");
  assert.equal(panel.notes.value(), `${typed} and more`);
  assert.deepEqual(panel.notes.tokens.map(({ token }) => token.label), ["notes.txt"], "the chip is back");
  panel.list.focus();
  await settle();
  assert.equal(task(id).body, `${typed} and more`);
});

test("what is on its way is in the field that is opened next", async () => {
  const id = await writing("Old");
  await writeFull(" x");
  host.slow = 100;
  panel.commit(now(), false);
  panel.compose(now(), id);
  assert.equal(full().value(), "Old x");
  full().type("y");
  await settle();
  host.slow = 0;
  await writeFull("\n", { secondary: true });
  assert.equal(task(id).body, "Old xy");
  await press("e");
  await writeFull("z");
  panel.commit(now(), false);
  panel.rename(now(), id);
  assert.equal(panel.notes.value(), "Old xyz", "and in the line under the title");
});

test("a field nobody has typed in shows the text as it is by now", async () => {
  const id = await writing("Old");
  cli("edit", id, "--text", "Theirs");
  await reread();
  assert.equal(full().value(), "Theirs");
  const before = changes();
  await press("escape");
  assert.equal(task(id).body, "Theirs");
  assert.equal(changes(), before);
  await press("e");
  await writeFull(" mine");
  cli("edit", id, "--text", "Newer");
  await reread();
  assert.equal(full().value(), "Theirs mine", "one that was typed in stays");
});

test("a title changed meanwhile isn't changed back by its text", async () => {
  const id = await writing("Old");
  cli("edit", id, "Renamed");
  await reread();
  await writeFull("!");
  await press("escape");
  assert.deepEqual([task(id).title, task(id).body], ["Renamed", "Old!"]);
});

test("what somebody else wrote meanwhile is not saved over", async () => {
  const id = await writing("Old");
  await writeFull(" and mine");
  cli("edit", id, "--text", "Theirs"); // the panel hasn't heard of it
  await writeFull("\n", { secondary: true });
  assert.equal(task(id).body, "Theirs");
  assert.match(words(), /Not saved, as the text has changed/);
  assert.match(words(), /Saving replaces a newer text/);
  assert.equal(full().value(), "Old and mine", "what was written is still there");
  assert.equal(focus.now, full(), "to go on with");
  // Looking elsewhere saves nothing.
  panel.list.focus();
  await settle();
  assert.equal(task(id).body, "Theirs");
  assert.ok(drawn("whole"));
  panel.note = null; // as it goes by itself
  assert.match(words(), /⌘↩ save esc keep as a draft/);
  // Escape keeps it, and shows theirs.
  await press("escape");
  assert.equal(task(id).body, "Theirs");
  assert.ok(!drawn("whole"));
  assert.match(words(), /A draft is kept Go on Throw away/);
  await click("held-open");
  assert.equal(full().value(), "Old and mine");
  assert.match(words(), /Saving replaces a newer text/, "still");
  // Saying to save puts it in their place, as one change that can be taken back.
  panel.list.focus();
  await click("save");
  assert.equal(task(id).body, "Old and mine");
  assert.ok(!drawn("held") && !drawn("whole"));
  assert.equal(held(id), undefined);
  await press("cmd-z");
  assert.equal(task(id).body, "Theirs");
});

test("a text that was refused can be thrown away, and is kept when its page is left", async () => {
  const id = await writing("Old");
  await writeFull(" mine");
  cli("edit", id, "--text", "Theirs");
  await writeFull("\n", { secondary: true });
  panel.go(now(), { open: null });
  await settle();
  assert.equal(panel.edit, null, "the keys of the list work again");
  assert.equal(held(id).value, "Old mine");
  await press("o");
  await click("held-drop");
  assert.equal(held(id), undefined);
  assert.ok(!drawn("held"));
  assert.equal(task(id).body, "Theirs");
});

test("a save that fails after the page was left keeps a draft", async () => {
  const id = await writing("Old");
  await writeFull(" mine");
  host.missing = true;
  panel.list.focus();
  panel.go(now(), { open: null });
  await settle();
  host.missing = false;
  assert.equal(panel.edit, null);
  assert.equal(task(id).body, "Old");
  assert.equal(held(id).value, "Old mine");
  await press("o", "e");
  assert.match(words(), /A draft is kept|Markdown works here/);
  assert.equal(full().value(), "Old mine");
  await press("escape");
  assert.equal(task(id).body, "Old mine", "made from what is still there, it is saved as any other");
  assert.equal(held(id), undefined);
});

test("a pane that is closed while a text is written keeps it for any panel", async () => {
  const id = await writing("Old");
  await writeFull(" half");
  panel.close();
  focus.now = null; // and its view is gone
  assert.equal(held(id).value, "Old half");
  assert.equal(task(id).body, "Old");
  panel = new Panel();
  panel.init(null, now());
  panel.list.focus();
  await settle();
  panel.select(id);
  await press("o");
  assert.match(words(), /A draft is kept/);
  await click("held-open");
  assert.equal(full().value(), "Old half");
});

test("a draft made from an older text says so, and is saved only on purpose", async () => {
  const id = await writing("Old");
  await writeFull(" mine");
  panel.close();
  focus.now = null;
  cli("edit", id, "--text", "Theirs");
  panel = new Panel();
  panel.init(null, now());
  panel.list.focus();
  await settle();
  panel.select(id);
  await press("o");
  await click("held-open");
  assert.match(words(), /Saving replaces a newer text/);
  await press("escape");
  assert.deepEqual([task(id).body, held(id).value], ["Theirs", "Old mine"]);
  await click("held-open");
  panel.list.focus();
  await click("save");
  assert.equal(task(id).body, "Old mine");
  assert.equal(held(id), undefined);
});

test("a task that goes while its text is written keeps the text", async () => {
  const id = await writing("Old");
  await writeFull(" mine");
  cli("remove", id);
  await reread();
  assert.equal(panel.edit, null);
  assert.notEqual(focus.now, full(), "and the field gives the keyboard back");
  assert.equal(held(id).value, "Old mine");
});

test("the field is as high as its text, and says what it is for while empty", async () => {
  await writing();
  assert.ok(drawn("whole-hint"));
  assert.equal(height(), 6 * 20, "a few rows");
  await writeFull("line\n".repeat(9));
  assert.ok(!drawn("whole-hint"));
  assert.equal(height(), 11 * 20, "one more than its text, to write on");
  await writeFull("line\n".repeat(60));
  assert.equal(height(), 28 * 20, "no higher than the page has room for");
  full().put("a line of many words that wraps ".repeat(12));
  await settle();
  const wide = height();
  assert.ok(wide > 6 * 20 && wide < 28 * 20, "what wraps counts");
  panel.width = 280;
  assert.ok(height() > wide, "and more of it in a narrow panel");
  full().put("");
  await settle();
  assert.ok(drawn("whole-hint"));
});

test("the text of the editor is not asked for while the panel is drawn", async () => {
  await writing("A line\n".repeat(400).trim());
  await writeFull("!");
  const read = full().read;
  for (let i = 0; i < 20; i++) panel.render(now());
  assert.equal(full().read, read);
});

const sleep = (ms) => new Promise((go) => setTimeout(go, ms));
const editor = () => panel.txt.editor;
const draftFile = () => join(DIR, "herdbook/drafts", `${panel.place.space}.draft`);
const written = () => readFileSync(draftFile(), "utf8");
const drafts = () => (existsSync(draftFile()) ? written() : null);
// Until the preview is about what the editor says now.
async function previewed() {
  const end = Date.now() + 10_000;
  const { doc } = panel.txt;
  while (doc.loading || doc.asking || doc.of !== doc.version) {
    assert.ok(Date.now() < end, `no preview came: ${doc.failed ?? "still waiting"}`);
    await sleep(10);
  }
  await settle();
}
const put = async (change) => { editor().put(change(editor().value())); await previewed(); };
const preview = () => { const out = []; const walk = (el) => (typeof el === "object" ? el.kids.forEach(walk) : out.push(String(el))); walk(drawn("preview")); return out.join("\n"); };
// Tasks as the agent made them: "A", "B", and "B1" under B.
async function tasks() {
  const a = theirs("A");
  const b = theirs("B");
  const b1 = theirs("B1", "--under", b);
  await reread();
  return { a, b, b1 };
}
const open = async () => { await press("shift-e"); await previewed(); };

test("a list as text can be saved after Herdr stopped its preview", async () => {
  await tasks();
  await open();
  Object.assign(panel.txt.doc, { asking: true, asked: Date.now() - 51_000, again: false });
  await put((text) => text.replace("] A ", "] A, renamed "));
  assert.match(preview(), /1 renamed/);
  await press("cmd-enter");
  assert.match(picture(), /^A, renamed\*? /);
});

test("⇧E shows the list as a checklist, and saving it is one change that ⌘Z takes back", async () => {
  const { a, b1 } = await tasks();
  panel.select(b1);
  await open();
  assert.match(editor().value(), new RegExp(`^- \\[ \\] A  \\^${a}\\n- \\[ \\] B  \\^\\w+\\n  - \\[ \\] B1  \\^${b1}\\n$`));
  assert.equal(editor().selected_range().start, editor().value().indexOf("B1") + 2, "the cursor is after the selected task's title");
  assert.equal(focus.now, editor(), "it has the keyboard");
  assert.equal(host.shared["herdbook.keyboard"], true, "so nothing is installed under it");
  assert.match(preview(), /Nothing changed/);
  assert.equal(drawn("scope-all"), null, "the tabs are the list's");

  await put((text) => `${text.replace("] A ", "] A, renamed ").replace(/ *- \[ \] B1 .*\n/, "")}- [/] New one\n`);
  assert.match(preview(), /1 added, 1 renamed, 1 removed/);
  assert.match(preview(), /− B1/);
  assert.match(preview(), /~ “A” becomes “A, renamed”/);
  assert.match(preview(), /\+ New one \(in progress\)/);
  assert.equal(picture(), "A B (B1*)", "nothing is saved while you type");

  await press("cmd-enter");
  assert.equal(panel.textShown(), false);
  assert.match(picture(), /^A, renamed B\*? \/New one$/);
  assert.match(words(), /Changed the list as text: 1 added, 1 renamed, 1 removed/);
  assert.equal(drafts(), null, "and the draft is gone");
  assert.ok(panel.list.is_focused());
  await press("cmd-z");
  assert.match(picture(), /^A\*? B\*? \(B1\*?\)$/);
});

test("the View menu and the Save and Close buttons do it with the mouse", async () => {
  await tasks();
  await click("view");
  const item = panel.menu.items.findIndex((i) => i.label === "Edit as text, or paste a list");
  await click(`item-${item}`);
  await previewed();
  assert.equal(panel.textShown(), true);
  await put((text) => `${text}- [ ] Clicked\n`);
  await click("text-save");
  assert.match(picture(), /Clicked/);
  await open();
  await click("text-close");
  assert.equal(panel.textShown(), false);
  assert.equal(drafts(), null, "nothing was changed, so nothing is kept");
  assert.doesNotMatch(words(), /unsaved|draft/);
});

test("an unsaved text stays: after leaving, an agent's change, another space and a restart", async () => {
  await tasks();
  await open();
  await put((text) => `${text}- [ ] Half a th\n`);
  await press("escape");
  assert.equal(panel.textShown(), false);
  assert.match(words(), /A draft is kept .*Go on .*Throw away/);
  assert.match(written(), /Half a th/);

  theirs("From the agent");
  await reread();
  await click("text-resume");
  await previewed();
  assert.match(editor().value(), /Half a th/);
  assert.match(preview(), /^1 added/, "what the agent added isn't removed");

  await put((text) => text.replace("Half a th", "Half a thought"));
  host.spaces.forEach((s) => (s.active = s.id === "s3"));
  await reread();
  assert.equal(panel.textShown(), false, "another space has its own list");
  assert.equal(panel.writing, null, "and a text that can't be seen has no keyboard");
  assert.ok(drawn("scope-all"));
  host.spaces.forEach((s) => (s.active = s.id === "s2"));
  await reread();
  assert.equal(panel.textShown(), true);
  assert.match(editor().value(), /Half a thought/);

  theirs("Another from the agent");
  await reread();
  await previewed();
  assert.match(editor().value(), /Half a thought/, "a change to the list leaves the text alone");
  assert.doesNotMatch(editor().value(), /Another from the agent/);

  panel = new Panel(); // as after a restart of the app
  panel.init(null, now());
  await settle();
  await previewed();
  assert.equal(panel.textShown(), true);
  assert.match(editor().value(), /Half a thought/);
  assert.notEqual(focus.now, editor(), "nobody asked for it, so it takes no keyboard");
  await click("text-save");
  assert.match(picture(), /Half a thought/);
  assert.match(picture(), /From the agent.*Another from the agent/);
});

test("what is typed is in the draft within a second, also while the typing goes on", async () => {
  await tasks();
  await open();
  editor().type("- [ ] ");
  const at = [];
  for (let i = 0; i < 16; i++) {
    editor().type(String(i % 10));
    at.push([Date.now(), editor().value()]);
    await sleep(100);
  }
  const on = written();
  const old = at.findLast(([when]) => Date.now() - when > 1000)[1];
  assert.ok(on.startsWith(old), "what was typed a second ago is in the file");
  await previewed();
  assert.equal(written(), editor().value());
});

test("a draft that another panel went on with is shown as it is there", async () => {
  await tasks();
  await open();
  const first = panel;
  panel = new Panel(); // in another tab: it opens what was open
  panel.init(null, now());
  panel.list.focus();
  await settle();
  await put((text) => `${text}- [ ] Typed in the second\n`);
  await sleep(700);
  panel = first;
  editor().focus();
  await previewed();
  assert.match(editor().value(), /Typed in the second/);
  assert.match(written(), /Typed in the second/, "and it isn't written over");
  await press("cmd-enter");
  assert.match(picture(), /Typed in the second/);
});

test("a text that is thrown away is gone", async () => {
  await tasks();
  await open();
  await put((text) => `${text}- [ ] Never mind\n`);
  await press("escape");
  await click("text-drop");
  assert.equal(drafts(), null);
  assert.match(words(), /Threw the unsaved text away/);
  panel.note = null;
  assert.doesNotMatch(words(), /draft/);
  await open();
  assert.doesNotMatch(editor().value(), /Never mind/);
});

test("every task that would go is named, also when there are many", async () => {
  for (let i = 1; i <= 30; i++) theirs(`Task ${i}.`);
  await reread();
  await open();
  await put((text) => text.split("\n").filter((line) => !/Task (?!30\.)/.test(line)).join("\n"));
  assert.match(preview(), /29 removed/);
  for (let i = 1; i < 30; i++) assert.ok(preview().includes(`Task ${i}.`), `Task ${i}. is named`);
  await put((text) => text.replace(/.*Task 30\..*/, "- [ ] Another"));
  assert.match(preview(), /1 added, 30 removed/);
  assert.match(preview(), /Task 30\./);
});

test("a line that can't be read is said, and nothing is saved", async () => {
  await tasks();
  await open();
  await put((text) => `${text.replace("] A ", "] A, renamed ")}what is this\n`);
  assert.match(preview(), /Nothing can be saved yet/);
  assert.match(preview(), /Line 4: /);
  await press("cmd-enter");
  assert.equal(panel.textShown(), true);
  assert.equal(picture(), "A* B (B1)");
  assert.match(words(), /Nothing is saved until every line can be read/);
  assert.equal(focus.now, editor(), "to go on typing");
});

test("only what was shown is saved", async () => {
  const { a } = await tasks();
  await open();
  editor().put(editor().value().replace("] A ", "] A, renamed "));
  await press("cmd-enter");
  assert.equal(picture(), "A* B (B1)", "nothing had been shown yet");
  assert.match(words(), /Not saved yet/);
  await previewed();
  assert.match(preview(), /1 renamed/);
  cli("remove", a); // the panel hasn't heard of it
  await press("cmd-enter");
  assert.equal(panel.textShown(), true);
  assert.match(words(), /changed since the preview/);
  await previewed();
  assert.match(preview(), /was removed meanwhile/);
  assert.match(picture(), /^B\*? \(B1\)$/);
  await press("cmd-enter");
  assert.equal(panel.textShown(), false);
  assert.match(picture(), /^B\*? \(B1\)$/);
});

test("while the text is there, the keys of the list do nothing", async () => {
  const { a } = await tasks();
  panel.select(a);
  await open();
  panel.list.focus(); // a click beside the editor
  await press("space", "backspace", "s", "v", ".", "n");
  assert.equal(picture(), "A* B (B1)");
  assert.equal(panel.byStatus, false);
  assert.equal(panel.place.scope, "space");
  assert.equal(panel.textShown(), true);
  await press("enter");
  assert.equal(focus.now, editor());
});

test("finished tasks that are hidden aren't in the text, and the preview says so", async () => {
  const { a } = await tasks();
  cli("done", a);
  await reread();
  await press("d");
  await open();
  assert.doesNotMatch(editor().value(), /\] A /);
  assert.match(preview(), /1 finished task is hidden/);
});

test("where several spaces are listed, it is the selected task's", async () => {
  theirs("Of auth");
  const there = JSON.parse(cli("--space", "s3", "add", "Of docs")).id;
  await reread();
  await press(".");
  assert.equal(panel.place.scope, "project");
  panel.select(there);
  await open();
  assert.match(editor().value(), /^- \[ \] Of docs /);
  assert.doesNotMatch(editor().value(), /Of auth/);
  assert.match(words(), /Edit as text +docs/);
  await press("escape");
  assert.equal(panel.place.scope, "project");
});

test("a long list is not gone through when the panel is drawn", async () => {
  await tasks();
  await open();
  await put((text) => `${text}${Array.from({ length: 300 }, (_, i) => `- [ ] Line ${i}`).join("\n")}\n`);
  assert.match(preview(), /300 added/);
  assert.match(preview(), /and 294 more/);
  assert.doesNotMatch(preview(), /Line 299/);
  const [read, calls] = [editor().read, host.calls.length];
  for (let i = 0; i < 30; i++) panel.render(now());
  assert.equal(editor().read, read, "the text isn't asked for");
  assert.equal(host.calls.length, calls, "and the command isn't run");
  assert.ok(drawn("preview").kids.length < 12, "and a long preview isn't drawn line by line");
});
