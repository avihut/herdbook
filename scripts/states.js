// The panel's states, with made-up tasks. For scripts/check.js.
import { planFrom, planId } from "./lib.js";

const MIN = 60_000;
const now = Date.now();
let n = 0;
const task = (title, kids = [], more = {}) => ({
  id: `t${++n}`, title, body: null, status: "todo", assignee: null, importance: "normal",
  created: now - 90 * MIN, created_by: "you", changed: now - 5 * MIN, finished: null, finished_by: null, kids, ...more,
});
const long = task("Keep the old token valid for 30 seconds, so two requests that refresh at the same moment both work", [task("Pick a name for the setting", [], { importance: "low" }), task("Cap it at five minutes")], { status: "doing", assignee: "auth/builder", importance: "high" });
const decision = task("Choose what people see when their session ends", [], { assignee: "you", body: "## The options\n\n1. A dialog over the page\n2. The **sign-in page**, and back afterwards\n\n```sh\nherdbook done t1\n```" });
const first = task("Replace session cookies with tokens", [task("Issue tokens on sign-in", [], { status: "done", finished: now - 30 * MIN, finished_by: "auth/builder" }), task("Rotate tokens on refresh", [long, task("Log every rejected rotation")]), task("Drop the cookie middleware")]);
const book = [
  { id: "tide", name: "tidewater", parent: null, herdr: "s1", tasks: [task("Reply to the storage vendor"), task("Write the migration guide")] },
  { id: "auth", name: "auth-rewrite", parent: "tide", herdr: "s2", tasks: [first, decision, task("Rate-limit the sign-in route")] },
  { id: "docs", name: "docs", parent: "tide", herdr: "s3", tasks: [] },
  { id: "gone", name: "flaky-tests", parent: "tide", herdr: "s9", tasks: [task("Stop sharing the temp folder")] },
  { id: "img", name: "image-pipeline", parent: null, herdr: "s4", tasks: [task("Keep the colour profile when resizing")] },
];
// The plan of the project "tidewater", as `herdbook plan` prints it.
const row = (key, title, more = {}) => ({ key, title, done: false, ...more });
const plan = planFrom({ id: "v1", file: "docs/plan.md", branch: "main", groups: [
  { key: "#sign-in", title: "Phase 1: sign-in that people can trust", above: ["Version 2"], rows: [
    row("S1.1", "Issue tokens on sign-in", { id: "S1.1", labels: ["P1", "server"], done: true, gist: "They last an hour" }),
    row("S1.2", "Rotate tokens on refresh, and keep the old one valid for a moment so two requests at once both work", { id: "S1.2", labels: ["P1", "server"], gist: "The server already knows both", kids: [row("format", "Pick a format", { done: true }), row("log", "Log the refused ones")] }),
    row("S1.3", "Drop the cookie middleware", { id: "S1.3", needs: ["S1.2"], gist: "Nothing else reads it" }),
    row("page", "The settings page still says “cookie”", { labels: ["P3", "docs"] }),
  ] },
  { key: "#sync", title: "Phase 2: sync", rows: [row("S2.1", "Split the queue into pieces", { id: "S2.1", needs: ["S1.2", "S1.3"], labels: ["message-queue", "reliability", "P1"], gist: "A few hundred changes each, in any order" })] },
  { key: "#later", title: "Later", rows: [row("menu", "Rename the menu", { done: true })] },
] });
const wholePlan = { ...plan, at: 0, from: [], folders: "" };
const long900 = planFrom({ id: "v2", file: "docs/plan.md", branch: "main", groups: [{ key: "#a", title: "One long phase", rows: Array.from({ length: 900 }, (_, i) => row(`S3.${i}`, `Row number ${i} of a very long plan, with a title that takes two lines`, { id: `S3.${i}`, labels: ["P2"], gist: "And some more about it" })) }] });
const fromPlan = task("Rotate tokens on refresh", [], { plan: "S1.2", status: "doing" });
const withTask = book.map((s) => (s.id === "auth" ? { ...s, tasks: [fromPlan, ...s.tasks, task("Gone from the plan", [], { plan: "S7.7" })] } : s));
const atPlan = (view, more = {}) => {
  view.spaces = withTask;
  view.plans.set("tide", wholePlan);
  Object.assign(view.place, { scope: "plan", task: planId("tide", "S1.2") }, more);
};

const many = Array.from({ length: 300 }, (_, i) => task(`Task number ${i + 1}`));
export const live = {
  spaces: [["s1", "tidewater"], ["s2", "auth-rewrite", true], ["s3", "docs"], ["s4", "image-pipeline"]].map(([id, name, active = false]) => ({ id, name, machine: null, active, tabs: [] })),
  machines: [{ name: null, layout: "ready" }],
  agents: [{ space: "s2", space_name: "auth-rewrite", pane_name: "builder", app: "codex" }, { space: "s4", space_name: "image-pipeline", pane_name: null, app: "claude-code" }],
  shared: { "space.colors": { s1: "ansi4", s2: "ansi3", s4: "#8b7cf6" }, "space-hierarchy": { "": { parents: { s2: "s1", s3: "s1" } } } },
};

// Every state starts from here.
export function set(view, name) {
  Object.assign(view, {
    spaces: book, error: null, synced: "", stale: false, active: "s2", busy: 0, slow: false, acting: new Set(), streak: { n: 0, at: 0 },
    edit: null, menu: null, drag: null, note: null, finding: false, hideDone: false, folded: new Set(), trail: { past: [], future: [] },
    place: { space: "auth", scope: "space", task: first.id, open: null },
    planDone: false, aside: null, want: "space", plans: new Map([["tide", { id: null, groups: null }]]), texts: new Map(),
    kept: {}, read() {}, checkPlans() {}, // nothing is read while these are drawn
  });
  view.query.set_value("");
  states[name](view);
}

const dragging = (view, to) => {
  view.place.scope = "project";
  view.drag = { id: long.id, on: true, moving: new Set([long.id, ...long.kids.map((k) => k.id)]), at: { x: 80, y: 120, width: 360, height: 500 }, over: null, to: to(view.rows()) };
};
export const states = {
  loading: (v) => { v.spaces = null; },
  "loading a new space": (v) => { v.place.space = null; },
  "no command": (v) => { v.spaces = null; v.error = Object.assign(new Error("not found"), { missing: true }); },
  broken: (v) => { v.spaces = null; v.error = new Error("the list was made by a newer herdbook"); },
  "one space": (v) => { v.trail.past = [{}]; },
  "whole project": (v) => { v.place.scope = "project"; },
  "all spaces": (v) => { v.place.scope = "all"; v.folded = new Set(["auth"]); },
  "a long list": (v) => { v.spaces = book.map((s) => (s.id === "auth" ? { ...s, tasks: many } : s)); v.place.task = v.target = many[200].id; },
  "empty space": (v) => { v.place.space = "docs"; },
  "closed space": (v) => { v.place.space = "gone"; },
  "all done": (v) => { v.place.space = "docs"; v.spaces = book.map((s) => (s.id === "docs" ? { ...s, tasks: [{ ...first, status: "done", kids: [] }] } : s)); v.hideDone = true; },
  filtering: (v) => { v.finding = true; v.query.set_value("token"); },
  "nothing found": (v) => { v.finding = true; v.query.set_value("zebra"); },
  "a new task": (v) => { v.edit = { draft: { space: "auth", parent: first.id, after: null } }; },
  "saving a new task": (v) => { v.edit = { draft: { space: "auth", parent: null, after: decision.id } }; v.slow = true; v.acting = new Set([decision.id]); },
  "editing a title": (v) => { v.place.task = long.id; v.edit = { id: long.id }; v.field.set_value(long.title); },
  "finishing, slowly": (v) => { v.slow = true; v.acting = new Set([long.id]); },
  "a line to drop on": (v) => dragging(v, (rows) => ({ mode: "line", space: "auth", parent: first.id, before: null, depth: 1, after: rows.findIndex((r) => r.id === decision.id) - 1 })),
  "a task to drop into": (v) => dragging(v, (rows) => ({ mode: "into", space: "auth", parent: decision.id, before: null, row: rows.findIndex((r) => r.id === decision.id) })),
  "a message": (v) => { v.note = { text: "Finished “Rotate tokens on refresh”", undo: true }; v.streak = { n: 5, at: now }; },
  "an error": (v) => { v.note = { text: "no task xyz", bad: true }; },
  assigning: (v) => v.assign(decision.id),
  "moving to a space": (v) => v.moveTo(decision.id),
  "a task's menu": (v) => v.actions(long.id),
  keys: (v) => v.commands({})["?"](),
  "reading a text": (v) => { v.place.open = decision.id; },
  "reading the plan": (v) => { atPlan(v); v.plans.set("tide", { reading: true }); },
  "the plan": (v) => atPlan(v),
  "the plan, finished rows too": (v) => { atPlan(v); v.planDone = true; },
  "a plan of 900 rows": (v) => { atPlan(v); v.plans.set("tide", { ...wholePlan, ...long900 }); v.place.task = v.target = planId("tide", "S3.700"); },
  "the plan in a narrow panel": (v) => { atPlan(v); v.width = 280; },
  "the plan, all finished": (v) => { atPlan(v); v.plans.set("tide", { ...wholePlan, groups: [plan.groups[2]] }); },
  "filtering the plan": (v) => { atPlan(v); v.finding = true; v.query.set_value("tokens"); },
  "no row found": (v) => { atPlan(v); v.finding = true; v.query.set_value("zebra"); },
  "making a row a task": (v) => { atPlan(v, { task: planId("tide", "S1.3") }); v.adopt({}, v.place.task); },
  "a row's menu": (v) => { atPlan(v); v.planActions(v.place.task); },
  "the plan's keys": (v) => { atPlan(v); v.commands({})["?"](); },
  "saving a row as a task": (v) => { atPlan(v); v.slow = true; v.acting = new Set([planId("tide", "S1.3")]); },
  "reading a row": (v) => { atPlan(v, { open: planId("tide", "S2.1"), task: planId("tide", "S2.1") }); v.texts.set("v1 S2.1", "Needs S1.2 and S1.3.\n\n- A few *hundred* changes each\n- In any order"); },
  "reading a row that is a task": (v) => atPlan(v, { open: planId("tide", "S1.2") }),
  "reading a heading": (v) => { atPlan(v, { open: planId("tide", "#sign-in") }); v.texts.set("v1 #sign-in", ""); },
  "tasks from the plan": (v) => { atPlan(v, { scope: "space", task: fromPlan.id }); },
  "reading a task from the plan": (v) => { atPlan(v, { scope: "space", open: fromPlan.id }); v.texts.set("v1 S1.2", "The server already knows both."); },
  "its row is gone": (v) => atPlan(v, { scope: "space", open: withTask[1].tasks.at(-1).id }),
  "its plan is on its way": (v) => { atPlan(v, { scope: "space", open: fromPlan.id }); v.plans.clear(); },
  "nothing to read": (v) => { v.place.open = long.id; },
};
