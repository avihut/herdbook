import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { checkAt, portions, addArgs, address, advised, age, agentName, ago, allLabels, answerArgs, answerLabel, answerOf, asksIn, asTyped, brief, byId, byUse, canStart, chipped, closedSpaces, couldWait, cut, fade, find, firstLine, fitLabels, fitted, gist, groupOf, guess, hasLabel, HELD, herdrSpaces, initial, INTO, inView, isDark, isFile, isMention, keyMove, kindOf, labelChoices, landing, left, linksIn, local, marked, mentioned, moveArgs, nearest, nestDraft, newTasks, nextAsk, nextGroup, past, pictureOf, pieces, placed, planFolders, planFrom, planId, planKey, planNews, planRows, previewOf, progress, project, projects, prose, readable, ringed, rowsIn, rowsOf, short, spaceIn, STATUSES, statusRows, taskChoices, titleEnd, travel, unbroken, visit, waitsFor, whereabouts, withDraft, withoutImages } from "../mods/herdbook/lib.js";

const task = (id, kids = [], more = {}) => ({ id, title: `Task ${id}`, status: "todo", assignee: null, kids, ...more });
// tide: a(b, c(d)), e   auth: f, g   docs: nothing
const book = () => [
  { id: "auth", name: "auth", parent: "tide", herdr: "h2", tasks: [task("f"), task("g")] },
  { id: "tide", name: "tide", parent: null, herdr: "h1", tasks: [task("a", [task("b"), task("c", [task("d")])]), task("e")] },
  { id: "docs", name: "docs", parent: "tide", herdr: "h3", tasks: [] },
  { id: "other", name: "other", parent: null, herdr: "m/h1", tasks: [] },
];
const ids = (rows) => rows.map((r) => r.id).join(" ");

// What the command would do, to check where things really end up.
function apply(spaces, args) {
  const copy = structuredClone(spaces);
  const space = args[0] === "--space" ? args.splice(0, 2)[1] : null;
  const [, id, place, at] = args;
  const from = find(copy, id);
  from.siblings.splice(from.at, 1);
  if (!place) copy.find((s) => s.id === space).tasks.push(from.task);
  else if (place === "--under") find(copy, at).task.kids.push(from.task);
  else { const to = find(copy, at); to.siblings.splice(to.at + (place === "--after" ? 1 : 0), 0, from.task); }
  return copy;
}

test("Herdr's spaces, with parents per machine and no loops", () => {
  const live = [{ id: "h1", name: "tide", machine: null }, { id: "h2", name: "auth", machine: null }, { id: "m/h1", name: "far", machine: "m" }, { id: "m/h2", name: "near", machine: "m" }];
  const parents = { "": { parents: { h2: "h1", h1: "gone" } }, m: { parents: { h1: "h2", h2: "h1" } } };
  assert.deepEqual(herdrSpaces(live, parents).map((s) => s.parent), ["gone", "h1", "", ""]);
  assert.deepEqual(herdrSpaces(live, null).map((s) => s.parent), ["", "", "", ""]);
});

test("a space is closed only when its machine can say so", () => {
  const live = [{ id: "h1" }];
  const closed = (machines) => [...closedSpaces(book(), live, machines)].sort();
  assert.deepEqual(closed([{ name: null, layout: "ready" }, { name: "m", layout: "ready" }]), ["auth", "docs", "other"]);
  assert.deepEqual(closed([{ name: null, layout: "ready" }, { name: "m", layout: "unavailable" }]), ["auth", "docs"]);
  assert.deepEqual(closed([{ name: null, layout: "loading" }, { name: "m", layout: "ready" }]), ["other"]);
});

test("a project is its top space and what is inside, in Herdr's order", () => {
  assert.deepEqual(project(book(), "docs", ["h3", "h1", "h2"]).map((s) => s.id), ["tide", "docs", "auth"]);
  assert.deepEqual(project(book(), "other").map((s) => s.id), ["other"]);
  assert.deepEqual(project(book(), "nope"), []);
  const loop = [{ id: "x", parent: "y", tasks: [] }, { id: "y", parent: "x", tasks: [] }];
  assert.equal(project(loop, "x").length, 2);
});

test("rows follow folding, hiding and filtering", () => {
  const [auth, tide, docs] = book();
  assert.equal(ids(rowsOf([tide])), "a b c d e");
  assert.equal(ids(rowsOf([tide], { folded: new Set(["c"]) })), "a b c e");
  assert.equal(ids(rowsOf([tide, auth, docs], { heads: true, folded: new Set(["tide"]) })), "tide auth f g docs");
  assert.equal(ids(rowsOf([tide, docs], { heads: true, folded: new Set(["a"]), query: "task D" })), "tide a c d");
  assert.equal(ids(rowsOf([tide, docs], { heads: true, folded: new Set(["a", "tide"]), closed: new Set(["docs"]) })), "tide");
  tide.tasks[0].kids[0].status = "done";
  assert.equal(ids(rowsOf([tide], { hideDone: true })), "a c d e");
  assert.deepEqual(progress(tide.tasks[0]), { all: 3, finished: 1 });
  assert.equal(left([tide, auth]), 6);
});

test("lines run past a row only where a later sibling follows", () => {
  const rows = rowsOf([book()[1]]);
  assert.deepEqual(rows.map((r) => [r.id, r.last, r.through]), [["a", false, []], ["b", false, [true]], ["c", true, [true]], ["d", true, [true, false]], ["e", true, []]]);
});

test("a new task is typed where it will be", () => {
  const spaces = book();
  const tide = spaces[1];
  const rows = rowsOf([tide]); // a b c d e
  const at = (draft) => ids(withDraft(rows, { space: "tide", parent: null, after: null, ...draft }));
  assert.equal(at({ after: "a" }), "a b c d draft e");
  assert.equal(at({ parent: "a", after: "b" }), "a b draft c d e");
  assert.equal(at({ parent: "a" }), "a b c d draft e");
  assert.equal(at({}), "a b c d e draft");
  assert.equal(ids(withDraft([], { space: "docs", parent: null, after: null })), "draft");
  const drawn = withDraft(rows, { space: "tide", parent: "c", after: "d" });
  assert.deepEqual(drawn.filter((r) => r.depth === 2).map((r) => [r.id, r.last]), [["d", false], ["draft", true]]);
  assert.equal(rows[3].last, true, "the rows themselves stay as they were");

  let draft = { space: "tide", parent: null, after: "a" };
  draft = nestDraft(spaces, draft, "nest");
  assert.deepEqual(draft, { space: "tide", parent: "a", after: null });
  draft = nestDraft(spaces, draft, "nest");
  assert.equal(draft.parent, "c", "under the last one there");
  draft = nestDraft(spaces, nestDraft(spaces, draft, "unnest"), "unnest");
  assert.deepEqual(draft, { space: "tide", parent: null, after: "a" });
  assert.equal(nestDraft(spaces, draft, "unnest"), draft);
  assert.deepEqual(addArgs(draft, "-x"), ["add", "--after", "a", "--", "-x"]);
  assert.deepEqual(addArgs({ space: "docs", parent: null, after: null }, "x"), ["--space", "docs", "add", "--", "x"]);
});

test("landing: into, between, and as deep as the pointer asks", () => {
  const rows = rowsOf([book()[1]]); // a b c d e
  const none = new Set();
  assert.deepEqual(landing(rows, 1, 0.5, 0, none), { mode: "into", space: "tide", parent: "b", before: null, row: 1 });
  const line = (i, frac, want, moving = none) => { const l = landing(rows, i, frac, want, moving, "tide"); return [l.parent, l.before, l.depth, l.after]; };
  assert.deepEqual(line(0, 0.1, 5), [null, "a", 0, -1], "above the first row");
  assert.deepEqual(line(0, 0.9, 0), ["a", "b", 1, 0], "an open task takes it inside");
  assert.deepEqual(line(3, 0.9, 9), ["d", null, 3, 3], "below d, as deep as it goes");
  assert.deepEqual(line(3, 0.9, 1), ["a", null, 1, 3], "less deep: beside c");
  assert.deepEqual(line(3, 0.9, 0), [null, "e", 0, 3]);
  assert.deepEqual(line(2, 0.5, 1, new Set(["c", "d"])), ["a", null, 1, 1], "over itself: stays");
  assert.deepEqual(line(2, 0.5, 0, new Set(["c", "d"])), [null, "e", 0, 1], "over itself, sideways: un-nests");
  assert.deepEqual(line(9, 0.5, 0), [null, "a", 0, -1], "no row there");
});

test("landing in an empty space, and around headings", () => {
  const [auth, tide, docs] = book();
  const rows = rowsOf([tide, auth, docs], { heads: true, folded: new Set(["a"]) }); // tide a e auth f g docs
  const none = new Set();
  assert.deepEqual(landing(rows, 6, 0.5, 2, none), { mode: "line", space: "docs", parent: null, before: null, depth: 0, after: 6 });
  assert.equal(landing(rows, 3, 0.1, 0, none).space, "tide", "just above a heading belongs to the space before");
  assert.equal(landing(rows, 3, 0.9, 0, none).before, "f");
  assert.equal(landing(rows, 1, 0.9, 5, none).depth, 0, "not inside something folded");
  assert.equal(landing([], 0, 0.5, 0, none, "docs").space, "docs");
  assert.equal(landing([], 0, 0.5, 0, none), null);
});

// Every place a drag can ask for, done by the command's rules, ends up there.
test("every landing puts the task where the line was", () => {
  const spaces = book();
  const shown = project(spaces, "tide");
  for (const folded of [new Set(), new Set(["c"]), new Set(["a"])]) {
    const rows = rowsOf(shown, { heads: true, folded });
    for (const row of rows.filter((r) => r.kind === "task")) {
      const moving = new Set([row.id]);
      const walk = (t) => t.kids.forEach((k) => { moving.add(k.id); walk(k); });
      walk(row.task);
      for (let i = 0; i < rows.length; i++) for (const frac of [0, 0.5, 1]) for (const want of [0, 1, 2, 3]) {
        const to = landing(rows, i, frac, want, moving);
        const say = `${row.id} at ${i} ${frac} ${want}`;
        assert.ok(!moving.has(to.parent) && !moving.has(to.before), say);
        const args = moveArgs(spaces, row.id, to);
        const now = find(args ? apply(spaces, args) : spaces, row.id);
        assert.equal(now.parent?.id ?? null, to.parent, say);
        assert.equal(now.space, to.space, say);
        if (to.mode === "line") assert.equal(now.siblings[now.at + 1]?.id ?? null, to.before, say);
      }
    }
  }
});

test("the keyboard moves one step, past parents and into the next space", () => {
  const spaces = book();
  const members = project(spaces, "tide");
  const move = (id, how, closed = new Set()) => keyMove(spaces, members, closed, id, how)?.join(" ") ?? null;
  assert.equal(move("c", "nest"), "move c --under b");
  assert.equal(move("b", "nest"), null);
  assert.equal(move("d", "unnest"), "move d --after c");
  assert.equal(move("a", "unnest"), null);
  assert.equal(move("c", "up"), "move c --before b");
  assert.equal(move("b", "up"), "move b --before a");
  assert.equal(move("e", "down"), "move e --before f");
  assert.equal(move("f", "up"), "move f --after e");
  assert.equal(move("g", "down"), "--space docs move g");
  assert.equal(move("g", "down", new Set(["docs"])), null, "not into a closed space");
  assert.equal(move("a", "up"), null);
});

test("the selection goes to the nearest row that is left", () => {
  const before = rowsOf([book()[1]]); // a b c d e
  const without = (...gone) => before.filter((r) => !gone.includes(r.id));
  assert.equal(nearest(before, before, "c"), "c");
  assert.equal(nearest(before, without("b"), "b"), "c");
  assert.equal(nearest(before, without("c", "d"), "c"), "b");
  assert.equal(nearest(before, without("e"), "e"), "d");
  assert.equal(nearest(before, [], "e"), null);
});

test("only the rows in view are drawn, and the rest keep their room", () => {
  const heights = [...Array(1000)].map((_, i) => 30 + (i % 3) * 18);
  const total = heights.reduce((a, b) => a + b);
  for (const offset of [0, 1, 500, 20_000, total - 600, total + 500]) {
    const { from, to, above, below } = inView(heights, offset, 600, 300);
    const drawn = heights.slice(from, to).reduce((a, b) => a + b, 0);
    assert.equal(above + drawn + below, total);
    assert.ok(from === 0 || from === 999 || above + heights[from] >= offset - 300);
    assert.ok(to === 1000 || above + drawn > offset + 900, `${offset}`);
    assert.ok(to - from < 50 && to > from, `${offset}: ${from} to ${to}`);
  }
  assert.deepEqual(inView([], 0, 600, 300), { from: 0, to: 0, above: 0, below: 0 });
  assert.ok(guess(rowsOf([{ id: "s", tasks: [task("x", [], { title: "long ".repeat(30) })] }])[0], 200) > 60);
});

test("back and forward, past places that are gone", () => {
  const trail = { past: [], future: [] };
  const all = () => true;
  visit(trail, 1); visit(trail, 2);
  assert.equal(travel(trail, 3, "back", all), 2);
  assert.equal(travel(trail, 2, "back", all), 1);
  assert.equal(travel(trail, 1, "back", all), null);
  assert.equal(travel(trail, 1, "forward", (p) => p !== 2), 3);
  assert.equal(travel(trail, 3, "back", all), 1);
  visit(trail, 1);
  assert.deepEqual(trail, { past: [1], future: [] });
});

test("words", () => {
  assert.deepEqual([5, 60, 7200, 86400 * 40].map((s) => ago(0, s * 1000)), ["just now", "1 minute ago", "2 hours ago", "1 month ago"]);
  assert.equal(firstLine("\n## **Why** it fails\n\nmore"), "Why it fails");
  assert.equal(firstLine(null), "");
  assert.equal(past("Finish “Make it”"), "Finished “Make it”");
  assert.equal(past("Label “Make it” with docs"), "Labeled “Make it” with docs");
  assert.equal(past("Take docs off “Make it”"), "Took docs off “Make it”");
  assert.equal(past("Change the labels of “Make it”"), "Changed the labels of “Make it”");
  assert.equal(past("Make “A” wait for “B”"), "Made “A” wait for “B”");
  assert.equal(past("Stop “A” waiting for “B”"), "Stopped “A” waiting for “B”");
  assert.equal(past("Change what “A” waits for"), "Changed what “A” waits for");
});

test("a text loads no images", () => {
  for (const s of ["![a](https://x.y/z.png)", "!![a](https://x.y)", "a![b [c] d](<//x.y>)", "![a][b]\n\n- [b]: https://x.y", "![a\\]](https&#58;//x.y)", "![[a]](h\\ttp://x.y)", "!\\![a](b)"]) assert.doesNotMatch(withoutImages(s), /!\[/, s);
  assert.equal(withoutImages("See ![it](https://x.y), [this](https://x.y) & `vec![1]`!"), "See ! [it](https://x.y), [this](https://x.y) & `vec! [1]`!");
});

// Sign-in: S1.1 done, S1.2 (a step done, a step open), S1.3 needs S1.2.  Later: all done.
const row = (key, more = {}) => ({ key, title: `Row ${key}`, done: false, ...more });
const plan = (change = {}) => planFrom({ id: "v1", file: "docs/plan.md", branch: "main", groups: [
  { key: "#sign-in", title: "Sign-in", rows: [row("S1.1", { id: "S1.1", done: true }), row("S1.2", { labels: ["server"], kids: [row("step", { done: true }), row("step-2")], ...change }), row("S1.3", { needs: ["S1.2", "S9.9"] })] },
  { key: "#later", title: "Later", above: ["Sign-in"], rows: [row("old", { done: true })] },
] });
const drawn = (rows) => rows.map((r) => `${"  ".repeat(r.depth)}${r.kind === "head" ? "# " : ""}${r.item.key}`);

test("a plan's rows: open ones under their headings", () => {
  assert.deepEqual(drawn(planRows(plan(), "t")), ["# #sign-in", "S1.2", "  step-2", "S1.3"]);
  assert.deepEqual(drawn(planRows(plan(), "t", { all: true })), ["# #sign-in", "S1.1", "S1.2", "  step", "  step-2", "S1.3", "# #later", "old"]);
  assert.deepEqual(drawn(planRows(plan(), "t", { query: "SERVER" })), ["# #sign-in", "S1.2"]);
  assert.deepEqual(drawn(planRows(plan(), "t", { query: "row old" })), ["# #later", "old"], "finished ones are found too");
  assert.deepEqual(drawn(planRows(plan(), "t", { folded: new Set([planId("t", "S1.2")]) })), ["# #sign-in", "S1.2", "S1.3"]);
  assert.deepEqual(drawn(planRows(plan(), "t", { folded: new Set([planId("t", "#sign-in")]) })), ["# #sign-in"]);
  assert.equal(planRows(plan(), "t")[0].count, 3, "open ones, steps too");
  // A finished row stays while a step under it is open.
  assert.deepEqual(drawn(planRows(plan({ done: true }), "t")), ["# #sign-in", "S1.2", "  step-2", "S1.3"]);
  assert.equal(planFrom({ id: "v1", groups: [{ key: "#a", title: "A", rows: [] }] }).groups, null, "no rows, no plan");
  assert.equal(planFrom({ id: null }).groups, null);
});

test("a row's id never passes for a task's", () => {
  assert.deepEqual(planKey(planId("fcs", "S1.2")), { top: "fcs", key: "S1.2" });
  assert.deepEqual(planKey(planId("fcs", "#a-b")), { top: "fcs", key: "#a-b" });
  for (const id of ["fcs", "new-1", null, undefined, "plan"]) assert.equal(planKey(id), null);
});

test("what a row waits for, and what is new in a plan", () => {
  const open = plan();
  assert.deepEqual(waitsFor(open, open.index.get("S1.3").item), ["S1.2"], "a row that isn't there holds up nothing");
  assert.deepEqual(waitsFor(open, open.index.get("#sign-in").item), []);
  const done = plan({ done: true });
  assert.deepEqual(waitsFor(done, done.index.get("S1.3").item), []);
  assert.equal(planNews(open, plan()), null);
  assert.equal(planNews(open, done), "“Row S1.2” is finished in the plan. “Row S1.3” can start");
  assert.equal(planNews(done, open), null, "opened again");
  assert.equal(planNews(open, plan({ done: true, kids: [row("step", { done: true }), row("step-2", { done: true })] })), "2 rows are finished in the plan. “Row S1.3” can start");
});

test("where a plan may be: folders on this computer, the top space's first", () => {
  const live = [{ id: "h2", folder: "/b" }, { id: "h1", folder: "/a" }, { id: "h3", folder: "/a" }, { id: "m/h1", machine: "m", folder: "/c" }, { id: "h9", folder: "" }];
  assert.deepEqual(planFolders(project(book(), "auth", ["h1", "h2", "h3"]), live), ["/a", "/b"]);
  assert.deepEqual(planFolders(project(book(), "other"), live), []);
  assert.deepEqual(planFolders(project(book(), "auth"), []), []);
});

// ---- decisions

const asked = (id, more = {}) => ({
  id, title: id, body: null, status: "todo", kids: [], assumed: null, answer: null,
  ask: { num: 1, by: "auth/builder", from: { id: "t7", space: "s2" }, options: [{ title: "A", text: null }, { title: "B", text: null }], recommended: 1 }, ...more,
});

test("what an answer would be", () => {
  const open = asked("q");
  assert.equal(answerOf(open, {}), null, "a recommendation is not a choice");
  assert.equal(answerOf(open, { choice: "C", text: " \n" }), null, "an option that is gone");
  assert.deepEqual(answerOf(open, { choice: "B", text: " x " }), { option: 1, text: "x" });
  assert.deepEqual(answerArgs("q", { option: 1, text: "x" }), ["answer", "q", "--option", "2", "--", "x"]);
  assert.deepEqual(answerArgs("q", { option: null, text: "-x" }), ["answer", "q", "--", "-x"]);
  assert.equal(answerLabel(open, answerOf(open, { choice: "A" })), "Send answer");

  const went = asked("q", { assumed: 0 });
  assert.equal(answerLabel(went, answerOf(went, {})), "Keep “A”");
  assert.equal(answerLabel(went, answerOf(went, { choice: "A", text: "x" })), "Keep “A”");
  assert.equal(answerLabel(went, answerOf(went, { choice: "B" })), "Change to “B”");
  // Words alone are an answer of their own, and not a note to what it went on with.
  assert.deepEqual(answerOf(went, { text: "Neither" }), { option: null, text: "Neither" });
  assert.equal(answerLabel(went, answerOf(went, { text: "Neither" })), "Send answer");
});

test("what an answer would be where any number can be picked", () => {
  const open = asked("q", { ask: { ...asked("q").ask, options: ["A", "B", "C"].map((title) => ({ title, text: null })), recommended: null, many: [0, 2] } });
  assert.deepEqual([0, 1, 2].map((i) => advised(open.ask, i)), [true, false, true]);
  assert.deepEqual([0, 1].map((i) => advised(asked("q").ask, i)), [false, true]);
  const would = (unsent) => { const a = answerOf(open, unsent); return a && [answerArgs("q", a).slice(2), answerLabel(open, a)]; };
  assert.equal(would({}), null, "what is recommended isn't ticked");
  assert.equal(would({ choice: "A" }), null, "from when it asked for one");
  assert.equal(would({ ticked: ["gone"] }), null, "which isn't the same as none of them");
  assert.deepEqual(would({ ticked: ["C", "A", "gone"], text: " x" }), [["--option", "1,3", "--", "x"], "Send 2 of 3"]);
  assert.deepEqual(would({ ticked: [] }), [["--none"], "Send “None of them”"]);
  assert.deepEqual(would({ text: "Something else" }), [["--", "Something else"], "Send answer"]);
  assert.equal(gist(open), "builder asks, pick any of 3");
});

test("what the list says about a question", () => {
  assert.equal(gist(asked("q")), "builder asks, 2 options");
  assert.equal(gist(asked("q", { ask: { ...asked("q").ask, options: [] } })), "builder asks");
  assert.equal(gist(asked("q", { assumed: 1 })), "builder went with “B”");
  assert.equal(gist(asked("q", { status: "done", answer: { option: 0, choice: "A", text: "x" } })), "→ A");
  assert.equal(gist(asked("q", { status: "done", answer: { option: null, choice: null, text: "\n# Both\nof them" } })), "→ Both");
  assert.equal(gist(asked("q", { status: "done", body: "It was closed" })), "It was closed");
});

test("where an answer is", () => {
  const at = (told, more = { status: "done", answer: { option: 0 } }) => whereabouts(asked("q", { ...more, told }), true);
  assert.deepEqual(["soon", "later", "told", "missed", undefined].map((told) => at(told)), ["Going to builder in a moment", "Waiting until builder can hear it", "builder knows", "builder isn't there any more, and wasn't told", ""]);
  const since = (ms) => whereabouts(asked("q", { status: "done", finished: 1000, answer: { option: 0 }, told: "soon" }), true, 1000 + ms);
  assert.deepEqual([since(HELD), since(HELD + 1)], ["Going to builder in a moment", "Held up, maybe by unsent text in builder’s chat"]);
  assert.equal(at(undefined, {}), "Goes back to builder");
  assert.equal(at("soon", {}), "builder will hear that it is open again");
  assert.equal(whereabouts(asked("q"), false), "builder isn't running any more");
  for (const more of [{}, { status: "done", answer: { option: 0 }, told: "missed" }]) assert.equal(whereabouts(asked("q", { ask: { ...asked("q").ask, from: null }, ...more }), false), "builder will look for the answer itself");
  assert.equal(at("told", { status: "done" }), "builder knows", "closed without an answer");
  assert.equal(whereabouts(asked("q", { status: "done", ask: { ...asked("q").ask, from: null } }), false), "");
});

test("the next question", () => {
  const spaces = [{ tasks: [asked("went", { assumed: 0 }), asked("one"), { ...asked("plain"), ask: null, kids: [asked("two")] }] }, { tasks: [asked("done", { status: "done" }), asked("three")] }];
  const order = [];
  for (let at = null, i = 0; i < 5; i++) order.push((at = nextAsk(spaces, at).id));
  assert.deepEqual(order, ["one", "two", "three", "went", "one"]);
  assert.equal(nextAsk(spaces, null).waiting, 3);
  assert.deepEqual(nextAsk([], "x"), { id: null, waiting: 0 });
});

test("after an answer, the next question is the one below it", () => {
  const at = (id, created, more = {}) => asked(id, { importance: "normal", created, ...more });
  const spaces = [{ id: "s", tasks: [at("old", 1), at("done", 2, { answer: { option: 0 }, status: "done" }), at("new", 3), at("went", 4, { assumed: 0 })] }];
  assert.equal(nextAsk(spaces, "done").id, "new");
  spaces[0].tasks[2].answer = { option: 0 };
  assert.equal(nextAsk(spaces, "new").id, "old", "one that was skipped comes before what was assumed");
});

// tide: a(b, high?(d)), low?, e   auth: old?, new?, went on with
const asking = () => {
  const q = (id, importance, created, more = {}) => asked(id, { importance, created, title: `Task ${id}`, ...more });
  return [
    { id: "tide", name: "tide", parent: null, herdr: "h1", tasks: [task("a", [task("b"), q("high", "high", 9, { kids: [task("d")] })]), q("low", "low", 1), task("e")] },
    { id: "auth", name: "auth", parent: "tide", herdr: "h2", tasks: [q("new", "normal", 8), q("old", "normal", 2), q("went", "high", 1, { assumed: 0 })] },
  ];
};

test("what waits on you is at the top, and nowhere else", () => {
  const spaces = asking();
  const [tide, auth] = spaces;
  assert.deepEqual(asksIn(spaces).map((a) => a.task.id), ["high", "old", "new", "low"]);
  const all = rowsOf(spaces, { heads: true });
  assert.equal(ids(all), "asks high d old new low tide a b e auth went");
  assert.deepEqual(all.filter((r) => r.asks).map((r) => r.where), ["tide / Task a", undefined, "auth", "auth", "tide"]);
  assert.deepEqual(all.filter((r) => r.count !== undefined).map((r) => r.count), [4, 3, 1], "each task counts once");
  // A single space: its other tasks get a heading that can't be folded.
  const one = rowsOf([tide], { folded: new Set(["tide"]) });
  assert.equal(ids(one), "asks high d low tide a b e");
  assert.deepEqual(one.filter((r) => r.asks).map((r) => r.where), ["Task a", undefined, ""]);
  assert.deepEqual([one[4].name, one[4].only, one[4].kids], ["Tasks", true, 0]);
  assert.equal(nearest([], one, "tide"), "high", "nor selected");
  assert.equal(ids(rowsOf(spaces, { heads: true, folded: new Set(["asks", "a"]) })), "asks tide a e auth went");
  assert.equal(ids(rowsOf(spaces, { heads: true, query: "task d", folded: new Set(["asks"]) })), "asks high d old", "also found by what is under it");
  assert.equal(ids(rowsOf([tide], { query: "task b" })), "a b", "no question matches");
  // Nobody waits in a closed space.
  assert.equal(ids(rowsOf(spaces, { heads: true, closed: new Set(["tide"]) })), "asks old new tide a b high d low e auth went");
  // Alone under a task, it leaves nothing to unfold there.
  assert.equal(rowsOf([{ ...auth, tasks: [task("p", [auth.tasks[0]])] }]).find((r) => r.id === "p").kids, 0);
});

test("nothing is moved among what waits on you, or past it unseen", () => {
  const spaces = asking();
  const rows = rowsOf(spaces, { heads: true }); // asks high d old new low tide a b e auth went
  const none = new Set();
  for (let i = 0; i < 6; i++) for (const part of [0.1, 0.5, 0.9]) assert.equal(landing(rows, i, part, 1, none), null);
  assert.deepEqual(landing(rows, 6, 0.1, 0, none), { mode: "line", space: "tide", parent: null, before: "a", depth: 0, after: 6 });
  // "low" is between a and e, where nobody sees it.
  const members = spaces;
  const move = (id, how, closed = none) => keyMove(spaces, members, closed, id, how)?.join(" ") ?? null;
  assert.equal(move("a", "down"), "move a --after e");
  assert.equal(move("e", "nest"), "move e --under a");
  assert.equal(move("e", "up", new Set(["tide"])), "move e --before low", "in a closed space it shows");
  assert.equal(moveArgs(spaces, "a", { space: "tide", parent: null, before: "e" }), null, "it is there already");
  assert.equal(nestDraft([{ id: "tide", tasks: [task("x"), spaces[0].tasks[1]] }], { space: "tide", parent: null, after: null }, "nest").parent, "x");
});

test("a text and its pictures", () => {
  const name = (n) => `${String(n).repeat(16)}-800x200.png`;
  const at = (n, label = "") => ({ file: name(n), label, width: 800, height: 200 });
  const drawn = (text) => pieces(text).map((p) => (p.file ? `<${p.file[0]}${p.label}>` : p));
  assert.deepEqual(pieces(`![One](${name(1)})`), [at(1, "One")]);
  assert.deepEqual(pictureOf(name(1), " One "), at(1, "One"));
  assert.deepEqual(drawn(`Before:\n![a](${name(1)})\nAfter:\n\n![](${name(2)}) ![c [d]](${name(3)})\n\nEnd\n`), ["Before:", "<1a>", "After:", "<2>", "<3c [d]>", "End"]);
  // Inside a list or a table it waits for the end of it.
  assert.deepEqual(drawn(`- Now ![it](${name(1)})\n- Then\n\nMore`), ["- Now it\n- Then", "<1it>", "More"]);
  // A name that isn't a copy's is text, and so is code.
  const text = "See ![x](https://x.y/a.png), ![y](../1111111111111111-8x8.png)\n\n```\n\n![z](" + name(1) + ")\n```";
  assert.deepEqual(drawn(text), [text]);
  for (const no of ["x.png", `a/${name(1)}`, `${name(1)}?`, "1111111111111111-8x8.svg", null]) assert.equal(pictureOf(no), null);
  assert.deepEqual(pieces(null), []);
  assert.deepEqual(fitted(at(1), 400, 420), { w: 400, h: 100 });
  assert.deepEqual(fitted(at(1), 2000, 420), { w: 800, h: 200 });
  assert.deepEqual(fitted({ width: 1000, height: 2000 }, 400, 420), { w: 210, h: 420 });
  assert.equal(firstLine(`![](${name(1)})\nText`), "Text");
  assert.equal(firstLine(`![Before](${name(1)})`), "Before");
  assert.equal(gist({ body: `![](${name(1)})` }), "Picture");
});

test("a movie is shown by its still", () => {
  const [movie, still] = [`${"a".repeat(16)}.mp4`, `${"b".repeat(16)}-390x844.jpg`];
  const one = { file: still, label: "Steps", width: 390, height: 844, movie };
  assert.deepEqual(pieces(`Look:\n\n![Steps](${movie}){still=${still}}\n\nEnd`), ["Look:", one, "End"]);
  assert.deepEqual(pieces(`- See ![Steps](${movie}){still=${still}} here`), ["- See Steps here", one]);
  assert.deepEqual(pictureOf(still, "Steps", movie), one);
  assert.equal(pictureOf(still, "Steps", "../x.mp4").movie, undefined);
  for (const no of [`![x](${movie})`, `![x](${movie}){still=x.png}`, `![x](a/${movie}){still=${still}}`]) assert.deepEqual(pieces(no), [no]);
  assert.equal(firstLine(`![Steps](${movie}){still=${still}}`), "Steps");
  assert.equal(gist({ body: `![](${movie}){still=${still}}` }), "Movie");
  const page = movie.replace("mp4", "page");
  assert.deepEqual(pieces(`![Menu](${page}){still=${still}}`), [{ ...one, label: "Menu", movie: page }]);
  assert.deepEqual([page, movie, null].map((m) => kindOf(pictureOf(still, "", m))), ["Page", "Movie", "Picture"]);
  assert.equal(pictureOf(still, "", page.replace("page", "html")).movie, undefined);
});

test("without a link, only what is asked for is taken apart", () => {
  const text = "In **bold** and `code`\n\n- one\n- two";
  assert.deepEqual(prose(text), [text]);
  const [first, list] = prose(text, true);
  assert.deepEqual(first[0].atoms.map((a) => a.runs.map((r) => [r.text, r.as])), [[["In", undefined]], [["bold", "bold"]], [["and", undefined]], [["code", "code"]]]);
  assert.deepEqual(list.map((l) => l.mark), ["•", "•"]);
  assert.deepEqual(prose("| a |\n|---|\n| 1 |", true), ["| a |\n|---|\n| 1 |"]);
});

test("what a note says stays as it was typed", () => {
  assert.equal(asTyped("One\ntwo\n\nthree\n```\na\nb\n```"), "One  \ntwo\n\nthree  \n```\na\nb\n```");
  for (const yes of ["a **b**", "`x`", "see https://x.y", "- a\n- b", "1. a", "# a", "a_b", "<b>"]) assert.ok(marked(yes), yes);
  for (const no of ["Simple: 12 letters, no more.", "#12 is fine - so is this", "2027 (or later)", "Two\nlines"]) assert.ok(!marked(no), no);
});

test("text that can be read on a color", () => {
  assert.equal(readable("#3766a8", "#000", "#ffffff"), "#ffffff");
  assert.equal(readable("#e9a23bff", "#fff", "#000000"), "#000000");
  assert.equal(fade("#abc", "26"), "#aabbcc26");
});

test("texts with links are drawn word by word", () => {
  assert.equal(firstLine("\n- See [the **page**](https://x.y) and [1]\nMore"), "See the page and [1]");
  const flat = (text) => prose(text).map((p) => (typeof p === "string" ? p : p.map((l) => `${l.mark ?? ""}${l.depth}:${l.atoms.map((a) => a.runs.map((r) => (r.url ? `<${r.text}>` : r.as ? `${r.as}(${r.text})` : r.text)).join("+") + (a.space ? " " : "")).join("|")}`)));
  assert.deepEqual(flat("See [it](https://x.y), **all** of `a b`."), [["0:See |<it>+, |bold(all) |of |code(a b)+."]]);
  assert.deepEqual(flat("- a\n  - <https://x.y/(z)>.\n2. b\n   https://x.y/c, d"), [["•0:a", "•1:<https://x.y/(z)>+.", "2.0:b |<https://x.y/c>+, |d"]]);
  assert.deepEqual(flat("# A\n[b](https://x.y)\n\nc"), ["# A", ["0:<b>"], "c"]);
  // Long words may be cut. A short link is in one piece.
  assert.deepEqual(flat(`[a link of four words](https://x.y) ${"w".repeat(40)} https://x.y/${"z".repeat(20)}/a-page`), [[`0:<a link of four words> |${"w".repeat(36)}|wwww |<https://x.y/${"z".repeat(20)}/a->|<page>`]]);
  // Nothing that would come out different, and nothing that isn't a link.
  for (const s of ["No links", "```\nhttps://x.y\n\nhttps://x.y\n```", "`https://x.y`", "> https://x.y", "| https://x.y |", "[a][1] https://x.y\n\n[1]: https://x.y", "- https://x.y\n\n  more", "    https://x.y", "**https://x.y**", "שלום https://x.y", "[a](file:///b) https://x.y", "a  \nhttps://x.y", "&amp; https://x.y"]) assert.deepEqual(prose(s), [s], s);
  assert.deepEqual(linksIn("[a](https://x.y) https://x.y http://z.w/!"), ["https://x.y", "http://z.w/"]);
  assert.deepEqual(["https://x.y/", "https://x.y/z/", "http://x.y"].map(address), ["x.y", "x.y/z/", "http://x.y"]);
  assert.equal(cut("abc def", 4), "abc…");
});

test("a text that is short enough is written below its title", () => {
  assert.equal(brief({ body: null }), "");
  assert.equal(brief({ body: "Why\n- one" }), "Why\n- one");
  assert.equal(brief({ body: "a\n".repeat(7) }), null);
  assert.equal(brief({ body: "long ".repeat(100) }), null);
  assert.equal(brief({ body: "![It](7a656ca2d7f3c278-800x290.png)" }), null);
  assert.equal(brief({ body: "Why", ask: { options: [] } }), null);
});

test("sending with Enter doesn't leave a line break behind", () => {
  assert.equal(unbroken("on\ne", 3, ["on\ne", "one"]), "one", "it was said to have changed");
  assert.equal(unbroken("on\ne", 3, ["one", "on"]), "one", "or not yet");
  assert.equal(unbroken("one", 2, ["one", "on"]), "one");
  assert.equal(unbroken("a\nb", 3, ["a\nb", "a\n"]), "a\nb", "one that was meant stays");
  // An editor indents the new line as the one above.
  assert.equal(unbroken("  - a\n  b", 8, ["  - ab", "  - a"]), "  - ab");
  assert.equal(unbroken("  - ab\n  ", 9, ["  - ab\n  ", "  - ab"]), "  - ab");
});

test("by status: closed spaces, and nothing to list", () => {
  const at = (n, more = {}) => ({ importance: "normal", created: n, changed: n, finished: null, ...more });
  const spaces = [
    { id: "gone", name: "gone", tasks: [task("g", [], at(9)), task("q", [], at(1, { ask: { options: [] }, assumed: null, answer: null }))] },
    { id: "here", name: "here", tasks: [task("a", [], at(1)), task("p", [], at(2, { ask: { options: [] }, assumed: null, answer: null }))] },
  ];
  const how = { heads: true, closed: new Set(["gone"]), space: "here" };
  assert.equal(ids(statusRows(spaces, how)), "asks p q by:todo a g add", "what is closed comes last");
  assert.equal(statusRows(spaces, how).find((r) => r.id === "g").gone, true);
  assert.equal(ids(statusRows(spaces, { ...how, space: null })), "asks p q by:todo a g");
  assert.equal(ids(statusRows(spaces, { ...how, folded: new Set(["asks", "by:todo"]) })), "asks by:todo");
  assert.deepEqual(statusRows([{ id: "here", name: "here", tasks: [] }], how), [], "the empty list says so itself");
  const over = [{ id: "here", name: "here", tasks: [task("x", [], at(1, { status: "done", finished: 5 }))] }];
  assert.deepEqual(statusRows(over, { ...how, hideDone: true }), []);
  assert.equal(ids(statusRows(over, how)), "by:todo add by:done x");
  assert.equal(ids(withDraft(statusRows(over, how), { space: "here", parent: null, after: null })), "by:todo draft by:done x");
  assert.equal(ids(withDraft(statusRows(over, { ...how, space: null }), { space: "here", parent: null, after: null })), "draft by:done x");
});

test("by status: what waits, landed, is parked or was dropped", () => {
  const at = (n, status, more = {}) => ({ importance: "normal", created: n, changed: n, finished: status === "done" || status === "dropped" ? n : null, status, ...more });
  const spaces = [{ id: "s", name: "s", tasks: [
    task("wait", [task("under", [], at(1, "todo"))], at(2, "waiting")),
    task("park", [task("later", [], at(3, "todo")), task("busy", [], at(4, "doing")), task("stuck", [], at(5, "waiting", { importance: "high" }))], at(6, "parked")),
    task("land", [task("tell", [], at(7, "todo"))], at(8, "landed")),
    task("top", [task("not", [], at(9, "dropped")), task("made", [], at(10, "done"))], at(11, "todo")),
    task("drop", [task("with", [], at(12, "dropped"))], at(13, "dropped")),
  ] }];
  // Nothing that waits is ever hidden, nor what is going on. What is to do under something parked is.
  assert.equal(ids(statusRows(spaces)), "asks stuck wait by:doing busy by:todo top tell under by:landed land by:parked park by:done drop made not");
  assert.match(ids(statusRows(spaces, { query: "later" })), /later/);
  assert.equal(ids(rowsOf(spaces, { hideDone: true })), "asks stuck wait under s park later busy land tell top");
  assert.deepEqual(progress(spaces[0].tasks[3]), { all: 2, finished: 2 });
  assert.equal(left(spaces), 9);
  assert.deepEqual(asksIn(spaces).map((a) => a.task.id), ["stuck", "wait"]);
  // A question comes before a task that is as important, however old that is.
  const q = task("q", [], at(20, "todo", { ask: { options: [] }, assumed: null, answer: null }));
  assert.deepEqual(asksIn([{ ...spaces[0], tasks: [...spaces[0].tasks, q] }]).map((a) => a.task.id), ["stuck", "q", "wait"]);
  // Every status has a group, and a group gives the status back.
  for (const status of Object.keys(STATUSES)) assert.equal(INTO[groupOf(at(1, status))], status === "dropped" ? "done" : status);
  assert.deepEqual(["Park “A”", "Drop “A”", "Landed: “A”", "Waiting on you: “A”"].map(past), ["Parked “A”", "Dropped “A”", "Landed: “A”", "Waiting on you: “A”"]);
});

test("what is new, this project's first and the latest first", () => {
  const spaces = book();
  const mark = (id, at) => { find(spaces, id).task.new = { by: "auth/builder", at }; };
  mark("f", 1);
  mark("d", 2);
  mark("e", 3);
  find(spaces, "g").task.new = null;
  const far = spaces.find((s) => s.id === "other");
  far.tasks.push(task("far", [], { new: { by: "other/builder", at: 9 } }));
  assert.deepEqual(newTasks(spaces, "auth").map((n) => n.id), ["e", "d", "f", "far"]);
  assert.deepEqual(newTasks(spaces, "other").map((n) => n.id), ["far", "e", "d", "f"]);
  // One that was just looked at is still among them.
  const seen = { id: "g", by: "auth/builder", at: 5 };
  assert.deepEqual(newTasks(spaces, "auth", seen).map((n) => n.id), ["g", "e", "d", "f", "far"]);
});

test("what isn't listed puts a ring on the nearest row above it", () => {
  const [auth, tide, docs] = book();
  const spaces = [tide, auth, docs];
  const rings = (rows, ids, how) => [...ringed(rows, spaces, new Set(ids), how)].join(" ");
  const rows = (how) => rowsOf(spaces, { heads: true, ...how });
  // All on screen, so nothing but dots.
  assert.equal(rings(rows(), ["a", "d", "f"]), "");
  assert.equal(rings(rows({ folded: new Set(["a"]) }), ["d"]), "a");
  assert.equal(rings(rows({ folded: new Set(["c"]) }), ["d", "c"]), "c");
  assert.equal(rings(rows({ folded: new Set(["tide"]) }), ["d", "e"]), "tide");
  // Under a filter too. What leads to a match is listed.
  assert.equal(rings(rows({ query: "task b" }), ["d", "e"]), "a tide");
  // In a space that isn't on screen there is nothing to put it on.
  assert.equal(rings(rowsOf([tide]), ["f"]), "");
  // By status, the heading of its group, folded or not.
  find(spaces, "d").task.status = "done";
  const flat = (how) => statusRows(spaces, how);
  assert.equal(rings(flat({ folded: new Set(["by:todo"]) }), ["b", "d"], { flat: true }), "by:todo");
  assert.equal(rings(flat({ folded: new Set(["by:done"]) }), ["b", "d"], { flat: true }), "by:done");
  // A question is listed with what waits on you, wherever it is kept.
  Object.assign(find(spaces, "d").task, { status: "todo", ask: { options: [] }, assumed: null, answer: null });
  assert.equal(rings(rows({ folded: new Set(["asks"]) }), ["d"]), "asks");
});

// Where `{` or `}` goes from each of these rows.
const jumps = (rows, by, from) => from.map((id) => nextGroup(rows, id, by)?.id ?? null);

test("{ and } go from group to group, and back to the top of this one first", () => {
  const rows = rowsOf(project(book(), "tide"), { heads: true });
  assert.equal(ids(rows), "tide a b c d e auth f g docs");
  assert.deepEqual(jumps(rows, 1, ["tide", "a", "d", "e", "auth", "g", "docs"]), ["f", "f", "f", "f", "docs", "docs", null], "an empty one is reached at its heading, and at the end it stays");
  assert.deepEqual(jumps(rows, -1, ["d", "a", "tide", "auth", "f", "g", "docs"]), ["a", null, null, "a", "a", "f", "f"]);
  assert.deepEqual([nextGroup(rows, "g", -1).head, nextGroup(rows, "d", -1).head], ["auth", "tide"], "the heading to keep in sight");
  assert.deepEqual([...jumps(rows, 1, [null]), ...jumps(rows, -1, ["gone"])], ["a", "a"], "with nothing selected, to the first");
  const folded = rowsOf(project(book(), "tide"), { heads: true, folded: new Set(["auth"]) });
  assert.deepEqual([...jumps(folded, 1, ["b"]), ...jumps(folded, -1, ["docs", "auth"])], ["auth", "auth", "a"]);
});

test("{ and } without headings, or with one that only says so", () => {
  const space = (...tasks) => [{ id: "tide", name: "tide", parent: null, tasks }];
  const flat = rowsOf(space(task("a"), task("b"), task("c")), {});
  assert.deepEqual([...jumps(flat, -1, ["c", "a"]), ...jumps(flat, 1, ["a"])], ["a", null, null], "all of it is above the first heading");
  const waiting = () => task("w", [], { status: "waiting" });
  const asked = rowsOf(space(task("a"), task("b"), waiting()), {});
  assert.deepEqual([...jumps(asked, 1, ["w"]), ...jumps(asked, -1, ["b", "a"])], ["a", "a", "w"]);
  assert.deepEqual(jumps(rowsOf(space(waiting()), {}), 1, ["w"]), [null], "a heading that can't be selected, with nothing under it");
});

test("{ and } in the list by status and in the plan", () => {
  const tasks = [task("x", [], { status: "doing" }), task("y"), task("y2"), task("z", [], { status: "done" })];
  const by = (more) => statusRows([{ id: "tide", name: "tide", parent: null, tasks }], { sort: "created", space: "tide", ...more });
  const rows = by({});
  assert.equal(ids(rows), "by:doing x by:todo y y2 add by:done z");
  assert.deepEqual([...jumps(rows, 1, ["x", "y2"]), ...jumps(rows, -1, ["z", "y2", "y"])], ["y", "z", "y", "y", "x"]);
  const shut = by({ folded: new Set(["by:todo"]) });
  assert.deepEqual([...jumps(shut, 1, ["x"]), ...jumps(shut, -1, ["z"])], ["by:todo", "by:todo"]);
  const listed = planRows(plan(), "t", { all: true });
  const row = (key) => planId("t", key);
  assert.deepEqual([...jumps(listed, 1, [row("S1.2")]), ...jumps(listed, -1, [row("old"), row("S1.3")])], [row("old"), row("S1.1"), row("S1.1")]);
});

test("a time in a few letters", () => {
  const m = 60_000;
  assert.deepEqual([0, 5 * m, 125 * m, 2880 * m, 60 * 1440 * m, 800 * 1440 * m].map((d) => age(1e12 - d, 1e12)), ["now", "5m", "2h", "2d", "1mo", "2y"]);
});

test("a task in a chat is a tag", () => {
  assert.equal(mentioned("k3f", "Rotate tokens"), '<herdbook task="k3f">Rotate tokens</herdbook>');
  // Herdr puts single quotes around it, and refuses control characters.
  assert.equal(mentioned("k3f", "Don't\tleak a <b> or 1 < 2"), '<herdbook task="k3f">Don’t leak a <b> or 1 < 2</herdbook>');
  assert.equal(mentioned("k3f", "End </herdbook> < / Herdbook>"), '<herdbook task="k3f">End ‹/herdbook> ‹ / Herdbook></herdbook>');
});

test("who it was, on a page about a space", () => {
  assert.deepEqual(["auth/builder", "auth-2/builder", "docs/builder", "you", "auth"].map((who) => local(who, "auth")), ["builder", "auth-2/builder", "docs/builder", "you", "auth"]);
});

test("the spaces of all projects come in Herdr's order, whatever they look like", () => {
  let seed = 7;
  const any = (n) => (seed = (seed * 16807) % 2147483647) % n;
  // Slow, but plainly right: each space with its whole project, unless it was there before.
  const slowly = (spaces, order) => {
    const at = (s) => (order.includes(s.herdr) ? order.indexOf(s.herdr) : order.length);
    const top = (s, seen = []) => { const up = spaces.find((x) => x.id === s.parent); return up && !seen.includes(up) ? top(up, [...seen, up]) : s; };
    const out = [];
    const put = (s) => { if (out.includes(s)) return; out.push(s); spaces.filter((x) => x.parent === s.id).sort((a, b) => at(a) - at(b)).forEach(put); };
    [...spaces].sort((a, b) => at(a) - at(b)).forEach((s) => put(top(s)));
    return out;
  };
  for (let round = 0; round < 200; round++) {
    const n = 1 + any(12);
    // Each is under one that came before it, or under none, or under one that is gone.
    const spaces = Array.from({ length: n }, (_, i) => ({ id: `p${i}`, parent: i && any(3) ? `p${any(i)}` : any(5) ? null : "gone", herdr: any(4) ? `s${i}` : null }));
    const order = spaces.map((s) => s.herdr).filter((id) => id && any(5)).sort(() => any(3) - 1);
    const mixed = [...spaces].sort(() => any(3) - 1);
    assert.deepEqual(projects(mixed, order).map((s) => s.id), slowly(mixed, order).map((s) => s.id));
  }
  // Two that are under each other: Herdr has none, but this must come to an end.
  assert.equal(projects([{ id: "a", parent: "b" }, { id: "b", parent: "a" }]).length, 2);
});

test("what is dropped finds its place in a text", () => {
  const put = (text, ...items) => {
    const at = text.search(/[|]/);
    const to = placed(text.replace("|", ""), { start: at, end: at }, items);
    return `${to.text.slice(0, to.at)}|${to.text.slice(to.at)}`;
  };
  // A picture has a line of its own, or it wouldn't show right there.
  assert.equal(put("|", "![a](b)"), "![a](b)\n|");
  assert.equal(put("One|", "![a](b)"), "One\n![a](b)\n|");
  assert.equal(put("One\n|\nTwo", "![a](b)"), "One\n![a](b)|\nTwo");
  assert.equal(put("One| two", "![a](b)"), "One\n![a](b)\n| two");
  // A link is a part of the sentence.
  assert.equal(put("See|", "[a](b)"), "See [a](b)|");
  assert.equal(put("See |, please", "[a](b)"), "See [a](b)|, please");
  assert.equal(put("(|)", "[a](b)"), "([a](b)|)");
  assert.equal(put("|now", "[a](b)"), "[a](b) |now");
  assert.equal(put("One|", "[a](b)", "[c](d)"), "One\n[a](b)\n[c](d)\n|");
  assert.deepEqual(placed("One two three", { start: 4, end: 7 }, ["[a](b)"]), { text: "One [a](b) three", at: 10 }, "what is selected is replaced");
});

test("links to files", () => {
  const file = "0123456789abcdef_notes.pdf";
  assert.ok(isFile(file));
  for (const no of ["notes.pdf", `../${file}`, `${file}/x`, `${file} x`, "0123456789abcdef-8x4.png", "0123456789abcdef.mp4", "https://example.com"]) assert.ok(!isFile(no), no);
  const run = (text) => prose(text)[0][0].atoms.flatMap((a) => a.runs).filter((r) => r.file);
  assert.deepEqual(run(`See [My notes.pdf](${file}), and tell me.`), [{ text: "My notes.pdf", name: "My notes.pdf", file }]);
  assert.deepEqual(linksIn(`[a](${file}) and https://example.com`), ["https://example.com"], "nobody asks what is known about a file");
  assert.equal(typeof prose("See [notes](notes.pdf)")[0], "string", "only a copy is one");
  assert.deepEqual(run(`\`[a](${file})\` and [b](${file})`).map((r) => r.text), ["b"], "not in code");
  // A long name stays in one piece, with its beginning and its end.
  const [{ text, name }] = run(`[${"A long name of something ".repeat(4)}final.pdf](${file})`);
  assert.equal(text, "A long name of somethin…ng final.pdf");
  assert.ok(name.length > 100);
  // A file whose kind looks like a movie's or a picture's is none.
  for (const kind of ["mp4", "page", "png", "jpg"]) {
    const text = `![x](0123456789abcdef_a.${kind})`;
    assert.deepEqual(pieces(text), [text]);
    assert.equal(pictureOf(`0123456789abcdef_a.${kind}`), null);
  }
  assert.equal(gist({ body: `[My notes.pdf](${file}) say why` }), "My notes.pdf say why");
  assert.equal(gist({ answer: { choice: null, text: "![](0123456789abcdef-8x4.png)" } }), "→ Picture");
});

test("a task that is dragged is no file", () => {
  assert.ok(isMention(mentioned("k3f", "It's a <herdbook> task")));
  assert.ok(isMention(`/${mentioned("k3f", "x")}`));
  assert.ok(isMention("/home/me/memory/herdbook/tasks/k3f-rotate-tokens.md"));
  assert.ok(!isMention("/home/me/notes.md"));
  assert.ok(!isMention("/home/me/herdbook/0123456789abcdef_tasks.md"));
});

test("what names a copy is one piece while somebody writes", () => {
  const [shot, page, log] = ["![The menu](1111111111111111-80x40.png)", "![](2222222222222222.page){still=3333333333333333-80x40.png}", "[a log.txt](4444444444444444_a-log.txt)"];
  const text = `See ${shot} and ${log}.\n${page}\n${shot}`;
  const { text: same, tokens } = chipped(text);
  assert.equal(same, text);
  // Also the second of two that are the same.
  assert.deepEqual(tokens.map(({ range, token }) => [text.slice(range.start, range.end), token.text, token.label]), [[shot, shot, "The menu"], [log, log, "a log.txt"], [page, page, "Page"], [shot, shot, "The menu"]]);
  assert.ok(tokens.every(({ range }, i) => !i || range.start >= tokens[i - 1].range.end));
  assert.equal(new Set(tokens.map((t) => t.token.id)).size, 4);
  assert.equal(chipped("[Everything we agreed on in spring, final version.pdf](4444444444444444_E.pdf)").tokens[0].token.label, "Everything we agreed on…version.pdf", "a long name doesn't take a line of its own");
  // Anything else stays the words that it is.
  for (const plain of ["", "Only words", "[a page](https://docs.example)", "[a file](/etc/passwd)", "![far](https://docs.example/a.png)"]) assert.equal(chipped(plain), plain);
});

test("the index says of each task what looking for it says", () => {
  const task = (id, ...kids) => ({ id, kids });
  const spaces = [{ id: "a", tasks: [task("1", task("2"), task("3", task("4"))), task("5")] }, { id: "b", tasks: [] }, { id: "c", tasks: [task("6", task("7"))] }];
  const all = byId(spaces);
  assert.equal(all.size, 7);
  for (const id of ["1", "2", "3", "4", "5", "6", "7"]) {
    const { home, ...found } = all.get(id);
    assert.deepEqual(found, find(spaces, id));
    assert.equal(home.id, found.space);
  }
  assert.equal(all.get("8"), undefined);
});

test("labels are one whatever their case, the most used first", () => {
  assert.ok(hasLabel(["Docs"], "docs") && !hasLabel(["docs"], "doc"));
  assert.deepEqual(allLabels(["docs", "CI"], ["ci", "api"]), ["docs", "CI", "api"]);
  assert.deepEqual(byUse([["docs", "ci"], ["Docs"], ["ci"], ["docs"]], ["rows only", "CI"]), ["docs", "ci", "rows only"]);
});

test("the labels menu finds, and offers to make only what isn't there", () => {
  const known = ["Docs", "needs review"];
  assert.deepEqual(labelChoices(known, ""), { found: known, make: null });
  assert.deepEqual(labelChoices(known, " DOCS "), { found: ["Docs"], make: null });
  assert.deepEqual(labelChoices(known, "doc"), { found: ["Docs"], make: "doc" });
  assert.deepEqual(labelChoices(known, " needs   review\n"), { found: ["needs review"], make: null });
  assert.deepEqual(labelChoices(known, "ui"), { found: [], make: "ui" });
});

test("as many labels as there is room for, and a count", () => {
  const shown = (room) => fitLabels(["docs", "server", "ui"], room).shown.join(" ");
  assert.equal(shown(500), "docs server ui");
  assert.equal(shown(120), "docs server");
  assert.equal(shown(90), "docs");
  assert.equal(shown(0), "docs", "one is always there");
  assert.deepEqual(fitLabels(["a long label that is cut at its end"], 100).rest, []);
  assert.deepEqual(fitLabels(["docs", "server", "ui"], 90).rest, ["server", "ui"]);
});

test("the filter finds labels, and # is a label by its whole name", () => {
  const spaces = [{ id: "auth", name: "auth", parent: null, tasks: [
    task("a", [], { labels: ["docs", "needs review"] }),
    task("b", [], { labels: ["api docs"] }),
    task("c"),
    task("d", [], { plan: "S1.2" }),
  ] }];
  const found = (query, how = {}) => ids(rowsOf(spaces, { query, lift: false, ...how }));
  assert.equal(found("docs"), "a b", "any part of one");
  assert.equal(found("#docs"), "a", "the one of that name");
  assert.equal(found("#Needs   Review"), "a");
  assert.equal(found("#needs"), "", "not a part of one");
  assert.equal(found("task review"), "a", "with words of the title");
  const labels = (t) => (t.id === "d" ? ["docs"] : t.labels ?? []);
  assert.equal(found("#docs", { labels }), "a d", "what its plan row has");
  assert.equal(ids(statusRows(spaces, { query: "#docs", labels })), "by:todo a d");
});

test("what waits for another task is in a group of its own, after what is to do", () => {
  const spaces = [{ id: "s", name: "s", tasks: [task("a", [], { blocked_by: ["b"] }), task("b"), task("c", [], { status: "doing", blocked_by: ["b"] }), task("d", [], { status: "waiting", blocked_by: ["b"] }), task("e", [], { status: "parked", blocked_by: ["b"] })] }];
  assert.deepEqual(statusRows(spaces).map((r) => r.name ?? r.id), ["Waiting on you", "d", "In progress", "c", "To do", "b", "Waiting on another task", "a", "Parked", "e"]);
  assert.equal(groupOf(spaces[0].tasks[0]), "by:blocked");
});

test("who can start after a change, and nobody who couldn't before", () => {
  const was = [{ tasks: ["a", "b", "c"].map((id) => task(id, [], { blocked_by: ["x"] })) }];
  const now = [{ tasks: [task("a"), task("b", [], { status: "done" }), task("c", [], { blocked_by: ["x"] }), task("new")] }];
  assert.equal(canStart(was, now), "“Task a” can start");
  assert.equal(canStart(now, was), null);
  assert.equal(canStart(was, [{ tasks: [task("a"), task("b")] }]), "“Task a” and “Task b” can start");
  assert.equal(canStart(was, [{ tasks: [task("a"), task("b"), task("c")] }]), "3 tasks can start");
});

test("what a task could wait for: not itself, its family or a circle, those nearby first", () => {
  const spaces = [
    { id: "here", tasks: [task("whole", [task("part", [task("step")]), task("other")]), task("a", [], { waits_for: ["b"] }), task("b", [], { waits_for: ["c"] }), task("c", [], { waits_for: ["whole"] }), task("done", [], { status: "done" })] },
    { id: "far", tasks: [task("far")] },
    { id: "beside", tasks: [task("beside", [], { ask: { num: 12 } })] },
  ];
  const all = byId(spaces);
  const could = (id) => couldWait(all, id, new Set(["here", "beside"]));
  const ids = (id) => could(id).map((x) => x.task.id);
  assert.deepEqual(ids("c"), ["whole", "part", "step", "other", "beside", "far"]);
  assert.deepEqual(ids("whole"), ["beside", "far"], "a, b and c wait for it already, through each other");
  assert.deepEqual(ids("step"), ["other", "beside", "far"], "c waits for the whole, which has the step in it");
  assert.deepEqual(ids("a"), ["whole", "b", "c", "part", "step", "other", "beside", "far"]);
  assert.deepEqual(taskChoices(could("a"), "task st").map((x) => x.task.id), ["step"]);
  assert.deepEqual(taskChoices(could("a"), "#12").map((x) => x.task.id), ["beside"]);
  assert.deepEqual(taskChoices(could("a"), "^whole").map((x) => x.task.id), ["whole"]);
});

test("a preview of a text names every task that goes, and counts the rest", () => {
  const said = (changes, more = {}) => previewOf({ summary: "s", changes, notes: [], errors: [], hidden: 0, stamp: "x", ...more });
  const many = (kind, n) => Array.from({ length: n }, (_, i) => ({ kind, what: `T${i}.` }));
  assert.deepEqual(said([{ kind: "removed", what: "A" }, { kind: "added", what: "B" }, { kind: "renamed", what: "“C” becomes “D”" }, { kind: "finished", what: "E" }]).lines, ["+ B", "~ “C” becomes “D”", "finished: E"]);
  assert.deepEqual(said(many("removed", 2)).gone, ["− T0.", "− T1."]);
  const all = said(many("removed", 300)).gone;
  assert.equal(all.length, 1, "in one paragraph, which costs little to draw");
  for (let i = 0; i < 300; i++) assert.ok(all[0].includes(`T${i}.`));
  assert.deepEqual(said(many("added", 300)).lines.slice(5), ["+ T5.", "and 294 more"]);
  assert.equal(said([], { notes: many("note", 300).map((n) => n.what) }).notes.length, 1);
  assert.deepEqual(said([], { errors: [{ line: 3, why: "no" }, { line: 0, why: "empty" }] }).errors, ["Line 3: no", "empty"]);
  assert.match(said([], { hidden: 1 }).hidden, /^1 finished task is hidden.*It stays/);
  assert.match(said([], { hidden: 2 }).hidden, /^2 finished tasks are hidden.*They stay/);
  assert.equal(said([], { hidden: 2, errors: [{ line: 1, why: "no" }] }).hidden, null);
});

test("the cursor of a text goes after the title of the selected task", () => {
  const text = "- [ ] A  ^abc\n  - [ ] B with ^abc in it  ^def\n";
  assert.equal(text.slice(0, titleEnd(text, "abc")), "- [ ] A");
  assert.equal(text.slice(0, titleEnd(text, "def")), "- [ ] A  ^abc\n  - [ ] B with ^abc in it");
  assert.equal(titleEnd(text, null), text.length);
  assert.equal(titleEnd(text, "new-1"), text.length);
});

test("the rows a text takes in an editor", () => {
  assert.equal(rowsIn("", 10, 99), 1);
  assert.equal(rowsIn("a\nb\n", 10, 99), 3, "also the empty one at the end");
  assert.equal(rowsIn("x".repeat(25), 10, 99), 3, "a long word is cut");
  assert.equal(rowsIn("aaaa bbbb cccc", 10, 99), 2, "a word that doesn't fit starts the next");
  assert.equal(rowsIn("aaaaaa bbbbbb cccccc", 10, 99), 3);
  assert.equal(rowsIn("\t\t\ta", 10, 99), 2, "a tab takes room");
  assert.equal(rowsIn("中".repeat(12), 10, 99), 3, "and so do wide letters");
  assert.equal(rowsIn("a\n".repeat(500), 10, 7), 7, "no more than asked for");
  // However long it is, only what fills those rows is read.
  const long = "word ".repeat(2_000_000);
  const from = performance.now();
  assert.equal(rowsIn(long, 40, 20), 20);
  assert.ok(performance.now() - from < 50);
});

// The command goes by the same cases, see src/herdr.rs.
test("an agent is called by its pane, its tab or its app", () => {
  for (const c of JSON.parse(readFileSync(new URL("./names.json", import.meta.url), "utf8"))) {
    assert.equal(agentName({ space_name: c.space, pane_name: c.pane, tab_name: c.tab, app: c.app }), c.name, c.why);
  }
});

test("a space is told from its agent, whatever slashes their names hold", () => {
  for (const [who, space, agent] of [
    ["auth/builder", "auth", "builder"],
    ["auth/sign-in / tests", "auth", "sign-in / tests"],
    ["tide / web/sign-in / tests", "tide / web", "sign-in / tests"],
    ["auth/feat/login", "auth", "feat/login"],
  ]) assert.deepEqual([spaceIn(who), short(who), local(who, space)], [space, agent, agent]);
  assert.deepEqual([short("you"), short("reviewer"), spaceIn("reviewer")], ["You", "reviewer", "reviewer"]);
  assert.equal(initial("tide / web/sign-in / tests"), "S");
});

test("a text with checks comes in parts", () => {
  const check = (line, end, text, more = {}) => ({ line, end, depth: 0, inside: 2, done: false, text, ...more });
  assert.deepEqual(portions("- a\n- b", undefined), [{ text: "- a\n- b" }]);
  const shot = `![The page](${"1".repeat(16)}-10x10.png)`;
  const body = `Try it.\n\n## Phone\n\n- [ ] One\n  more\n\n      code\n  - [ ] Two ${shot}\n\n  goes on\n    - deep\n\nText\n\n    code\n\n### None\nEnd\n\n`;
  const checks = [check(4, 8, "One", { head: 2 }), check(8, 9, `Two ${shot}`, { depth: 1, inside: 4, head: 2 })];
  assert.deepEqual(portions(body, checks), [
    { text: "Try it." },
    { text: "## Phone", head: true, checks },
    { check: checks[0], n: 0, says: "One", text: "more\n\n    code" },
    { check: checks[1], n: 1, says: "Two", text: shot },
    { text: "goes on\n  - deep\n\nText\n\n    code\n\n### None\nEnd" },
  ]);
  const only = check(0, 1, shot);
  assert.deepEqual(portions(`- [ ] ${shot}`, [only]), [{ check: only, n: 0, says: "The page", text: shot }]);
  assert.equal(gist({ body: "- [ ] One\n- [x] Two" }), "One");

  // What somebody noted stays where it is in the text.
  const [you, them] = [{ by: "you", text: "Odd", line: 2, end: 3 }, { by: "a/b", text: "Fixed", line: 5, end: 6 }];
  const noted = check(0, 8, "One", { notes: [you, them] });
  assert.deepEqual(portions("- [ ] One\n  more\n  > **You:** Odd\n  then\n\n  > **a/b:** Fixed\n\n  so", [noted]), [
    { check: noted, n: 0, says: "One", text: "more", more: [{ note: you, text: "then" }, { note: them, text: "so" }] },
  ]);
});

test("a theme is dark if its background is", () => {
  assert.deepEqual(["#000", "#000000", "#1e1e2e", "#221b14ff", "#ffffff", "#fff9e9", "#c0c0c0"].map(isDark), [true, true, true, true, false, false, false]);
});

test("a check is found again by what it says", () => {
  const checks = ["One", "Two", "Two", "Three"].map((text) => ({ text }));
  assert.deepEqual([checkAt(checks, 0, "Three"), checkAt(checks, 2, "Two"), checkAt(checks, 0, "Two"), checkAt(checks, 0, "Four"), checkAt(undefined, 0, "One")], [3, 2, -1, -1, -1]);
});
