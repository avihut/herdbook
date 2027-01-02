// The panel's states, with made-up tasks. For scripts/check.js.
import { planFrom, planId, previewOf } from "./lib.js";

const MIN = 60_000;
const now = Date.now();
let n = 0;
const task = (title, kids = [], more = {}) => ({
  id: `t${++n}`, title, body: null, status: "todo", assignee: null, importance: "normal",
  created: now - 90 * MIN, created_by: "you", changed: now - 5 * MIN, finished: null, finished_by: null, kids, ...more,
});
const long = task("Keep the old token valid for 30 seconds, so two requests that refresh at the same moment both work", [task("Pick a name for the setting", [], { importance: "low" }), task("Cap it at five minutes")], { status: "doing", assignee: "auth/builder", importance: "high" });
const decision = task("Choose what people see when their session ends", [], { assignee: "you", body: "## The options\n\n1. A dialog over the page\n2. The **sign-in page**, and back afterwards\n\n```sh\nherdbook done t1\n```" });
const ask = (title, options, more = {}) => task(title, [], { created_by: "auth/builder", ask: { num: 12 + n, by: "auth/builder", from: { id: "t2", space: "s2" }, options: options.map(([title, text = null]) => ({ title, text })), recommended: null }, assumed: null, answer: null, ...more });
const lasting = [["A week", "Simple, and a stolen one is of use for a week at most"], ["A day", "Needs the refresh route, which is half done"], ["Until they sign out", "What people expect from an app they use every day, with a list of their devices in the settings where each of them can be signed out"]];
const question = ask("How long may a token live before people have to sign in again?", lasting, { body: "Tokens **expire**, and people sign in again when they do.\n\n- The mobile app asks for a week\n- Support hears about it every day" });
question.ask.recommended = 1;
const went = ask("Which hash for the stored tokens?", [["SHA-256", "Fast, and the tokens are random anyway"], ["Argon2"]], { assumed: 0 });
const open = ask("What should the sign-in page say?", []);
const urgent = ask("May the old servers go tonight?", [["Yes"], ["Not yet"]], { importance: "high" });
const answered = ask("Where do the logs go?", [["A file"], ["The collector", "Another service to keep running"]], { status: "done", finished: now - 2 * MIN, finished_by: "you", told: "soon", answer: { option: 1, choice: "The collector", text: "Only the refused ones", by: "you" } });
// The copies these name aren't there. Their place is, and that is what counts.
const shot = (n, size) => `${String(n).repeat(16)}-${size}.png`;
const drawnOptions = ask("Where does the warning go?", [["A line under the title", "It moves everything below it"], ["A button in the row"], ["Only on its page"]], { body: `Today it shows nowhere:\n\n![The page as it is, with the warning missing](${shot(1, "1600x500")})\n\n- On a phone ![](${shot(2, "1170x2532")})\n- And elsewhere` });
drawnOptions.ask.options.forEach((o, i) => { if (i < 2) o.picture = shot(i + 3, "800x288"); });
const film = (n) => `${String(n).repeat(16)}.mp4`;
const paged = (n) => `${String(n).repeat(16)}.page`;
const moving = ask("How does the panel come in?", [["Slide", "It comes from **the side it belongs to**, as in [the guide](https://docs.example/guide)"], ["Fade", "In place, over `160 ms`"], ["None"]], { body: `Today it is there at once:\n\n![As it is](${film(1)}){still=${shot(1, "1600x500")}}` });
moving.ask.options.forEach((o, i) => { if (i < 2) Object.assign(o, { picture: shot(i + 3, "390x844"), movie: film(i + 2) }); });
const several = ask("Which of these should I do about the tests?", [["Run the slow ones at the same time", "Saves about **four minutes** each time"], ["Drop the ones that nobody reads", "`legacy/` has 40 of them, and they only fail when the clock changes"], ["Say which test was slow", "One line below the results"], ["Move them to the machine in the cellar", "It is faster, but somebody has to look after it, and only one of us knows how that is done"], ["Leave them as they are at night"]], { body: "They take eleven minutes now. All of these can go together." });
several.ask.many = [0, 2];
const tried = ask("Which menu feels right?", [["Beside the button", "It stays next to what you clicked"], ["Below it", "As the other menus do"]]);
tried.ask.options.forEach((o, i) => Object.assign(o, { picture: shot(i + 3, "390x844"), movie: paged(i + 4) }));
const noted = ask("Which hash for new passwords?", [["Argon2"], ["Scrypt"]], { status: "done", finished: now - 20 * MIN, answer: { option: 0, choice: "Argon2", text: "But only for **new** ones:\nthe others when they\n\n- sign in, or\n- change it", by: "you" }, told: "told" });
const copy = (n, name) => `${String(n).repeat(16)}_${name}`;
const dropped = `The warning is easy to miss here:\n![The warning, below the fold](${shot(1, "1600x900")})\nWhat people said is in [answers.csv](${copy(6, "answers.csv")}), and the old rules in [Everything we agreed on about sessions in spring, final version.pdf](${copy(7, "Everything-we-agreed-on.pdf")}).`;
const filed = task("Move the warning up", [], { body: dropped });
const sentFiles = ask("Where should the warning go?", [["Above the fields"], ["Beside the button"]], { status: "done", finished: now - 3 * MIN, answer: { option: 1, choice: "Beside the button", text: dropped, by: "you" }, told: "told" });
const deep = task("Say which ones failed while the laptop was asleep, and why each of them did, in a list that can be copied and sent to somebody who may know more about it");
const nested = task("Uploads", [task("When they fail", [task("Retry them", [deep])])]);
const reading = task("Read how others renew a session", [], { body: "Start with [the standard](https://tokens.example/standard), section **6**, and then:\n\n1. `refresh` in [the guide everybody on the team should have read](https://docs.example/guide)\n2. https://news.example/a/story/with/a/long/address/that/does/not/fit/on/one/line\n\n| a | b |\n|---|---|\n| 1 | 2 |" });
const pages = [["https://tokens.example/standard", { title: "The token standard", text: "How an application gets access, and how it keeps it", picture: shot(9, "1200x630") }], ["https://docs.example/guide", undefined], ["https://news.example/a/story/with/a/long/address/that/does/not/fit/on/one/line", null]];
const linked = (v) => { withAsks(v, { open: reading.id, task: reading.id }); v.linked = `${reading.changed} ${reading.body}`; v.previews = new Map(pages); };
const asks = [question, went, open, answered, drawnOptions, reading];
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
  agents: [{ address: "t2", space: "s2", space_name: "auth-rewrite", pane_name: "builder", tab_name: "1", app: "codex" }, { space: "s4", space_name: "image-pipeline", pane_name: null, tab_name: "sign-in / tests", app: "claude-code" }],
  shared: { "space.colors": { s1: "ansi4", s2: "ansi3", s4: "#8b7cf6" }, "space-hierarchy": { "": { parents: { s2: "s1", s3: "s1" } } } },
};

// The same spaces as a window on another computer than the list's sees them. It
// has one that the list doesn't know.
const near = { ...live };
const afar = {
  spaces: [...live.spaces.map((s) => ({ ...s, id: `den/${s.id}`, machine: "den" })), { id: "s1", name: "scratch", machine: null, active: false, tabs: [] }],
  machines: [{ name: null, layout: "ready" }, { name: "den", layout: "ready" }],
  agents: live.agents.map((a) => ({ ...a, address: a.address && `den/${a.address}`, space: `den/${a.space}` })),
  shared: { ...live.shared, "space.colors": { "den/s1": "ansi4", "den/s2": "ansi3", "den/s4": "#8b7cf6" } },
};

// The history, as `herdbook history` and `herdbook backups` print it.
const change = (n, ago, label, more = {}) => ({ n, at: now - ago, by: "you", label, on: true, ...more });
const logged = [
  change(42, 2 * MIN, "Finish “Pick a name for the setting”", { by: "auth/builder", task: long.id }),
  change(41, 3 * MIN, "Add “A slip”", { from: 1 }),
  change(40, 9 * MIN, "Edit “Keep the old token valid for 30 seconds, so two requests that refresh at the same moment both work”", { from: 2, stuck: "changed since" }),
  ...[39, 38, 37, 36, 35, 34, 33, 32].map((n, i) => change(n, 40 * MIN + i * 2000, `Delete “Made-up task ${n}”`, { from: n - 29 })),
  change(31, 70 * MIN, "Move “Drop the cookie middleware”", { on: false, to: 1 }),
  ...[30, 29, 28, 27, 26].map((n, i) => change(n, 26 * 60 * MIN + i * 3000, `Add “Step ${n}”`, { by: "tidewater/a-reviewer-with-a-long-name", on: n > 27 })),
  change(25, 27 * 60 * MIN, "Delete “The old importer” and 3 subtasks", { on: false }),
];
const dayOf = (at) => new Date(at - new Date(at).getTimezoneOffset() * 60_000).toISOString().slice(0, 10);
const copies = [{ day: dayOf(now), tasks: 31, open: 17 }, { day: dayOf(now - 26 * 60 * MIN), tasks: 28, open: 15 }, { day: dayOf(now - 75 * 60 * MIN), tasks: null, open: null }];
// The view keeps its own handle to scroll with.
const past = (v, more = {}) => { v.hist = { ...v.hist, entries: logged, backups: copies, done: true, stale: false, reading: false, error: null, open: new Set(), opened: 0, at: null, target: null, range: null, pane: null, ...more }; };
const inHistory = (v, more) => { past(v, more); v.place.open = "history"; };

// Every state starts from here.
// The list as a checklist, with what saving it would do. `said`: as the command
// says it.
const checklist = `- [/] Keep the old token valid for 30 seconds, so two requests that refresh at the same moment both work  ^k3f
  - [ ] Pick a name for the setting  ^p2a
  - [ ] Cap it at five minutes  ^m7c
- [ ] Choose what people see when their session ends  ^w4d
- [ ] Tell people beforehand
- [x] Read the old code  ^r9b
`;
const asText = (v, said, more = {}, value = checklist) => {
  v.txt.editor.set_value(value);
  v.txt.doc = { space: "auth", at: "auth", loading: false, value, saved: value, given: null, version: 0, written: 0, of: 0, chain: Promise.resolve(), report: said && previewOf({ changes: [], notes: [], errors: [], hidden: 0, ...said }), ...more };
};
const toSave = {
  summary: "1 added, 1 renamed, 1 finished, 2 removed", hidden: 3,
  changes: [
    { kind: "removed", what: "Which hash for the stored tokens? (a question nobody answered)" }, { kind: "removed", what: "Write it down" },
    { kind: "added", what: "Tell people beforehand" }, { kind: "renamed", what: "“Cap it” becomes “Cap it at five minutes”" }, { kind: "finished", what: "Read the old code" },
  ],
  notes: ["“Name the service” was changed meanwhile, so it stays"],
};
const lines300 = Array.from({ length: 300 }, (_, i) => `${i % 5 ? "  " : ""}- [ ] Check the settings of the ${i + 1}. server, and write down what differs\n`).join("");
const manyGone = { summary: "41 removed", changes: Array.from({ length: 41 }, (_, i) => ({ kind: "removed", what: `Check the settings of the ${i + 1}. server` })) };
export function set(view, name) {
  Object.assign(live, name in far || name in farPane ? afar : near);
  live.shared["herdbook.held"] = {};
  live.shared["herdbook.unsent"] = {};
  live.shared["herdbook.remarks"] = {};
  live.shared["herdbook.marks"] = {};
  if (look[name]) return look[name](view);
  Object.assign(view.txt, { doc: null, unsaved: new Set(), restore: null });
  Object.assign(view, {
    spaces: book, error: null, synced: "", stale: false, active: "s2", busy: 0, slow: false, acting: new Set(), streak: { n: 0, at: 0 },
    edit: null, menu: null, drag: null, note: null, finding: false, hideDone: false, byStatus: false, sort: "importance", lift: true, allDone: false, folded: new Set(), trail: { past: [], future: [] },
    place: { space: "auth", scope: "space", task: first.id, open: null },
    planDone: false, aside: null, want: "space", plans: new Map([["tide", { id: null, groups: null }]]), texts: new Map(), picking: null,
    lingering: null, dotted: new Map(), // no mark fades out from the state before
    kept: {}, read() {}, checkPlans() {}, // nothing is read while these are drawn
    listening: new Set(),
    check: null, ticking: new Map(), noting: null, penned: new Map(), over: null,
    foreign: false, lacking: new Set(), fetchLacking() {},
  });
  Object.assign(view.gone, { since: null, asOf: now - 9 * MIN, kept: [] });
  view.query.set_value("");
  // The pane is always in a tab, and remembers what it shows there.
  Object.assign(view, { pair: (states[name] ?? far[name]) ? undefined : "here", saying: null, writing: false, wanted: null });
  (states[name] ?? far[name] ?? farPane[name] ?? pane[name])(view);
}

// All of a task's text being written, in the Markdown editor.
const writingAll = (v, id, text, more = {}) => {
  v.wholeText.editor.set_value(text);
  Object.assign(v.wholeText, { value: text, version: v.wholeText.version + 1 });
  v.edit = { id, on: "text", text, whole: true, ...more };
};
const writingIt = (v, text = reading.body, more = {}) => { linked(v); writingAll(v, reading.id, text, more); };
// Some of what Markdown can do, and lines that wrap.
const marked = `# Sessions

**Tokens** last a *day*. See [the standard](https://tokens.example/standard), and \`refresh\` in the guide that everybody on the team should have read by now.

- [ ] Ask the people who sign in from two places at once what they expect to happen to the other one
- [x] Read the old code

> Nobody signs in twice.

\`\`\`js
const lasting = 24 * 60 * 60;
\`\`\``;
const keptDraft = (v) => { linked(v); live.shared["herdbook.held"] = { [reading.id]: { value: marked, base: reading.body } }; };

const withAsks = (view, more = {}) => {
  view.spaces = book.map((s) => (s.id === "auth" ? { ...s, tasks: [...asks, ...s.tasks] } : s));
  Object.assign(view.place, { task: question.id }, more);
};
// One is under a task that is in progress, as most of them are.
const withNested = (view) => {
  withAsks(view);
  const parent = task("Sessions that end when they should", [open, task("Tell people beforehand")], { status: "doing" });
  view.spaces = view.spaces.map((s) => (s.id === "auth" ? { ...s, tasks: [parent, ...s.tasks.filter((t) => t !== open)] } : s.id === "tide" ? { ...s, tasks: [...s.tasks, urgent] } : s));
};
const byStatus = (view, more = {}) => {
  withNested(view);
  const finished = ["Set up the test server", "Read the old code", "List every route", "Ask for the certificates", "Move the settings", "Name the service"]
    .map((title, i) => task(title, [], { status: "done", finished: now - (i + 1) * 300 * MIN, finished_by: i % 2 ? "you" : "auth/builder" }));
  view.spaces = view.spaces.map((s) => (s.id === "auth" ? { ...s, tasks: [...s.tasks, ...finished] } : s));
  view.byStatus = true;
  view.place.task = long.id;
  Object.assign(view.place, more);
};
// One of each status a task can have.
const phone = task("Plug in the phone, and tell it to trust this Mac", [], { status: "waiting", assignee: "you", created_by: "auth/builder" });
const parked = task("Sign in with a passkey", [task("Try it on the phone")], { status: "parked", changed: now - 3 * 1440 * MIN });
const each = [
  phone, parked,
  task("Send refused rotations to the log viewer", [], { status: "landed", assignee: "auth/builder", changed: now - 300 * MIN }),
  task("Keep a copy of the cookies", [], { status: "dropped", finished: now - 20 * MIN, finished_by: "you" }),
  task("Name the service", [], { status: "done", finished: now - 50 * MIN, finished_by: "auth/builder" }),
];
const everyStatus = (view, more = {}) => {
  withNested(view);
  view.spaces = view.spaces.map((s) => (s.id === "auth" ? { ...s, tasks: [...s.tasks.filter((t) => ![went, answered, drawnOptions, reading].includes(t)), ...each] } : s));
  Object.assign(view.place, { task: phone.id }, more);
};
// Every kind of row at once: numbers of one to three digits and none, with and
// without an arrow, new or not, on every level, and all that can be at the right.
const numbered = (num, title, options, more = {}) => { const t = ask(title, options, more); t.ask.num = num; return t; };
const isNew = { created_by: "auth/builder", new: { by: "auth/builder", at: now - 3 * MIN } };
const yes = [["Yes"], ["Not yet"]];
const short3 = numbered(7, "Should a refused token say why it was refused, or only that it was?", [["Say why"], ["Only that"]], { ...isNew, importance: "low", body: "Both are easy." });
const long3 = numbered(128, "May the old servers go once the new ones have run for a week?", yes, { ...isNew, importance: "high", body: "They cost more." });
const under3 = numbered(64, "Who hears about it first?", yes, { ...isNew, assignee: "you" });
const holds = task("Show where somebody is signed in", [task("List the devices", [], { ...isNew, status: "doing", assignee: "auth/builder" }), task("Sign out one of them, and say when it was last used", [task("Ask before it is the last one", [], isNew)], { ...isNew, importance: "high" })], { assignee: "auth/builder" });
const shut = task("Refuse a token that was already used, and end the session it belongs to", [task("Tell people why", [], isNew)], { importance: "low" });
const mixed = task("Sessions that end when they should", [under3, holds, shut, task("Write down what was decided", [], { body: "In the guide." })], { ...isNew, status: "doing", assignee: "auth/builder", body: "What is left of phase 1." });
const everyRow = (view, more = {}) => {
  view.spaces = book.map((s) => (s.id === "auth" ? { ...s, tasks: [short3, mixed, long3, decision, task("Rate-limit the sign-in route")] } : s));
  view.folded = new Set([shut.id]);
  view.lift = false;
  Object.assign(view.place, { task: holds.id }, more);
};
// An agent highlighted some of them, the selected one too.
export const four = [open.id, question.id, long.id, "t2"];
const highlighted = (view, more = {}) => {
  everyStatus(view, { task: question.id, ...more });
  live.shared["herdbook.marks"] = { t2: { by: "auth-rewrite/builder", ids: four } };
};
const changed = (view, old, more) => { view.spaces = view.spaces.map((s) => ({ ...s, tasks: s.tasks.map((t) => (t === old ? { ...t, ...more } : t)) })); };

// An agent added some: one in sight, one inside what is folded, one in another
// project, and a question.
const withNew = (view) => {
  withNested(view);
  const added = (title, more = {}) => task(title, [], { created_by: "auth/builder", new: { by: "auth/builder", at: now - 3 * MIN }, ...more });
  const hidden = added("Refuse a token that was already retired");
  const holder = task("Rotate tokens on refresh, and tell the other sessions", [hidden]);
  const done = added("Note why a rotation was refused", { status: "done", finished: now - MIN, finished_by: "auth/builder" });
  const seen = added("Log who was signed out");
  view.spaces = view.spaces.map((s) => (s.id === "auth" ? { ...s, tasks: [seen, holder, done, ...s.tasks.map((t) => (t.ask && t.id === question.id ? { ...t, new: { by: "auth/builder", at: now - MIN } } : t))] }
    : s.id === "img" ? { ...s, tasks: [...s.tasks, added("Keep the colour profile of very large pictures when they are resized", { new: { by: "image-pipeline/builder", at: now - 40 * MIN } })] } : s));
  view.folded = new Set([holder.id]);
  view.place.task = decision.id;
};

const dragging = (view, to) => {
  view.place.scope = "project";
  view.drag = { id: long.id, on: true, moving: new Set([long.id, ...long.kids.map((k) => k.id)]), at: { x: 80, y: 120, width: 360, height: 500 }, over: null, to: to(view.rows()) };
};
// Some with labels: few, many, long ones, and on a finished and a deep task.
const labelled = [
  task("Say how to move from 1.x", [], { labels: ["docs"], assignee: "auth/builder", status: "doing" }),
  task("Keep the old token valid for 30 seconds, so two requests that refresh at the same moment both work", [task("Pick a name for the setting", [], { labels: ["api"] })], { labels: ["server", "security", "release blocker"], importance: "high" }),
  task("Rate-limit the sign-in route", [], { labels: ["security", "a label that is much longer than a pill can be", "ops", "server", "docs"], body: "After ten wrong passwords in a minute, ask them to wait." }),
  task("Write the migration guide", [], { labels: ["docs"], status: "done", finished: now - 20 * MIN, finished_by: "you" }),
  task("Log every rejected rotation", [], { labels: ["ops"], plan: "S1.2", status: "todo" }),
];
const withLabels = (view, more = {}) => {
  view.spaces = book.map((s) => (s.id === "auth" ? { ...s, tasks: labelled } : s));
  view.plans.set("tide", wholePlan);
  Object.assign(view.place, { task: labelled[0].id }, more);
};
const filtered = (view, query) => { view.finding = true; view.query.set_value(query); };
const picking = (view, id, typed) => {
  view.tag({ notify() {} }, id);
  if (typed === undefined) return;
  view.tags.set_value(typed);
  view.typedPick({ notify() {} }, typed);
};
// Some that wait for another task, one for two of them, and what they wait for.
const guide = task("Write the migration guide", [], { status: "doing", assignee: "auth/builder" });
const review = task("Ask for a review of the threat model, and say which of the findings block the release");
const waiting = [
  guide, review,
  task("Announce 2.0", [], { waits_for: [guide.id, review.id], blocked_by: [guide.id, review.id] }),
  task("Tag and publish the release, once everybody who has to read the guide has done that", [], { waits_for: [guide.id], blocked_by: [guide.id], labels: ["ops", "server"], body: "After the guide is out." }),
];
const withWaits = (view, more = {}) => {
  view.spaces = book.map((s) => (s.id === "auth" ? { ...s, tasks: waiting } : s));
  Object.assign(view.place, { task: waiting[2].id }, more);
};
const seeking = (view, id) => view.waitMenu({ notify() {} }, id);

export const states = {
  labels: (v) => withLabels(v),
  "labels, in a narrow panel": (v) => { withLabels(v); v.width = 280; },
  "filtered by a label": (v) => { withLabels(v); filtered(v, "#docs"); },
  "the labels menu": (v) => { withLabels(v, { task: labelled[1].id }); picking(v, labelled[1].id); },
  "the labels menu, making one": (v) => { withLabels(v, { task: labelled[2].id }); picking(v, labelled[2].id, "se"); },
  "the labels menu in a narrow panel": (v) => { withLabels(v, { task: labelled[4].id }); v.width = 280; picking(v, labelled[4].id); },
  "labels on a page": (v) => withLabels(v, { open: labelled[2].id, task: labelled[2].id }),
  "the labels menu on a page": (v) => { withLabels(v, { open: labelled[1].id, task: labelled[1].id }); picking(v, labelled[1].id); },
  "labels of the plan's rows": (v) => atPlan(v, { task: planId("tide", "S2.1") }),
  "tasks that wait": (v) => withWaits(v),
  "tasks that wait, in a narrow panel": (v) => { withWaits(v); v.width = 280; },
  "tasks that wait, by status": (v) => { withWaits(v); v.byStatus = true; },
  "the waits menu": (v) => { withWaits(v); seeking(v, waiting[2].id); },
  "the waits menu in a narrow panel": (v) => { withWaits(v, { task: waiting[3].id }); v.width = 280; seeking(v, waiting[3].id); },
  "a page of a task that waits": (v) => withWaits(v, { open: waiting[2].id }),
  "a page of a task that holds others up": (v) => withWaits(v, { open: guide.id, task: guide.id }),
  loading: (v) => { v.spaces = null; },
  "loading a new space": (v) => { v.place.space = null; },
  "no command": (v) => { v.spaces = null; v.error = Object.assign(new Error("not found"), { missing: true }); },
  broken: (v) => { v.spaces = null; v.error = new Error("the list was made by a newer herdbook"); },
  "one space": (v) => { v.trail.past = [{}]; },
  "whole project": (v) => { v.place.scope = "project"; },
  "all spaces": (v) => { Object.assign(v.place, { scope: "all", task: "auth" }); v.folded = new Set(["auth"]); },
  "a long list": (v) => { v.spaces = book.map((s) => (s.id === "auth" ? { ...s, tasks: many } : s)); v.place.task = v.target = many[200].id; },
  "empty space": (v) => { v.place.space = "docs"; },
  "closed space": (v) => { v.place.space = "gone"; },
  "all done": (v) => { v.place.space = "docs"; v.spaces = book.map((s) => (s.id === "docs" ? { ...s, tasks: [{ ...first, status: "done", kids: [] }] } : s)); v.hideDone = true; },
  filtering: (v) => { v.finding = true; v.query.set_value("token"); },
  "nothing found": (v) => { v.finding = true; v.query.set_value("zebra"); },
  "a new task": (v) => { v.edit = { draft: { space: "auth", parent: first.id, after: null }, on: "title", text: "" }; },
  "a new task, with a description": (v) => { v.edit = { draft: { space: "auth", parent: first.id, after: null }, on: "text", text: "" }; v.field.set_value(long.title); v.notes.set_value("Only while the laptop was asleep.\n\n- Try three times\n- Then say so"); },
  "saving a new task": (v) => { v.edit = { draft: { space: "auth", parent: null, after: decision.id }, on: "title", text: "" }; v.slow = true; v.acting = new Set([decision.id]); },
  "editing a title": (v) => { v.place.task = long.id; v.edit = { id: long.id, on: "title", text: "" }; v.field.set_value(long.title); v.notes.set_value("Its first line shows here\nand this one doesn't"); },
  "finishing, slowly": (v) => { v.slow = true; v.acting = new Set([long.id]); },
  "a line to drop on": (v) => dragging(v, (rows) => ({ mode: "line", space: "auth", parent: first.id, before: null, depth: 1, after: rows.findIndex((r) => r.id === decision.id) - 1 })),
  "dragged out to a chat": (v) => { dragging(v, () => null); v.drag.out = true; },
  "a task to drop into": (v) => dragging(v, (rows) => ({ mode: "into", space: "auth", parent: decision.id, before: null, row: rows.findIndex((r) => r.id === decision.id) })),
  "a message": (v) => { v.note = { text: "Finished “Rotate tokens on refresh”", undo: true }; v.streak = { n: 5, at: now }; },
  "an error": (v) => { v.note = { text: "no task xyz", bad: true }; },
  assigning: (v) => v.assign(decision.id),
  "assigning, to one that listens": (v) => { v.listening = new Set(["auth-rewrite/builder"]); v.assign(long.id); },
  "assigning, a long name that listens in a narrow panel": (v) => {
    const all = live.agents;
    const tab = (address, tab_name) => ({ address, space: "s2", space_name: "auth-rewrite", pane_name: null, tab_name, app: "codex" });
    // A long tab name with a slash, and two agents in one tab, which is one entry.
    live.agents = [...all, tab("t5", "a reviewer / with a very long tab name"), tab("t6", "pair"), tab("t8", "pair")];
    v.width = 280;
    v.listening = new Set(["auth-rewrite/a reviewer / with a very long tab name"]);
    v.assign(decision.id);
    live.agents = all;
  },
  "moving to a space": (v) => v.moveTo(decision.id),
  "a task's menu": (v) => v.actions(long.id),
  keys: (v) => v.commands({})["?"](),
  "reading a text": (v) => { v.place.open = decision.id; },
  "files are on their way": (v) => { v.coming = { id: first.id, n: 3, at: 1, slow: true }; },
  "writing a text": (v) => { v.place.open = reading.id; writingIt(v); },
  "writing Markdown, in a narrow panel": (v) => { v.place.open = reading.id; writingIt(v, marked); v.width = 280; },
  "writing an empty text": (v) => { v.place.open = reading.id; writingIt(v, ""); },
  "a text that was changed meanwhile": (v) => { v.place.open = reading.id; writingIt(v, marked, { refused: true }); v.note = { text: "Not saved, as the text has changed", bad: true }; },
  "a draft of a text is kept": (v) => { v.place.open = reading.id; keptDraft(v); },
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
  "questions": (v) => withAsks(v),
  "questions, in a project": (v) => { withNested(v); v.place.scope = "project"; },
  "questions, folded": (v) => { withNested(v); v.folded = new Set(["asks"]); v.place.task = "asks"; },
  "only questions": (v) => { v.spaces = book.map((s) => (s.id === "auth" ? { ...s, tasks: [question, open] } : s)); v.place.task = question.id; },
  "questions, in a narrow panel": (v) => { withNested(v); v.place.scope = "all"; v.width = 280; },
  "dragging over questions": (v) => { withNested(v); v.drag = { id: decision.id, on: true, moving: new Set([decision.id]), at: { x: 80, y: 120, width: 360, height: 500 }, over: { id: question.id, part: 0.5, want: 0 }, to: null }; },
  "questions, where they belong": (v) => { withNested(v); v.lift = false; },
  "by status": (v) => byStatus(v),
  "by status, in a project": (v) => byStatus(v, { scope: "project" }),
  "by status, in a narrow panel": (v) => { byStatus(v, { scope: "all" }); v.width = 280; },
  "by status, the finished ones": (v) => { byStatus(v); v.allDone = true; v.folded = new Set(["asks", "by:went", "by:doing", "by:todo"]); v.place.task = "by:done"; },
  "by status, a new task": (v) => { byStatus(v, { scope: "project" }); v.edit = { draft: { space: "auth", parent: first.id, after: null }, on: "title", text: "" }; v.target = "draft"; },
  "by status, dragging": (v) => { byStatus(v); v.drag = { id: decision.id, on: true, moving: new Set([decision.id]), at: { x: 80, y: 120, width: 360, height: 500 }, over: null, to: { mode: "group", group: "by:doing" } }; },
  "by status, nothing yet": (v) => { v.byStatus = true; v.place.space = "docs"; },
  "by status, filtering": (v) => { byStatus(v); v.finding = true; v.query.set_value("token"); },
  "every kind of row": (v) => everyRow(v),
  "every kind of row, some highlighted": (v) => { everyRow(v, { task: short3.id }); live.shared["herdbook.marks"] = { t2: { by: "auth-rewrite/builder", ids: [short3.id, holds.id, long3.id] } }; },
  "every kind of row, in a project": (v) => { everyRow(v, { scope: "project", task: "auth" }); v.lift = true; },
  "every kind of row, by status": (v) => { everyRow(v, { scope: "project", task: long3.id }); v.byStatus = true; v.sort = "changed"; },
  "every kind of row, in a narrow panel": (v) => { everyRow(v); v.width = 280; },
  "every kind of row, by status in a narrow panel": (v) => { everyRow(v, { scope: "project", task: short3.id }); v.byStatus = true; v.width = 280; },
  "every kind of row, one is in the pane": (v) => { everyRow(v, { task: mixed.id }); v.pair = "here"; },
  "every kind of row, by status, one is in the pane": (v) => { everyRow(v, { scope: "project", task: long3.id }); v.byStatus = true; v.pair = "here"; live.shared["herdbook.marks"] = { t2: { by: "auth-rewrite/builder", ids: [short3.id, long3.id] } }; },
  "every kind of row, editing a title": (v) => { everyRow(v, { task: short3.id }); v.edit = { id: short3.id, on: "title", text: null }; v.field.set_value(short3.title); },
  "every status": (v) => everyStatus(v),
  "every status, by status": (v) => { everyStatus(v); v.byStatus = true; },
  "every status, what is put aside": (v) => { everyStatus(v, { task: parked.id }); v.byStatus = true; v.folded = new Set(["asks", "by:doing", "by:todo"]); },
  "every status, in a narrow panel": (v) => { everyStatus(v, { scope: "all" }); v.byStatus = true; v.width = 280; },
  highlighted: (v) => highlighted(v),
  "highlighted, by status": (v) => { highlighted(v); v.byStatus = true; },
  "highlighted by two, in a narrow panel": (v) => { highlighted(v, { scope: "project" }); v.width = 280; live.shared["herdbook.marks"].t9 = { by: "tidewater/a-reviewer-with-a-long-name", ids: [phone.id] }; },
  "the status menu": (v) => { everyStatus(v); v.statusMenu(phone.id); },
  "the status menu of a question": (v) => { everyStatus(v, { task: question.id }); v.statusMenu(question.id); },
  "the status menu on a page": (v) => { everyStatus(v, { open: phone.id }); v.statusMenu(phone.id); },
  "a page in a narrow panel": (v) => { everyStatus(v, { open: phone.id }); v.width = 280; },
  "the view menu": (v) => { withNested(v); v.viewMenu(); },
  "the view menu, by status": (v) => { byStatus(v); v.viewMenu(); },
  "the plan's view menu": (v) => { atPlan(v); v.viewMenu(); },
  "checks, one task in the pane": (v) => { inList(v); v.wanted = toTry.id; v.place.task = toTry.id; v.place.open = null; v.pair = "here"; },
  "questions, one of them in the pane": (v) => { withAsks(v); v.pair = "here"; },
  "answering in the panel": (v) => withAsks(v, { open: question.id }),
  "a text with links": linked,
  "options with pictures": (v) => withAsks(v, { open: drawnOptions.id, task: drawnOptions.id }),
  "a long title, far down": (v) => { v.spaces = book.map((s) => (s.id === "auth" ? { ...s, tasks: [nested] } : s)); Object.assign(v.place, { open: deep.id, task: deep.id }); },
  "the same in all spaces": (v) => { states["a long title, far down"](v); v.place.scope = "all"; },
  "a question's menu": (v) => { withAsks(v); v.actions(question.id); },
  "what is new": (v) => withNew(v),
  "what is new, in a narrow panel": (v) => { withNew(v); v.width = 280; },
  "what is new, by status": (v) => { withNew(v); v.byStatus = true; v.folded = new Set(["by:done"]); },
  "the menu of what is new": (v) => { withNew(v); v.newMenu(); },
  "marked as seen": (v) => { withNew(v); v.spaces = book; v.note = { text: "Marked 4 as seen", unsee: ["t1"] }; },
  "the history": (v) => inHistory(v),
  "the history, a run open": (v) => inHistory(v, { open: new Set([32]), at: "change-37" }),
  "the history in a narrow panel": (v) => { inHistory(v, { open: new Set([26]) }); v.width = 280; },
  "the history, a change's menu": (v) => { inHistory(v); v.entryMenu("change-41", logged[1]); },
  "the history, a change that can't be undone": (v) => { inHistory(v); v.entryMenu("change-40", logged[2]); },
  "the history, a backup's menu": (v) => { inHistory(v); v.backupMenu({ spawn() {} }, `backup-${copies[0].day}`, copies[0]); },
  "the history, on its way": (v) => inHistory(v, { entries: null }),
  "the history, nothing yet": (v) => inHistory(v, { entries: [], backups: [] }),
  "editing the list as text": (v) => asText(v, toSave),
  "editing as text, a line that can't be read": (v) => asText(v, { summary: "Nothing changed", errors: [{ line: 5, why: "it isn't a task. Start it with “- ”, or take it out" }] }),
  "editing as text, many removed, in a narrow panel": (v) => { asText(v, manyGone); v.width = 280; },
  "editing as text, a list of 300 lines, in a narrow panel": (v) => { asText(v, { summary: "300 added", changes: Array.from({ length: 300 }, (_, i) => ({ kind: "added", what: `Check the settings of the ${i + 1}. server` })) }, {}, lines300); v.width = 280; },
  "editing as text, on its way": (v) => asText(v, null, { loading: true }),
  "a text left unsaved, in a narrow panel": (v) => { v.txt.unsaved = new Set(["auth"]); v.width = 280; },
  "the history, and more to read": (v) => inHistory(v, { done: false, reading: true }),
  "the history can't be read": (v) => inHistory(v, { entries: null, error: "the list was made by a newer herdbook" }),
  "the history's keys": (v) => { inHistory(v); v.commands({})["?"](); },
};

// The same for the pane beside an agent.
const reads = (id, more) => (v) => { withAsks(v); v.wanted = id; more?.(v); };
const also = (one, more) => reads(one.id, (v) => { v.spaces = v.spaces.map((s) => (s.id === "auth" ? { ...s, tasks: [...s.tasks, one] } : s)); more?.(v); });
// A text with checks, and where the command finds them: a line for each, as
// [depth, sign, done, what it says, lines below it], and what is written between.
const listed = (title, parts) => {
  const lines = [];
  const checks = [];
  let head;
  for (const part of parts) {
    if (typeof part === "string") {
      if (/^#/.test(part)) head = lines.length;
      lines.push(...part.split("\n"));
      continue;
    }
    const [depth, mark, done, text, below = []] = part;
    const line = lines.length;
    const inside = depth * 2 + mark.length + 1;
    const notes = below.flatMap((l, i) => {
      const [, by, text] = /^> \*\*(.+?):\*\* (.*)$/.exec(l) ?? [];
      return by ? [{ by: by === "You" ? "you" : by, text, line: line + 1 + i, end: line + 2 + i }] : [];
    });
    lines.push(`${"  ".repeat(depth)}${mark} [${done ? "x" : " "}] ${text}`, ...below.map((l) => (l ? " ".repeat(inside) + l : l)));
    checks.push({ line, end: lines.length, depth, inside, done, text, ...(mark.length > 1 ? { mark } : {}), ...(head === undefined ? {} : { head }), ...(notes.length ? { notes } : {}) });
  }
  return task(title, [], { assignee: "you", created_by: "auth/builder", body: lines.join("\n"), checks });
};
const toTry = listed("Try the new sign-in on your phone", [
  "The test version is on your phone already. Tick a check when it goes as it says.\n", "## Signing in\n",
  [0, "-", true, "Signing in takes you to the last page", ["Sign out first, then open any link from a mail."]],
  [0, "-", true, "The app asks for your face **only once**, as in [the plan](https://tokens.example/plan)"],
  [0, "-", false, "The session ends after an hour away, and the page says so before anything you wrote there is lost", ["Lock the phone and come back after lunch:", "", "1. Open `Settings`", "2. Look at [the log](https://tokens.example/log)"]],
  [1, "-", false, "The same on a tablet"], [1, "-", true, "And in a browser"],
  "", "## Without a network\n", [0, "1.", false, "You can still read what was loaded", ["Turn on airplane mode."]], [0, "2.", false, "It says so, and tries again by itself", [`![The line at the foot](${shot(2, "800x288")})`]],
  "\nIf something else is odd, write it below.",
]);
const withNotes = listed("Try the new sign-in on your phone", [
  "The test version is on your phone already. Tick a check when it goes as it says.\n", "## Signing in\n",
  [0, "-", true, "Signing in takes you to the last page", ["Sign out first, then open any link from a mail."]],
  [0, "-", false, "The session ends after an hour away", ["Lock the phone and come back after lunch.", "> **You:** It asked me after ten minutes already.", "", "> **auth/builder:** Fixed in this morning's version. Please try it again, and look at [the log](https://tokens.example/log) if it still does."]],
  [1, "-", false, "The same on a tablet", ["> **You:** Here it never asked, not even the next morning, and `Settings` still said that I had signed in just now."]],
  "", "## Without a network\n", [0, "-", false, "You can still read what was loaded", ["Turn on airplane mode."]], [0, "-", false, "It says so, and tries again by itself"],
]);
const noting = (n, text, was = "") => (v) => {
  v.noting = { id: withNotes.id, n, says: withNotes.checks[n].text, key: v.checkKey(withNotes.id, withNotes.checks[n], n), was };
  v.remark.set_value(text);
};
const atThe = (n) => (v) => { v.check = { id: toTry.id, n }; };
const inList = (v) => { v.spaces = v.spaces.map((s) => (s.id === "auth" ? { ...s, tasks: [toTry, listed("Go through the list for the next version", Array.from({ length: 12 }, (_, i) => [0, "-", i < 10, `Step ${i + 1}`])), ...s.tasks] } : s)); };
export const pane = {
  "pane: checks": also(toTry),
  "pane: checks, the keys are at one": also(toTry, atThe(2)),
  "pane: checks, one is on its way": also(toTry, (v) => v.ticking.set(v.checkKey(toTry.id, toTry.checks[2], 2), { on: true })),
  "pane: checks, all of them ticked": also({ ...toTry, checks: toTry.checks.map((c) => ({ ...c, done: true })) }),
  "pane: checks, with notes": also(withNotes),
  "pane: a question with checks": also({ ...question, id: "qck", body: toTry.body, checks: toTry.checks }),
  "pane: checks, writing a note": also(withNotes, noting(3, "The list was empty at first, and only came back\nafter I had opened it twice.")),
  "pane: checks, a note to begin": also(withNotes, noting(4, "")),
  "pane: checks, notes that aren't saved": also(withNotes, () => {
    live.shared["herdbook.remarks"] = { [`${withNotes.id}/3/${withNotes.checks[3].text}`]: "The list was empty at first", [`${withNotes.id}/9/The app asks for your face only once`]: "Twice, each time" };
  }),
  "pane: checks, one's check is gone": also(withNotes, (v) => { noting(3, "It was there when I began to write")(v); v.noting.n = -1; }),
  "pane: loading": (v) => { v.spaces = null; },
  "pane: nothing selected": reads(null),
  "pane: a question": reads(question.id),
  "pane: an option chosen": reads(question.id, () => { live.shared["herdbook.unsent"] = { [question.id]: { choice: "Until they sign out", text: "But show it in the settings" } }; }),
  "pane: went on without an answer": reads(went.id),
  "pane: another option than that": reads(went.id, () => { live.shared["herdbook.unsent"] = { [went.id]: { choice: "Argon2" } }; }),
  "pane: in your own words": reads(open.id),
  "pane: sending": reads(question.id, (v) => v.acting.add(question.id)),
  "pane: answered": reads(answered.id),
  "pane: nobody there": reads(answered.id, (v) => changed(v, answered, { told: "missed" })),
  "pane: closed without an answer": reads(question.id, (v) => changed(v, question, { status: "done", finished: now })),
  "pane: an error": reads(question.id, (v) => { v.note = { text: "“How long…” has an answer already", bad: true }; }),
  "pane: options with pictures": reads(drawnOptions.id),
  "pane: options that move": also(moving),
  "pane: options to try": also(tried),
  "pane: a movie is on its way": also(moving, (v) => { v.playing = film(2); }),
  "pane: a note with Markdown": also(noted),
  "pane: pick any": also(several, () => { live.shared["herdbook.unsent"] = { [several.id]: { ticked: several.ask.options.slice(0, 2).map((o) => o.title) } }; }),
  "pane: none of them": also(several, () => { live.shared["herdbook.unsent"] = { [several.id]: { ticked: [] } }; }),
  "pane: what was picked": also({ ...several, status: "done", finished: now - 9 * MIN, told: "told", answer: { option: null, choice: "Run the slow ones at the same time, Say which test was slow", picked: [0, 2].map((option) => ({ option, title: several.ask.options[option].title })), text: "The first one today", by: "you" } }),
  "pane: an answer that is held up": reads(question.id, (v) => changed(v, question, { status: "done", finished: now - 9000, told: "soon", answer: { option: 0, choice: question.ask.options[0].title, text: null, by: "you" } })),
  "pane: a text with links": (v) => { linked(v); v.wanted = reading.id; },
  "pane: inside other tasks": (v) => { states["a long title, far down"](v); v.place.open = null; v.wanted = deep.id; },
  "pane: long names, and no color": (v) => {
    pane["pane: inside other tasks"](v);
    const names = { tide: "tidewater-harbour-master-console", auth: "rewrite-the-sign-in-and-session-handling" };
    v.spaces = v.spaces.map((s) => ({ ...s, name: names[s.id] ?? s.name, herdr: s.id === "tide" ? null : s.herdr }));
  },
  "pane: a text with files": also(filed),
  "pane: writing a text with files": (v) => { also(filed)(v); writingAll(v, filed.id, dropped); },
  "pane: files are on their way": (v) => { also(filed)(v); v.coming = { id: filed.id, n: 3, at: 1, slow: true }; },
  "pane: files on a note": also(question, () => { live.shared["herdbook.unsent"] = { [question.id]: { choice: "A day", text: dropped } }; }),
  "pane: files on a note are on their way": (v) => { pane["pane: files on a note"](v); v.coming = { id: question.id, n: 1, at: 0, slow: true }; },
  "pane: files in an answer": also(sentFiles),
  "pane: writing a text": (v) => { v.wanted = reading.id; writingIt(v); },
  "pane: a draft of a text is kept": (v) => { v.wanted = reading.id; keptDraft(v); },
  "pane: finishing, slowly": reads(long.id, (v) => { v.slow = true; v.acting.add(long.id); }),
  "pane: a task that waits": (v) => { everyStatus(v); v.wanted = phone.id; },
  "pane: the status menu": (v) => { everyStatus(v); v.wanted = v.place.open = parked.id; v.statusMenu(parked.id); },
  "pane: a dropped task": (v) => { everyStatus(v); v.wanted = each[3].id; },
  "pane: a task": reads(decision.id),
  "pane: a task without a text": reads(long.id),
  "pane: a row of the plan": (v) => { atPlan(v); v.wanted = planId("tide", "S1.2"); },
  "pane: the history": (v) => { past(v); v.wanted = "history"; },
  "pane: the plan is on its way": (v) => { atPlan(v); v.wanted = planId("tide", "S1.2"); v.plans.clear(); },
};

// What the large view is given, and what it shows then.
const all = drawnOptions.ask.options.flatMap((o, option) => (o.picture ? [{ file: o.picture, label: o.title, width: 800, height: 288, option }] : []));
const paging = tried.ask.options.flatMap((o, option) => (o.picture ? [{ file: o.picture, movie: o.movie, label: o.title, width: 390, height: 844, option }] : []));
const movies = moving.ask.options.flatMap((o, option) => (o.picture ? [{ file: o.picture, movie: o.movie, label: o.title, width: 390, height: 844, option }] : []));
const given = { list: "herdbook", folder: "memory/herdbook", id: drawnOptions.id, title: drawnOptions.title, all, open: true, size: { width: 1400, height: 700 } };
// In a window on another computer than the list's, which is called "den".
const isAway = (v) => { v.gone.since = now - 2 * MIN; };
const wrote = (v) => {
  isAway(v);
  const added = task("Ask what people on two computers expect", [], { id: "new-1" });
  v.spaces = book.map((s) => (s.id === "auth" ? { ...s, tasks: [added, ...s.tasks] } : s));
  v.gone.kept = [{ key: "a", kind: "add", id: added.id, draft: { space: "auth" }, title: added.title, text: null, at: now }, { key: "b", kind: "edit", id: decision.id, title: decision.title, at: now }];
};
const refused = (v) => { v.gone.kept = [{ key: "a", kind: "edit", id: first.id, title: "Replace every session cookie in the app and in the settings page with a token", at: now, why: "it has changed since" }]; };
export const far = {
  "far: as at home": () => {},
  "far: away": isAway,
  "far: away, in a narrow panel": (v) => { isAway(v); v.width = 280; },
  "far: away, with what was written": wrote,
  "far: away, with what was written, in a narrow panel": (v) => { wrote(v); v.width = 280; },
  "far: away from the start": (v) => { isAway(v); Object.assign(v, { spaces: null, error: Object.assign(new Error("den can't be reached"), { away: true }) }); },
  "far: no command there": (v) => Object.assign(v, { spaces: null, error: Object.assign(new Error("no such file"), { missing: true }) }),
  "far: not saved": refused,
  "far: not saved, in a narrow panel": (v) => { refused(v); v.width = 280; },
  "far: a space that the list doesn't have": (v) => { Object.assign(v, { active: "", foreign: true }); v.place.scope = "all"; for (const s of (live.spaces = afar.spaces.map((s) => ({ ...s, active: s.id === "s1" })))) if (s.active) live.active = s.id; },
};
export const farPane = {
  "far pane: away": also(toTry, isAway),
  "far pane: pictures on their way": (v) => withAsks(v, { open: drawnOptions.id, task: drawnOptions.id }),
};

export const look = {
  "look: side by side": (v) => Object.assign(v, given, { at: null, options: all }),
  "look: one is chosen": (v) => { look["look: side by side"](v); live.shared["herdbook.unsent"] = { [drawnOptions.id]: { choice: "A button in the row" } }; },
  "look: some are ticked": (v) => { look["look: side by side"](v); v.many = true; live.shared["herdbook.unsent"] = { [drawnOptions.id]: { ticked: [all[0].label] } }; },
  "look: movies": (v) => Object.assign(v, given, { at: null, all: movies, options: movies }),
  "look: pages": (v) => Object.assign(v, given, { at: null, all: paging, options: paging }),
  "look: a movie didn't play": (v) => Object.assign(v, given, { at: 0, all: movies, options: movies, trouble: "no browser opened. The page is /tmp/play/k3f.html" }),
  "look: one of them": (v) => Object.assign(v, given, { at: 1, options: all }),
};
