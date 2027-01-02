// The panel in a window on another computer than the list. The list is on the
// "den", and so is every command. This window is on a computer that the den
// doesn't know, and is also connected to a third one, which is the "box" here
// and the "attic" there.
import { test, before, beforeEach, after } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { BIN, DIR } from "./host/use.js";
process.env.HERDBOOK_TEST_ON = '"den"';
process.env.HERDBOOK_TEST_NAMES = '{"box":"attic"}';
const { now, trouble } = await import("./host/cx.js");
const { host } = await import("./host/herdr.js");
const { default: Panel } = await import("../mods/herdbook/main.js");
const { default: Reader } = await import("../mods/herdbook-read/main.js");
const { default: Look } = await import("../mods/herdbook-look/main.js");
const { agents, ask, here, machines, play, spaces, there } = await import("../mods/herdbook/host.js");

const HOME = mkdtempSync(join(tmpdir(), "herdbook-far-")); // the app's folder here
let panel, kept;
// As on the den itself.
const cli = (...args) => execFileSync(BIN, ["--dir", DIR, "--json", "--as", "auth/builder", ...args], { encoding: "utf8" });
const list = () => JSON.parse(cli("list", "--all")).spaces;
const SYNC = [["sp1", "tide", ""], ["sp2", "auth", "sp1"], ["sp3", "docs", ""], ["attic/sp1", "kernel", ""]].map(([id, name, parent]) => ({ id, name, parent }));
const known = () => JSON.stringify(JSON.parse(cli("spaces")));
const space = (id, name, more) => ({ id, name, machine: id.includes("/") ? id.split("/")[0] : null, active: false, folder: null, ...more });
// Another order and other names, and ids that only this window has. One of them
// is that of a space of the den.
const window = () => [space("sp1", "games"), space("den/sp3", "Docs, renamed"), space("den/sp2", "auth"), space("box/sp1", "kernel"), space("den/sp1", "tide"), space("sp9", "tide")];
const show = (id) => host.spaces.forEach((s) => (s.active = s.id === id));

async function settle(one = panel) {
  for (let i = 0; i < 4; i++) {
    one.render(now());
    while (one.busy || one.lacking.size) await new Promise((go) => setTimeout(go, 5));
    await new Promise((go) => setImmediate(go));
  }
  const e = trouble();
  if (e) throw e;
}
async function until(f, what = "it") {
  for (const end = Date.now() + 5000; ; ) {
    const r = f();
    if (r) return r;
    assert.ok(Date.now() < end, `${what} didn't happen: ${panel.note?.text ?? "and nothing was said"}`);
    await new Promise((go) => setTimeout(go, 20));
    panel.render(now());
  }
}
const drawn = (id, one = panel) => {
  let found = null;
  const walk = (el) => { if (typeof el !== "object") return; if (el.id_ === id) found ??= el; el.kids.forEach(walk); };
  walk(one.render(now()));
  return found;
};
const text = (el) => (typeof el === "object" ? el.kids.map(text).join(" ") : String(el)).replace(/\s+/g, " ");
const words = (one = panel) => text(one.render(now()));
async function click(id, one = panel) {
  const el = drawn(id, one);
  assert.ok(el?.on.on_click, `${id} can be clicked`);
  el.on.on_click({ click_count: 1, modifiers: {} }, now());
  await settle(one);
}
async function press(...keys) {
  for (const key of keys) { panel.key({ key, keystroke: key, modifiers: {} }, now()); await settle(); }
}
const type = async (text) => { panel.field.type(text); await settle(); };
// Herdr runs nothing more of a panel that it has closed, whatever it waits for.
const open = new Set();
const opened = (one) => { open.add(one); return one; };
const close = (one) => {
  for (let of = one; (of = Object.getPrototypeOf(of)) && of !== Object.prototype; ) for (const name of Object.getOwnPropertyNames(of)) if (name !== "constructor" && typeof of[name] === "function") one[name] = () => new Promise(() => {});
  open.delete(one);
};
const start = async () => {
  const one = opened(new Panel());
  one.init(null, now());
  one.list.focus();
  panel = one;
  await settle();
  return one;
};
// The pane beside the list, with this task in it.
const beside = async (id) => {
  host.shared["herdbook.open"] = { tab: "b1", id };
  const pane = opened(new Reader());
  pane.init(null, now());
  await settle(pane);
  return pane;
};
const outline = (name) => {
  const draw = (tasks) => tasks.map((t) => `${t.title}${t.kids.length ? ` (${draw(t.kids)})` : ""}`).join(" ");
  return draw(list().find((s) => s.name === name).tasks);
};
const id = (title) => { let found; const walk = (t) => { if (t.title === title) found = t.id; t.kids.forEach(walk); }; list().forEach((s) => s.tasks.forEach(walk)); return found; };

before(() => { cli("spaces", "--sync", JSON.stringify(SYNC)); kept = known(); });
beforeEach(async () => {
  open.forEach(close);
  Object.assign(host, {
    away: false, missing: false, slow: 0, loses: null, says: "", calls: [], ran: [], opens: [], overlays: [], panes: [{ pane: "p1", tab: "b1", terminal: "den/t7" }], terminals: [], home: HOME, user: "/Users/you", pick: () => null, focused: { terminal: "den/t7", tab: "b1" }, props: {},
    machines: [{ name: null, layout: "ready" }, { name: "den", layout: "ready" }, { name: "box", layout: "ready" }], spaces: window(),
    agents: [{ address: "den/t7", space: "den/sp2", space_name: "auth", pane_name: "builder", tab_name: "1", app: "codex" }, { address: "t7", space: "sp1", space_name: "games", pane_name: "player", tab_name: "1", app: "codex" }],
  });
  // What keeps its parents differently here.
  host.shared["space-hierarchy"] = { "": { parents: { sp9: "sp1" } }, den: { parents: { sp1: "sp3", sp3: "sp2" } } };
  for (const key of ["open", "unsent", "remarks", "held", "wish", "writing", "fit", "marks"]) delete host.shared[`herdbook.${key}`];
  for (const s of list()) for (const t of s.tasks) cli("remove", t.id);
  for (const [key, value] of Object.entries({ scope: "space", text: null, byStatus: false, sort: "importance", lift: true, hideDone: false, folded: [], kept: [], "kept.turn": {} })) localStorage.setItem(key, JSON.stringify(value));
  show("den/sp2");
  await start();
});
// Whatever a test did: the spaces are as the den has made them, and everything
// was run there.
const untouched = () => {
  assert.equal(known(), kept);
  for (const args of host.calls) assert.ok(args.includes("--far"), `${args.join(" ")} says that it isn't at home`);
  assert.ok(!host.calls.some((args) => args.includes("spaces")), "the list hears nothing of spaces");
};
after(() => {
  host.away = true;
  spawnSync("pkill", ["-f", DIR]); // what still waits for a change
  rmSync(HOME, { recursive: true, force: true });
});

test("ids are those of the list's computer, and come back", () => {
  for (const [at, is] of [["den/sp2", "sp2"], ["box/t7", "attic/t7"], ["nook/sp1", "nook/sp1"], ["sp2", null], [null, null]]) assert.equal(there(at), is, `${at}`);
  for (const at of ["den/sp2", "box/t7", "nook/sp1"]) assert.equal(here(there(at)), at);
  assert.deepEqual(spaces().map((s) => [s.id, s.machine]), [["sp3", null], ["sp2", null], ["attic/sp1", "attic"], ["sp1", null]]);
  assert.deepEqual(agents().map((a) => [a.address, a.space]), [["t7", "sp2"]]);
  assert.deepEqual(machines([{ herdr: "attic/sp1" }, { herdr: "cellar/sp1" }, { herdr: "sp1" }, { herdr: null }]), [{ name: null, layout: "ready" }, { name: "attic", layout: "ready" }, { name: "cellar", layout: "unavailable" }]);
});

test("nothing that happens in this window changes the spaces of the list", async () => {
  await press("enter");
  await type("One\n");
  await press("escape");
  for (const id of ["den/sp1", "box/sp1", "sp1", "sp9", "den/sp3", "den/sp2"]) { show(id); await settle(); }
  // Renamed, moved into each other, put in another order, opened and closed.
  host.spaces = [...window().reverse().map((s) => ({ ...s, name: `${s.name} 2` })), space("den/sp77", "new there"), space("sp78", "new here")];
  host.shared["space-hierarchy"].den.parents = { sp2: "sp3", sp1: "sp2" };
  show("den/sp77");
  await settle();
  host.spaces = [space("sp1", "games", { active: true })];
  await settle();
  host.spaces = [];
  await settle();
  host.spaces = window();
  show("den/sp2");
  await settle();
  panel.tryAgain();
  await settle();
  await press("space", "cmd-z");
  assert.equal(outline("auth"), "One");
  untouched();
});

test("the list can't be told of spaces, even by mistake", async () => {
  await assert.rejects(ask(["spaces", "--sync", "[]"]), /says which spaces/);
  await assert.rejects(ask(["--with-list", "spaces", "--add", "x"]), /says which spaces/);
  const r = spawnSync(BIN, ["--dir", DIR, "--far", "spaces", "--sync", JSON.stringify([{ id: "den/sp1", name: "tide", parent: "" }])], { encoding: "utf8" });
  assert.notEqual(r.status, 0, "the command refuses it as well");
  untouched();
});

test("it follows you to the spaces that the list has, and says so where it has none", async () => {
  cli("--space", "sp2", "add", "Rotate tokens");
  cli("--space", "attic/sp1", "add", "Map the pages");
  await settle();
  const scope = () => [panel.place.scope, panel.spaces.find((s) => s.id === panel.place.space)?.name];
  assert.deepEqual(scope(), ["space", "auth"]);
  show("box/sp1");
  await settle();
  assert.deepEqual(scope(), ["space", "kernel"]);
  show("sp1"); // the den has another one of this name
  await settle();
  assert.equal(panel.place.scope, "all");
  assert.match(words(), /This space has no tasks .*that den shows/);
  assert.deepEqual(panel.scopes(), ["all"]);
  show("box/sp1");
  await settle();
  assert.deepEqual(scope(), ["space", "kernel"], "back in the one from before");
  assert.doesNotMatch(words(), /This space has no tasks/);
  untouched();
});

test("only what it can see closed counts as closed", async () => {
  const closed = () => panel.spaces.filter((s) => panel.closed().has(s.id)).map((s) => s.name);
  assert.deepEqual(closed(), []);
  host.spaces = window().filter((s) => s.id !== "den/sp3");
  show("den/sp2");
  await settle();
  assert.deepEqual(closed(), ["docs"]);
  host.spaces = host.spaces.filter((s) => s.machine !== "box");
  host.machines = host.machines.filter((m) => m.name !== "box");
  await settle();
  assert.deepEqual(closed(), ["docs"], "nobody can tell about the attic");
});

const listening = () => until(() => host.calls.some((args) => args.some((arg) => arg.startsWith("--since="))), "its listening");

test("what others change shows at once, also in a window that is slow to draw", async () => {
  await listening();
  const has = (title) => panel.spaces.some((s) => s.tasks.some((t) => t.title === title));
  for (const title of ["From an agent", "And another"]) {
    cli("--space", "sp2", "add", title);
    for (const end = Date.now() + 5000; !has(title); await new Promise((go) => setTimeout(go, 10))) assert.ok(Date.now() < end, `${title}, without a draw`);
  }
});

test("a panel out of sight asks no more until it is drawn", async () => {
  await listening();
  panel.drawnAt = Date.now() - 61_000;
  cli("--space", "sp2", "add", "One");
  const quiet = async () => { for (const end = Date.now() + 5000; !panel.onDraw; await new Promise((go) => setTimeout(go, 10))) assert.ok(Date.now() < end, "it goes on asking"); };
  await quiet();
  const asked = host.calls.length;
  cli("--space", "sp2", "add", "Two");
  await new Promise((go) => setTimeout(go, 300));
  assert.equal(host.calls.filter((args) => args.includes("changed")).length, host.calls.slice(0, asked).filter((args) => args.includes("changed")).length);
  await until(() => words().includes("Two"), "it shows once it is drawn");
});

test("while the list's computer is away, nothing that is written is lost", async () => {
  cli("--space", "sp2", "add", "Rotate tokens", "--text", "Every week");
  await until(() => words().includes("Rotate tokens"));
  host.away = true;
  await press("enter");
  await type("One\n"); // this is when it is noticed
  await until(() => panel.isAway(), "noticing it");
  await type("Two\n\tKid\n");
  await press("escape");
  assert.match(words(), /den can't be reached .*list as it was at \d\d:\d\d.* 3 things you wrote are kept here/);
  assert.match(words(), /Kid Not saved yet/);
  panel.rename(now(), panel.rows().find((r) => r.task?.title === "Rotate tokens").id);
  panel.field.set_value("Rotate all tokens");
  panel.commit(now(), true);
  await settle();
  assert.match(words(), /Rotate all tokens Not saved yet/);
  // Nothing else is promised.
  await press("space");
  assert.match(words(), /Not possible while den can't be reached/);
  assert.equal(outline("auth"), "Rotate tokens");

  // Herdr is closed and opened again.
  close(panel);
  await start();
  assert.match(words(), /den can't be reached .*The 4 things you wrote are kept here until then/);
  host.away = false;
  panel.tryAgain();
  await until(() => outline("auth") === "Rotate all tokens One Two (Kid)", "saving it");
  await until(() => !panel.gone.kept.length && !words().includes("Not saved"));
  assert.doesNotMatch(words(), /can't be reached/);
  assert.equal(list().find((s) => s.name === "auth").tasks[0].body, "Every week");
  await settle();
  assert.equal(outline("auth"), "Rotate all tokens One Two (Kid)", "and only once");
  untouched();
});

test("a window that is opened while it is away says so, and doesn't flicker", async () => {
  host.away = true;
  panel = opened(new Panel());
  panel.init(null, now());
  assert.doesNotMatch(words(), /can't be reached/, "nobody knows yet");
  await until(() => panel.isAway(), "noticing it");
  for (let i = 0; i < 20; i++) {
    if (i % 3 === 1) panel.tryAgain();
    assert.match(words(), /den can't be reached Your tasks are kept on den\. .* Try now/);
    await new Promise((go) => setTimeout(go, 2));
  }
  host.away = false;
  panel.tryAgain();
  await until(() => panel.spaces && !words().includes("can't be reached"));
});

test("what couldn't even be started doesn't count as away", async () => {
  host.missing = true;
  panel.act(now(), () => ["add", "Rotate tokens"]);
  await until(() => panel.error ?? panel.note, "the error");
  assert.ok(!panel.isAway());
  assert.doesNotMatch(words(), /can't be reached/);
  assert.deepEqual(JSON.parse(localStorage.getItem("kept") ?? "[]"), [], "it would only fail again");
  host.missing = false;
});

test("what fails late doesn't say that it is away again", async () => {
  await listening();
  let fail;
  const late = panel.heard(new Promise((_, no) => (fail = no))).catch(() => {});
  await panel.heard(Promise.resolve());
  fail(Object.assign(new Error("den can't be reached"), { away: true }));
  await late;
  assert.ok(!panel.isAway());
  await panel.heard(Promise.reject(Object.assign(new Error("den can't be reached"), { away: true }))).catch(() => {});
  assert.ok(panel.isAway());
});

test("what was written in one tab is saved by another one", async () => {
  const other = panel;
  await start();
  host.away = true;
  for (const one of [other, panel]) { one.stale = true; one.render(now()); }
  await until(() => panel.isAway() && other.isAway(), "both noticing it");
  await press("enter");
  await type("One\n");
  await press("escape");
  assert.equal(other.gone.kept.length, 0);
  host.away = false;
  other.tryAgain();
  other.stale = true;
  await settle(other);
  assert.equal(outline("auth"), "One");
  panel.tryAgain();
  await until(() => !panel.isAway() && !panel.gone.kept.length);
  await settle();
  assert.equal(outline("auth"), "One", "and only by one of them");
});

test("two tabs that come back at once save it in order, and only once", async () => {
  const other = panel;
  await start();
  host.away = true;
  for (const one of [other, panel]) { one.stale = true; one.render(now()); }
  await until(() => panel.isAway() && other.isAway(), "both noticing it");
  await press("enter");
  await type("One\nTwo\n\tKid\nOther kid\n");
  await press("escape");
  Object.assign(host, { away: false, slow: 15 });
  for (const one of [other, panel]) { one.tryAgain(); one.stale = true; one.render(now()); }
  await until(() => { other.render(now()); return !panel.gone.kept.length && !other.gone.kept.length && !words().includes("Not saved") && !words(other).includes("Not saved"); }, "saving it");
  assert.equal(outline("auth"), "One Two (Kid Other kid)");
  for (const one of [other, panel]) await settle(one);
  assert.equal(outline("auth"), "One Two (Kid Other kid)");
  assert.equal(localStorage.getItem("kept.turn"), "{}", "the next one can");
});

test("what is being saved when Herdr is closed isn't lost", async () => {
  host.away = true;
  panel.stale = true;
  await until(() => panel.isAway(), "noticing it");
  await press("enter");
  await type("One\n\tKid\n");
  await press("escape");
  // It is closed right after it has sent the first one.
  let closed = false;
  panel.call = function (cx, args, wait) {
    const sent = Panel.prototype.call.call(this, cx, args, wait);
    if (args.includes("One")) closed = !close(this);
    return sent;
  };
  host.away = false;
  panel.tryAgain();
  await until(() => closed, "sending it");
  assert.deepEqual(JSON.parse(localStorage.getItem("kept")).map((w) => w.title), ["One", "Kid"]);
  await until(() => outline("auth") === "One", "its arriving");
  const { by } = JSON.parse(localStorage.getItem("kept.turn"));
  localStorage.setItem("kept.turn", JSON.stringify({ by, at: Date.now() - 61_000 }));
  await start();
  await until(() => !panel.gone.kept.length && !words().includes("Not saved"), "saving the rest");
  assert.equal(outline("auth"), "One (Kid)");
});

test("what arrived before the connection was lost isn't saved twice", async () => {
  await press("enter");
  host.loses = "One"; // it is done there, and nobody here hears of it
  panel.field.type("One\n");
  await until(() => panel.isAway(), "noticing it");
  assert.equal(outline("auth"), "One");
  await press("escape");
  await until(() => words().includes("One Not saved yet"), "keeping it");
  Object.assign(host, { away: false, loses: null });
  panel.tryAgain();
  await until(() => !panel.gone.kept.length && !words().includes("Not saved"));
  assert.equal(outline("auth"), "One");
  await press("enter");
  await type("One\n"); // the same once more, and meant
  await press("escape");
  assert.equal(outline("auth"), "One One");
});

test("a title that somebody else has changed meanwhile isn't replaced without you", async () => {
  cli("--space", "sp2", "add", "Rotate tokens");
  await until(() => words().includes("Rotate tokens"));
  const write = async (title) => {
    host.away = true;
    panel.stale = true;
    await until(() => panel.isAway());
    panel.rename(now(), panel.rows().find((r) => r.task).id);
    panel.field.set_value(title);
    panel.commit(now(), true);
    await settle();
  };
  await write("Mine");
  cli("edit", id("Rotate tokens"), "Theirs");
  host.away = false;
  panel.tryAgain();
  await until(() => words().includes("Not saved: “Mine” It has changed since"), "saying so");
  assert.equal(outline("auth"), "Theirs");
  await click("save-kept");
  await until(() => outline("auth") === "Mine");
  await until(() => !words().includes("Not saved"));

  await write("Mine again");
  cli("edit", id("Mine"), "Theirs again");
  host.away = false;
  panel.tryAgain();
  await until(() => words().includes("Not saved: “Mine again”"));
  await click("drop-kept");
  assert.equal(outline("auth"), "Theirs again");
  assert.doesNotMatch(words(), /Not saved|Mine/);
});

test("a list that is open as a text keeps what is typed while it is away", async () => {
  cli("--space", "sp2", "add", "Rotate tokens");
  await until(() => words().includes("Rotate tokens"));
  panel.editText(now());
  await settle();
  const { doc, editor } = panel.txt;
  assert.match(doc.value, /Rotate tokens/);
  host.away = true;
  const typed = `${doc.value}- [ ] Write it down\n`;
  editor.set_value(typed);
  editor.handlers.change({}, now());
  await until(() => panel.gone.kept.length, "keeping it");
  panel.leaveText(now());
  await settle();
  await start(); // Herdr is opened again
  assert.equal(JSON.parse(localStorage.getItem("kept"))[0].text, typed);
  host.away = false;
  panel.tryAgain();
  await until(() => !panel.gone.kept.length, "writing it there");
  await until(() => panel.txt.unsaved.size === 1, "an unsaved text");
  panel.editText(now());
  await until(() => panel.txt.doc?.value === typed, "going on with it");
  panel.dropText(now(), panel.txt.doc.space);
  await settle();
});

test("an answer stays where it is until it can be sent", async () => {
  const asked = JSON.parse(cli("--space", "sp2", "ask", "Which one?", "-o", "Blue", "-o", "Green")).id;
  await until(() => words().includes("Which one?"));
  panel.show(now(), asked);
  await settle();
  panel.choose(now(), asked, 1);
  host.away = true;
  panel.send(now(), asked);
  await until(() => panel.isAway());
  await settle();
  assert.equal(panel.unsent(asked).choice, "Green");
  host.away = false;
  panel.tryAgain();
  await settle();
  panel.send(now(), asked);
  await settle();
  assert.equal(JSON.parse(cli("show", asked)).answer.choice, "Green");
});

test("the pane is away as well, and comes back", async () => {
  const one = JSON.parse(cli("--space", "sp2", "add", "Rotate tokens", "--text", "Every week")).id;
  const pane = await beside(one);
  assert.match(words(pane), /Rotate tokens.*Every week/);
  host.away = true;
  pane.stale = true;
  await settle(pane);
  assert.match(words(pane), /den can't be reached.*Every week/);
  host.away = false;
  pane.tryAgain();
  pane.stale = true;
  await settle(pane);
  assert.doesNotMatch(words(pane), /can't be reached/);
  assert.ok(!host.calls.some((args) => args.includes("spaces")));
});

test("what an agent there points at shows here, if its terminal does", async () => {
  const one = JSON.parse(cli("--space", "sp2", "add", "Rotate tokens")).id;
  await until(() => words().includes("Rotate tokens"));
  const wish = (what, terminal = "t7") => writeFileSync(join(DIR, "herdbook/focus.json"), JSON.stringify({ terminal, by: "auth/builder", at: Date.now(), ...what }));
  wish({ ids: [one] }, "t8");
  await new Promise((go) => setTimeout(go, 400));
  panel.render(now());
  assert.deepEqual(panel.marks(), {}, "that one isn't in this window");
  wish({ ids: [one] });
  await until(() => panel.marks()["den/t7"], "the highlight");
  const before = JSON.stringify(host.shared["herdbook.wish"]);
  Reader.prototype.overheard.call({}, { ids: [one], terminal: "t7", age: 0 });
  assert.equal(JSON.stringify(host.shared["herdbook.wish"]), before, "the pane doesn't ask for it once more");
  assert.deepEqual(panel.marked(), [one]);
  wish({ ids: [] });
  await until(() => !panel.marks()["den/t7"], "taking it away");
  assert.ok(!("answer" in JSON.parse(readFileSync(join(DIR, "herdbook/focus.json"), "utf8"))), "the den's own window answers");
});

// ---- files

const PNG = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64");
const copies = join(HOME, "memory/from-den/herdbook");

test("pictures come here before they are drawn", async () => {
  const shot = join(HOME, "shot.png");
  writeFileSync(shot, PNG);
  const one = JSON.parse(cli("--space", "sp2", "add", "Look", "--text", `![It](${shot})`)).id;
  host.shared["herdbook.open"] = { tab: "b1", id: one };
  const pane = opened(new Reader());
  pane.init(null, now());
  const paths = (of = pane) => { const all = []; const walk = (el) => { if (typeof el !== "object") return; if (typeof el.path === "string") all.push(el.path); el.kids.forEach(walk); }; walk(of.render(now())); return all; };
  let waited = 0; // its place is there first, and nothing in it
  const [path] = await until(() => { const all = paths(); waited += !all.length && Boolean(pane.spaces); return all.length ? all : null; }, "the picture");
  assert.ok(waited, "it isn't drawn before it is here");
  assert.match(path, /^memory\/from-den\/herdbook\/[0-9a-f]{16}-1x1\.png$/);
  assert.deepEqual(readFileSync(join(HOME, path)), PNG);
  pane.look(one);
  await until(() => host.overlays.length, "the large picture");
  // The large view has its own, and may be shown one that wasn't drawn yet.
  const other = join(HOME, "other.png");
  await until(() => panel.get(one), "the task in the list");
  writeFileSync(other, Buffer.concat([PNG, Buffer.from("another")]));
  const [second] = panel.pictures({ ...panel.get(one).task, body: JSON.parse(cli("show", JSON.parse(cli("--space", "sp2", "add", "Look again", "--text", `![It](${other})`)).id)).body });
  assert.notEqual(second.file, path.split("/").at(-1));
  host.props = { ...host.overlays[0].props, all: [second] };
  const look = new Look();
  look.init(null, now());
  look.size = { width: 900, height: 700 };
  assert.deepEqual(paths(look), []);
  await until(() => paths(look)[0] === `memory/from-den/herdbook/${second.file}`, "the large picture");
  assert.ok(existsSync(join(copies, second.file)));
  host.away = true;
  host.props = { ...host.props, all: [{ ...host.props.all[0], file: "0123456789abcdef-1x1.png" }] };
  look.init(null, now());
  await until(() => text(look.render(now())).includes("den can't be reached"), "saying so");
});

test("files go there in parts", async () => {
  const one = JSON.parse(cli("--space", "sp2", "add", "Read it")).id;
  await until(() => words().includes("Read it"));
  const bytes = Buffer.alloc(1_300_000, "0123456789abcdef-");
  const file = join(HOME, "a long one.txt");
  writeFileSync(file, bytes);
  panel.attach(now(), one, [file, join(HOME, "gone.txt")]);
  await until(() => (JSON.parse(cli("show", one)).body ?? "").includes("](") , "the link");
  const body = JSON.parse(cli("show", one)).body;
  const name = /^\[a long one\.txt\]\((\w+_a-long-one\.txt)\)$/.exec(body)?.[1];
  assert.ok(name, body);
  assert.deepEqual(readFileSync(join(DIR, "herdbook", name)), bytes);
  assert.equal(host.calls.filter((args) => args.includes("send")).length, 3);
  await until(() => words().includes("gone.txt can't be read"), "saying what is wrong");

  panel.locate(now(), name);
  await until(() => host.opens.length, "the folder");
  assert.deepEqual(host.opens, [["open", "-R", join(copies, name)]]);
  assert.deepEqual(readFileSync(join(copies, name)), bytes);
});

test("on Windows, what is longer than a command may be goes ahead", async () => {
  host.home = join(HOME, "C:\\you");
  const long = `"One" – é 😀 \\ and so on\n`.repeat(2500);
  const one = JSON.parse(cli("--space", "sp2", "add", "Long")).id;
  await until(() => panel.get(one));
  panel.act(now(), () => ["edit", one, `--text=${long}`, "--", "Longer"]);
  await until(() => panel.get(one).task.title === "Longer");
  assert.equal(JSON.parse(cli("show", one)).body, long.trim());
  const file = join(HOME, "long.txt");
  writeFileSync(file, Buffer.from(Uint8Array.from({ length: 200_000 }, (_, i) => i * 7)));
  panel.attach(now(), one, [file]);
  const name = await until(() => /\((\w+_long\.txt)\)/.exec(panel.get(one).task.body)?.[1], "the link");
  assert.deepEqual(readFileSync(join(DIR, "herdbook", name)), readFileSync(file));
  for (const args of host.calls) assert.ok(args.join(" ").length < 32_000, args.slice(0, 9).join(" ").slice(0, 200));
  assert.deepEqual(readdirSync(join(DIR, "herdbook/coming")), [], "nothing stays behind");
});

test("what was copied in this window is pasted, and not what was copied there", async () => {
  const one = JSON.parse(cli("--space", "sp2", "add", "Paste here")).id;
  await until(() => words().includes("Paste here"));
  const [a, b] = ["a.txt", "b.txt"].map((name) => join(HOME, name));
  writeFileSync(a, "A");
  writeFileSync(b, "B");
  for (const [home, program] of [[HOME, "osascript"], [join(HOME, "C:\\you"), "powershell.exe"]]) {
    Object.assign(host, { home, opens: [], says: `${a}\0${b}\n` });
    panel.attach(now(), one, ["--pasted"]);
    await until(() => panel.get(one).task.body?.split("](").length === 3, "both files");
    assert.equal(host.opens[0][0], program);
    cli("edit", one, "--text", "");
    await until(() => !panel.get(one).task.body, "seeing it empty");
  }
  host.says = "";
  panel.attach(now(), one, ["--pasted"]);
  await until(() => words().includes("there is nothing to attach"));
  assert.ok(!host.calls.some((args) => args.includes("--pasted")), "the other clipboard is left alone");
});

test("a page opens in the browser here", async () => {
  const [shot, page] = [join(HOME, "shot.png"), join(HOME, "try.html")];
  writeFileSync(shot, PNG);
  writeFileSync(page, "<p>Try it</p>");
  const one = JSON.parse(cli("--space", "sp2", "add", "Try", "--text", `![Try](${page}){still=${shot}}`)).id;
  const name = /\((\w+\.page)\)/.exec(JSON.parse(cli("show", one)).body)[1];
  await until(() => words().includes("Try"));
  panel.play(now(), one, name);
  await until(() => host.opens.length, "the browser");
  assert.deepEqual(host.opens, [["open", join(copies, `play/${one}-page.html`)]]);
  assert.match(readFileSync(host.opens[0][1], "utf8"), /Try it/);
  // And from the large picture.
  host.props = { all: panel.pictures(panel.get(one).task), id: one, list: "herdbook", folder: "memory/from-den/herdbook" };
  const look = new Look();
  look.init(null, now());
  look.play(now());
  await until(() => host.opens.length === 2 && !look.playing, "the browser again");
  assert.equal(look.trouble, null);
  // On Windows its own programs do it, and paths are written in another way.
  host.home = join(HOME, "C:\\you"); // all that it is told by
  host.opens = [];
  panel.play(now(), one, name);
  await until(() => host.opens.length, "the browser");
  assert.equal(host.opens[0][0], "explorer.exe");
  assert.match(host.opens[0][1], /^[^/]*C:\\you\\memory\\from-den\\herdbook\\play\\\w+-page\.html$/);
});

test("only the page of the task is opened", async () => {
  const one = JSON.parse(cli("--space", "sp2", "add", "Look at it")).id;
  close(panel); // it asks for other things
  try {
    for (const page of ["play/other.html", "play/run.command", `play/${one}.html.exe`, `../${one}.html`, "0123456789abcdef_run.exe", undefined]) {
      Object.assign(host, { opens: [], calls: [], instead: { page, files: ["0123456789abcdef.mp4"] } });
      await assert.rejects(play(one, "0123456789abcdef.page"), /is no page of this task/);
      assert.deepEqual(host.opens, []);
      assert.ok(!host.calls.some((args) => args.includes("read")), "nothing is copied for it");
    }
  } finally { host.instead = null; }
});

test("a task is dragged as what its terminal can take", async () => {
  cli("--space", "sp2", "add", "Rotate tokens");
  const row = await until(() => { const r = panel.rows().find((r) => r.task?.title === "Rotate tokens"); return r && drawn(`task-${r.id}`) && r; });
  const el = () => drawn(`task-${row.id}`);
  assert.deepEqual(el().$drag_paths, [`<herdbook task="${row.id}">Rotate tokens</herdbook>`]);
  assert.deepEqual(el().$drag_paths_with, { on: "den" }, "a terminal of the den is given the words as they are");
  host.panes = [{ pane: "p1", tab: "b1", terminal: "box/t7" }];
  panel.refer(now(), row.id);
  const path = join(copies, `tasks/${panel.get(row.id).task.file}`);
  await until(() => existsSync(path) && readFileSync(path).length, "its file");
  assert.deepEqual(el().$drag_paths, [path]);
  assert.equal(el().$drag_paths_with, undefined, "Herdr copies a file of this computer to any other");
  assert.match(readFileSync(path, "utf8"), /A task from Herdbook, in tide \/ auth|A task from Herdbook, in auth/);
});

test("an attached file is drawn as one in the field that names it", () => {
  const token = { text: "[notes.pdf](0123456789abcdef_notes.pdf)", label: "notes.pdf" };
  assert.match(text(panel.chip({ token, line_height: 17, available_width: 200 }, {})), /notes\.pdf/);
});
