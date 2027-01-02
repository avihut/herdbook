// Everything the panel works out by itself, without Herdr or the command, so
// tests/panel.test.js can check it. `spaces` is what `herdbook list --all`
// prints; `live` is what Herdr says about its own spaces.

// How long the panel waits for what may never come, in ms. Herdr ends a command
// after 30 s, so by LOST it has forgotten one that hasn't come back.
export const LOST = 40_000;
// Herdr stops what keeps it busy for about a second, and then nothing after it
// runs: no catch, no finally, and not what waited for it. Work that waits for
// nothing is through at once, so if it isn't by then, it was stopped.
export const STOPPED = 10_000;
export const GONE = LOST + STOPPED;

const two = (n) => String(n).padStart(2, "0");
export const clock = (at) => { const d = new Date(at); return `${two(d.getHours())}:${two(d.getMinutes())}`; };

// ---- Herdr's spaces

// What `herdbook spaces --sync` takes. Herdr keeps which space is inside which
// per machine, by ids without the machine's name.
export function herdrSpaces(live, hierarchy) {
  return live.map((s) => {
    const machine = s.machine ?? "";
    const prefix = machine ? `${machine}/` : "";
    const parents = hierarchy?.[machine]?.parents ?? {};
    const above = (id) => {
      const up = parents[id.slice(prefix.length)];
      return up ? prefix + up : ""; // even a closed one: its tasks stay in the project
    };
    const parent = above(s.id);
    const seen = new Set([s.id]);
    for (let id = parent; id; id = above(id)) {
      if (seen.has(id)) return { id: s.id, name: s.name, parent: "" };
      seen.add(id);
    }
    return { id: s.id, name: s.name, parent };
  });
}

// A space is closed when Herdr no longer has it. One on a machine that is
// offline or still loading isn't: nobody knows yet.
export function closedSpaces(spaces, live, machines) {
  const open = new Set(live.map((s) => s.id));
  const unknown = machines.filter((m) => m.layout !== "ready");
  const waits = (id) => unknown.some((m) => (m.name ? id.startsWith(`${m.name}/`) : !id.includes("/")));
  return new Set(spaces.filter((s) => s.herdr && !open.has(s.herdr) && !waits(s.herdr)).map((s) => s.id));
}

// The spaces by their id, and those under each. Worked out once for a list, which
// is never changed: a new one takes its place. Closed spaces are in it too, so
// there can be hundreds.
const known = new WeakMap();
function family(spaces) {
  if (!known.has(spaces)) {
    const under = new Map();
    for (const s of spaces) under.has(s.parent) ? under.get(s.parent).push(s) : under.set(s.parent, [s]);
    known.set(spaces, { by: new Map(spaces.map((s) => [s.id, s])), under });
  }
  return known.get(spaces);
}
const inOrder = (spaces, order) => {
  const at = new Map(order.map((id, i) => [id, i]));
  return [...spaces].sort((a, b) => (at.get(a.herdr) ?? order.length) - (at.get(b.herdr) ?? order.length));
};

// The spaces of one project, its top one first, children under their parent.
// `order` is Herdr's, and closed spaces come last.
export function project(spaces, id, order = []) {
  const { by, under } = family(spaces);
  let top = by.get(id);
  if (!top) return [];
  const seen = new Set([top.id]);
  while (by.has(top.parent) && !seen.has(top.parent)) {
    top = by.get(top.parent);
    seen.add(top.id);
  }
  const out = new Set();
  const put = (space) => {
    if (out.has(space)) return;
    out.add(space);
    const kids = under.get(space.id);
    if (kids) inOrder(kids, order).forEach(put);
  };
  put(top);
  return [...out];
}

// Those of every project, one project after the other.
export function projects(spaces, order = []) {
  const out = new Set();
  for (const s of inOrder(spaces, order)) if (!out.has(s)) for (const m of project(spaces, s.id, order)) out.add(m);
  return [...out];
}

// ---- tasks

export function each(tasks, f, parent = null) {
  for (const task of tasks) {
    f(task, parent);
    each(task.kids, f, task);
  }
}

export function find(spaces, id) {
  for (const space of spaces) {
    const walk = (siblings, parent) => {
      for (const task of siblings) {
        if (task.id === id) return { task, parent, siblings, space: space.id, at: siblings.indexOf(task) };
        const deeper = walk(task.kids, task);
        if (deeper) return deeper;
      }
      return null;
    };
    const found = walk(space.tasks, null);
    if (found) return found;
  }
  return null;
}

// What `find` says of each task, by its ID, and its space (`home`): for whoever
// asks for many of them.
export function byId(spaces) {
  const all = new Map();
  for (const space of spaces) {
    const walk = (siblings, parent) => siblings.forEach((task, at) => {
      if (!all.has(task.id)) all.set(task.id, { task, parent, siblings, space: space.id, home: space, at });
      walk(task.kids, task);
    });
    walk(space.tasks, null);
  }
  return all;
}

// Nothing is left to do, whether it was done or dropped.
export const isDone = (task) => task.status === "done" || task.status === "dropped";

export function progress(task) {
  let all = 0;
  let finished = 0;
  each(task.kids, (t) => {
    all++;
    if (isDone(t)) finished++;
  });
  return { all, finished };
}

// ---- decisions

// A question nobody has answered, and that isn't closed either.
export const isAsked = (task) => Boolean(task?.ask) && !task.answer && !isDone(task);
// The option its asker went on with, while you can still change it.
export const assumed = (task) => (isAsked(task) && task.assumed !== null ? task.ask.options[task.assumed] : null);

// Waits on you: its asker can't go on without an answer, or it is a task that
// can't go on until you did something.
export const waits = (task) => (isAsked(task) ? !assumed(task) : task.status === "waiting");

const RANK = { high: 0, normal: 1, low: 2 };
const sooner = (a, b) => RANK[a.importance] - RANK[b.importance] || Boolean(b.ask) - Boolean(a.ask) || a.created - b.created;
// What a list by status can be sorted by, and what that means for questions.
export const SORTS = { importance: "importance", changed: "last changed", created: "created" };
const LATEST = { changed: (a, b) => b.changed - a.changed, created: (a, b) => b.created - a.created };

// What waits on you in these spaces: the important ones first, questions before
// tasks, and then the oldest.
// `herdbook waiting` has the same order, see ops.rs.
export function asksIn(spaces, sort = "importance") {
  const out = [];
  for (const space of spaces) each(space.tasks, (task, parent) => { if (waits(task)) out.push({ task, parent, space }); });
  const by = LATEST[sort] ?? sooner;
  return out.sort((a, b) => by(a.task, b.task));
}

// Goes through what waits on you, and after that through what was assumed. From
// one that was just answered, it goes on with the one after it. `sort`: how they
// are sorted on screen, if those that were assumed are sorted too.
export function nextAsk(spaces, from, sort) {
  const by = LATEST[sort] ?? sooner;
  const waiting = asksIn(spaces, sort).map((a) => a.task);
  const went = [];
  for (const s of spaces) each(s.tasks, (t) => { if (assumed(t)) went.push(t); });
  if (sort) went.sort(by);
  const all = [...waiting, ...went];
  const at = all.findIndex((t) => t.id === from);
  const was = at < 0 && find(spaces, from)?.task;
  const next = was?.answer && was.assumed === null ? waiting.find((t) => by(was, t) < 0) : all[at + 1];
  return { id: (next ?? all[0])?.id ?? null, waiting: waiting.length };
}

// `many`: any number of the options can be picked, and several be recommended.
export const advised = ({ many, recommended }, i) => (many ? many.includes(i) : recommended === i);

// What would be sent now: an option, a text or both. null: nothing yet. Where any
// number can be picked, none is an answer too, but only if you said so: `ticked`
// is null until then.
export function answerOf(task, { choice = null, ticked = null, text = "" } = {}) {
  const note = text.trim();
  if (task.ask.many) {
    const found = task.ask.options.flatMap((o, i) => (ticked?.includes(o.title) ? [i] : []));
    const picked = found.length || ticked?.length === 0 ? found : null;
    return picked || note ? { option: null, picked, text: note } : null;
  }
  const picked = task.ask.options.findIndex((o) => o.title === choice);
  const option = picked >= 0 ? picked : note ? null : task.assumed;
  return option === null && !note ? null : { option, text: note };
}

export function answerArgs(id, { option, picked, text }) {
  const all = picked ?? (option === null ? null : [option]);
  const which = !all ? [] : all.length ? ["--option", all.map((i) => i + 1).join(",")] : ["--none"];
  return ["answer", id, ...which, ...(text ? ["--", text] : [])];
}

// What the button says.
export function answerLabel(task, answer) {
  const went = assumed(task);
  if (answer?.picked) return answer.picked.length ? `Send ${answer.picked.length} of ${task.ask.options.length}` : "Send “None of them”";
  if (!went || !answer || answer.option === null) return "Send answer";
  return answer.option === task.assumed ? `Keep “${went.title}”` : `Change to “${task.ask.options[answer.option].title}”`;
}

// The second line of a task in the list.
export function gist(task) {
  const { ask, answer } = task;
  const first = (text) => firstLine(text) || (pieces(text).filter((p) => p.file).map(kindOf)[0] ?? "");
  if (answer) return `→ ${answer.choice ?? first(answer.text)}`;
  if (!isAsked(task)) return first(task.body);
  const went = assumed(task);
  const n = ask.options.length;
  return went ? `${short(ask.by)} went with “${went.title}”` : `${short(ask.by)} ${ask.by === "you" ? "ask" : "asks"}${ask.many ? `, pick any of ${n}` : n ? `, ${n} option${n > 1 ? "s" : ""}` : ""}`;
}

// ms: an answer that is on its way for longer than this is held up. Herdr types
// nothing into a chat that has unsent text in it.
export const HELD = 5000;

// Where an answer is now. `running`: whether the asker still is.
export function whereabouts(task, running, now = 0) {
  const { by, from } = task.ask;
  const who = short(by);
  if (by === "you") return "";
  if (!from) return isDone(task) && !task.answer ? "" : `${who} will look for the answer itself`;
  if (isAsked(task)) {
    if (task.told === "soon" || task.told === "later") return `${who} will hear that it is open again`;
    return running ? `Goes back to ${who}` : `${who} isn't running any more`;
  }
  return {
    soon: now - (task.finished ?? task.changed) > HELD ? `Held up, maybe by unsent text in ${who}’s chat` : `Going to ${who} in a moment`, later: `Waiting until ${who} can hear it`,
    missed: `${who} isn't there any more, and wasn't told`, told: `${who} knows`,
  }[task.told] ?? "";
}

// How many tasks are left to do.
export function left(spaces) {
  let n = 0;
  for (const s of spaces) each(s.tasks, (t) => { if (!isDone(t)) n++; });
  return n;
}

// ---- the rows on screen

// The heading of what waits on you.
export const ASKS = "asks";
const WAITING = "Waiting on you";

// shown: the spaces to list. heads: each gets a heading, as in a whole project.
// `through` says, for each level to the left, whether its line runs past the row.
// What waits on you is in a group of its own at the top, with what is under it,
// and not where it is kept. Its rows say so: `asks`. Without `lift` there is no
// such group.
export function rowsOf(shown, { heads = false, folded = new Set(), hideDone = false, query = "", closed = new Set(), lift = true, labels = ownLabels } = {}) {
  const rows = [];
  const words = wordsOf(query);
  const asks = lift ? asksIn(shown.filter((s) => !closed.has(s.id))) : [];
  const up = new Set(asks.map((a) => a.task));
  const hit = (t) => matches(t, words, labels(t));
  // While filtering, a task stays if it matches or leads to one that does.
  const keep = (t) => (words.length ? hit(t) || inside(t.kids).length > 0 : !(hideDone && isDone(t)));
  const inside = (tasks) => tasks.filter((t) => !up.has(t) && keep(t));
  const count = (tasks) => tasks.reduce((n, t) => (up.has(t) ? n : n + (isDone(t) ? 0 : 1) + count(t.kids)), 0);
  const put = (tasks, depth, more) => tasks.forEach((task) => {
    const kids = inside(task.kids);
    const open = kids.length > 0 && (words.length > 0 || !folded.has(task.id));
    rows.push({ kind: "task", id: task.id, task, depth, kids: kids.length, open, hit: words.length > 0 && hit(task), ...more });
    if (open) put(kids, depth + 1, { ...more, where: undefined });
  });
  const first = asks.filter((a) => keep(a.task));
  if (first.length) {
    const open = words.length > 0 || !folded.has(ASKS);
    rows.push({ kind: ASKS, id: ASKS, name: WAITING, depth: 0, count: asks.length, kids: first.length, open });
    if (open) for (const { task, parent, space } of first) put([task], 0, { space: space.id, gone: false, asks: true, where: placeOf(heads && space, parent) });
  }
  for (const space of shown) {
    const gone = closed.has(space.id);
    const top = inside(space.tasks);
    // Below that group, the tasks of a single space need a heading too. It only
    // says so (`only`): it can't be selected or folded.
    if (heads || first.length) {
      if ((words.length || gone) && !top.length) continue;
      const fold = heads && !words.length && folded.has(space.id);
      rows.push({ kind: "space", id: space.id, space: space.id, name: heads ? space.name : "Tasks", depth: 0, count: count(space.tasks), kids: heads ? top.length : 0, open: !fold, gone, only: !heads });
      if (fold) continue;
    }
    put(top, 0, { space: space.id, gone });
  }
  return lines(rows);
}

const wordsOf = (query) => query.trim().toLowerCase().split(/\s+/).filter(Boolean);
// An agent speaks of "#17" or "k3f", so those lead to it too.
const matches = (t, words, labels) => byLabel(words, labels) || words.every((w) => t.title.toLowerCase().includes(w) || (t.assignee ?? "").toLowerCase().includes(w) || labels.some((l) => l.toLowerCase().includes(w)) || [t.id, t.ask && String(t.ask.num)].includes(w.replace(/^[#^]/, "")));
// "#docs" is the label of that name, which may be several words. A press on a
// label types it.
const byLabel = (words, labels) => Boolean(words[0]?.startsWith("#")) && labels.some((l) => l.toLowerCase() === words.join(" ").slice(1));
const ownLabels = (task) => task.labels ?? [];
const placeOf = (space, parent) => [space && space.name, parent?.title].filter(Boolean).join(" / ");

// A heading: of a space, of what waits on you or has some other status, or of a
// section of the plan.
export const isHead = (row) => row?.kind === "space" || row?.kind === "head" || row?.kind === ASKS || row?.kind === "group";

// Adds what each row's tree lines need: `last`, nothing follows it on its level,
// and `through`, for each level to the left, whether that line runs past it.
function lines(rows) {
  let more = [];
  for (let i = rows.length - 1; i >= 0; i--) {
    const row = rows[i];
    if (isHead(row)) { more = []; continue; }
    row.last = !more[row.depth];
    row.through = Array.from({ length: row.depth }, (_, k) => Boolean(more[k]));
    more.length = row.depth;
    more[row.depth] = true;
  }
  return rows;
}

// ---- from group to group

// Where `{` (`by` is -1) and `}` (1) go from the row `from`: { id, head }, or
// null when there is no group that way. A group is what is under a heading, and
// what is above the first one. Its top is its first row that can be selected,
// else the heading: a folded or empty group. Back from inside a group is to the
// top of that one first. `head` is the row to keep in sight.
export function nextGroup(rows, from, by) {
  const groups = [];
  rows.forEach((row, i) => {
    if (isHead(row) || !groups.length) groups.push({ at: i, top: null });
    if (!isHead(row) && !row.only) groups.at(-1).top ??= i;
  });
  // A heading that only says so (`only`) can't be selected.
  for (const g of groups) if (!rows[g.at].only) g.top ??= g.at;
  const tops = groups.filter((g) => g.top !== null);
  const i = rows.findIndex((r) => r.id === from);
  const to = i < 0 ? tops[0] : by < 0 ? tops.findLast((g) => g.top < i) : tops.find((g) => g.at > i);
  return to ? { id: rows[to.top].id, head: rows[to.at].id } : null;
}

// ---- the list by status

export const TODO = "by:todo";
export const DONE = "by:done";
const DOING = "by:doing";
const WENT = "by:went";
const LANDED = "by:landed";
const PARKED = "by:parked";
const BLOCKED = "by:blocked";
const GROUPS = [[ASKS, WAITING], [WENT, "Assumed"], [DOING, "In progress"], [TODO, "To do"], [BLOCKED, "Waiting on another task"], [LANDED, "Landed"], [PARKED, "Parked"], [DONE, "Done"]];
// What a task can be set to, in the order of the menu: its name, what that
// means, and the group it is in.
export const STATUSES = {
  doing: ["In progress", "", DOING],
  todo: ["To do", "", TODO],
  done: ["Done", "", DONE],
  waiting: [WAITING, "until you act", ASKS],
  landed: ["Landed", "merged, not out yet", LANDED],
  parked: ["Parked", "kept, not now", PARKED],
  dropped: ["Dropped", "decided against", DONE],
};
// Another task has to be done before this one can start. The command says which.
export const blocked = (task) => Boolean(task.blocked_by?.length);
// A status somebody set comes first: what waits can be in progress nonetheless.
export const groupOf = (task) => (waits(task) ? ASKS : isAsked(task) ? WENT : task.status === "todo" && blocked(task) ? BLOCKED : STATUSES[task.status][2]);
// The status a task gets in a group. Where a question goes is up to its answer.
export const INTO = { [ASKS]: "waiting", [DOING]: "doing", [TODO]: "todo", [LANDED]: "landed", [PARKED]: "parked", [DONE]: "done" };
// Groups for what you are through with, for now or for good.
export const ASIDE = new Set([LANDED, PARKED, DONE]);
const FEW = 5; // finished ones, until all are asked for

// One flat list of what can be acted on: something to do comes when all under it
// is finished, and of nested tasks in progress only the deepest one does. What
// was finished along with its parent isn't listed either, nor is what is to do
// under something parked. A filter looks at all.
// Importance carries down, a little weaker: `got` is what a task has from above.
// `space`: where new ones go, if they can.
export function statusRows(shown, { sort = "importance", heads = false, folded = new Set(), hideDone = false, allDone = false, query = "", closed = new Set(), space = null, labels = ownLabels } = {}) {
  const words = wordsOf(query);
  const finding = words.length > 0;
  const pools = new Map(GROUPS.map(([id]) => [id, []]));
  const busy = (t) => t.kids.some((k) => !isDone(k) && (k.status === "doing" || waits(k) || busy(k)));
  const listed = { [DOING]: (t) => !busy(t), [TODO]: (t) => t.kids.every(isDone), [DONE]: (_t, parent) => !parent || !isDone(parent) };
  for (const s of shown) {
    const gone = closed.has(s.id);
    const walk = (tasks, parent, above, later) => tasks.forEach((task) => {
      const group = groupOf(task);
      const asks = group === ASKS || group === WENT;
      const own = task.importance;
      const has = own === "normal" ? above : own;
      if (finding ? matches(task, words, labels(task)) : !(later && (group === TODO || group === BLOCKED)) && (listed[group]?.(task, parent) ?? true)) {
        const when = group === DONE ? task.finished ?? task.changed : sort === "created" || (asks && sort === "importance") ? task.created : task.changed;
        pools.get(group).push({
          kind: "task", id: task.id, task, space: s.id, gone, group, depth: 0, kids: 0, open: false, hit: finding, when, where: placeOf(heads && s, parent),
          got: has !== own && !asks && group !== DONE ? has : null, rank: own === "high" ? 0 : has === "high" ? 1 : has === "low" ? 3 : 2,
        });
      }
      walk(task.kids, task, has, later || group === PARKED);
    });
    walk(s.tasks, null, "normal", false);
  }
  const latest = LATEST[sort];
  const by = {
    [DONE]: (a, b) => b.when - a.when,
    ask: (a, b) => a.gone - b.gone || (latest ?? sooner)(a.task, b.task),
    task: (a, b) => a.gone - b.gone || (latest ? 0 : a.rank - b.rank) || (latest ?? LATEST.changed)(a.task, b.task),
  };
  for (const [id, pool] of pools) pool.sort(id === DONE ? by[DONE] : id === ASKS || id === WENT ? by.ask : by.task);
  const hidden = (id) => id === DONE && hideDone && !finding;
  if (![...pools].some(([id, pool]) => pool.length && !hidden(id))) return [];
  const rows = [];
  for (const [id, name] of GROUPS) {
    const all = pools.get(id);
    const add = id === TODO && space && !finding;
    if (hidden(id) || (!all.length && !add)) continue;
    const open = finding || !folded.has(id);
    rows.push({ kind: id === ASKS ? ASKS : "group", id, group: id, name, depth: 0, count: all.length, kids: all.length, open });
    if (!open) continue;
    const some = id === DONE && !allDone && !finding ? all.slice(0, FEW) : all;
    rows.push(...some);
    if (some.length < all.length) rows.push({ kind: "more", id: "more", group: id, depth: 0, count: all.length - some.length, kids: 0 });
    if (add) rows.push({ kind: "add", id: "add", group: id, space, depth: 0, kids: 0, only: true });
  }
  return lines(rows);
}

// ---- what is new: added by an agent and not looked at yet. The command says which tasks those are.

// All of it, this project's first and the latest first. `seen` is one that was
// looked at just now and keeps its mark until you move on: { id, by, at }.
export function newTasks(spaces, here, seen = null) {
  const mine = new Set(project(spaces, here).map((s) => s.id));
  const out = [];
  for (const space of spaces) {
    each(space.tasks, (task) => {
      const mark = task.new ?? (task.id === seen?.id ? seen : null);
      if (mark) out.push({ id: task.id, task, space, by: mark.by, at: mark.at });
    });
  }
  return out.sort((a, b) => mine.has(b.space.id) - mine.has(a.space.id) || b.at - a.at);
}

// The rows that get a ring: for each new task that isn't listed, the nearest row
// above it that is. By status that is the heading of its group.
export function ringed(rows, spaces, ids, { flat = false } = {}) {
  const listed = new Set(rows.map((r) => r.id));
  const shut = rows.some((r) => r.id === ASKS && !r.open);
  const out = new Set();
  const walk = (tasks, above) => {
    for (const task of tasks) {
      // What waits on you is listed under a heading of its own.
      const up = flat ? groupOf(task) : shut && waits(task) ? ASKS : above;
      if (ids.has(task.id) && !listed.has(task.id) && listed.has(up)) out.add(up);
      walk(task.kids, listed.has(task.id) ? task.id : up);
    }
  };
  for (const space of spaces) walk(space.tasks, listed.has(space.id) ? space.id : null);
  return out;
}

// ---- the plan

// Rows of a plan and tasks share one list, so a row's id says what it is, and
// which project's plan it is in. `top` is the id of that project's top space.
export const planId = (top, key) => `plan:${top}:${key}`;
export function planKey(id) {
  const m = /^plan:([^:]+):(.+)$/.exec(id ?? "");
  return m && { top: m[1], key: m[2] };
}

// Where a project's plan may be: the folders of its spaces, its top one first.
// Those on other machines can't be read from here.
export function planFolders(members, live) {
  const at = new Map(live.filter((s) => !s.machine && s.folder).map((s) => [s.id, s.folder]));
  return [...new Set(members.map((s) => at.get(s.herdr)).filter(Boolean))];
}

// What `herdbook plan` printed, with a way to find a row: its key gives
// { item, group, up }. A file without a single row is no plan.
export function planFrom({ id, file, branch, groups }) {
  const index = new Map();
  const walk = (group, up) => (row) => {
    const item = { needs: [], labels: [], kids: [], gist: "", ...row };
    index.set(item.key, { item, group, up });
    item.kids = item.kids.map(walk(group, item));
    return item;
  };
  const all = (groups ?? []).map((g) => {
    const group = { above: [], ...g };
    index.set(group.key, { item: group, group, up: null });
    group.rows = group.rows.map(walk(group, null));
    return group;
  });
  return { id, file, branch, index, groups: all.some((g) => g.rows.length) ? all : null };
}

// Finished, with everything under it.
export const over = (row) => row.done && row.kids.every(over);

export function planCount(rows) {
  let open = 0;
  let finished = 0;
  each(rows, (r) => { if (r.done) finished++; else open++; });
  return { open, finished };
}

// Finished rows only show with `all`, or when they lead to an open one. The
// filter looks through all of them.
export function planRows({ groups }, top, { folded = new Set(), all = false, query = "" } = {}) {
  const words = wordsOf(query);
  const hit = (r) => byLabel(words, r.labels) || words.every((w) => [r.title, r.id ?? "", ...r.labels].some((x) => x.toLowerCase().includes(w)));
  const keep = (r) => (words.length ? hit(r) || r.kids.some(keep) : all || !over(r));
  const rows = [];
  for (const group of groups) {
    const first = group.rows.filter(keep);
    if (!first.length) continue;
    const id = planId(top, group.key);
    const open = words.length > 0 || !folded.has(id);
    rows.push({ kind: "head", id, item: group, depth: 0, count: planCount(group.rows).open, kids: first.length, open });
    const put = (items, depth) => items.forEach((item) => {
      const id = planId(top, item.key);
      const kids = item.kids.filter(keep);
      const open = kids.length > 0 && (words.length > 0 || !folded.has(id));
      rows.push({ kind: "plan", id, item, depth, kids: kids.length, open });
      if (open) put(kids, depth + 1);
    });
    if (open) put(first, 0);
  }
  return lines(rows);
}

// The open rows it waits for. One that isn't in the plan any more holds up
// nothing.
export const waitsFor = (plan, item) => (item.needs ?? []).filter((key) => plan.index.get(key)?.item.done === false);

// What is new since the plan was last read: what got finished, and what can
// start because of it. null: nothing.
export function planNews(was, now) {
  const done = [];
  const ready = [];
  for (const [key, { item }] of now.index) {
    const before = was.index.get(key)?.item;
    if (item.done && before?.done === false) done.push(item);
    if (item.done === false && !waitsFor(now, item).length && before && waitsFor(was, before).length) ready.push(item);
  }
  if (!done.length) return null;
  const name = (r) => r.id ?? `“${r.title}”`;
  const more = ready.length > 2 ? `. ${ready.length} rows can start` : ready.length ? `. ${ready.map(name).join(" and ")} can start` : "";
  return `${done.length === 1 ? `${name(done[0])} is` : `${done.length} rows are`} finished in the plan${more}`;
}

// ---- typing a new task

// A draft is where the new task will go: { space, parent, after }, after a task
// or else the last one under its parent. Here it gets its row.
export function withDraft(rows, draft) {
  if (!draft) return rows;
  if (rows[0]?.group) {
    // By status, it is at the end of what is to do, until it is sorted in.
    const row = { kind: "draft", id: "draft", space: draft.space, group: TODO, depth: 0, kids: 0 };
    const last = rows.findLastIndex((r) => r.group === TODO);
    const past = rows.findIndex((r) => r.group === DONE);
    const at = last >= 0 ? (rows[last].kind === "add" ? last : last + 1) : past >= 0 ? past : rows.length;
    return lines([...rows.slice(0, at), row, ...rows.slice(at).filter((r) => r.kind !== "add")]);
  }
  const anchor = rows.findIndex((r) => r.kind === "task" && r.id === (draft.after ?? draft.parent));
  const depth = anchor < 0 ? 0 : rows[anchor].depth + (draft.after ? 0 : 1);
  let i = anchor + 1;
  if (anchor >= 0) while (rows[i]?.kind === "task" && rows[i].depth > rows[anchor].depth) i++;
  else i = rows.findLastIndex((r) => r.space === draft.space) + 1;
  const row = { kind: "draft", id: "draft", space: draft.space, depth, kids: 0 };
  return lines([...rows.slice(0, i).map((r) => ({ ...r })), row, ...rows.slice(i)]);
}

// Shows a task where its draft was, before the command has saved it.
export function putTask(spaces, { space, parent, after }, id, title, body = null) {
  const up = parent ? find(spaces, parent)?.task : null;
  const list = up?.kids ?? spaces.find((s) => s.id === space)?.tasks;
  const now = Date.now();
  const task = { id, title, body, created: now, changed: now, status: "todo", assignee: null, importance: "normal", kids: [] };
  const at = list?.findIndex((t) => t.id === after) ?? -1;
  list?.splice(at < 0 ? list.length : at + 1, 0, task);
  return [...spaces];
}

// ---- what is kept while the list's computer is away, see away.js

// The list as it will be with what was written since. `settled` says where a new
// task goes by now.
export function withKept(spaces, kept, settled = (draft) => draft) {
  let all = [...spaces];
  for (const { kind, why, id, draft, title, text } of kept) {
    if (why) continue; // the list didn't want it
    if (kind === "add") all = putTask(all, settled(draft), id, title, text ?? null);
    const task = kind === "edit" && find(all, id)?.task;
    if (task) Object.assign(task, title === undefined ? {} : { title }, text === undefined ? {} : { body: text || null });
  }
  return all;
}

// A new task may have arrived though its computer didn't say so any more. Its
// clock can be another one.
export function savedSince(spaces, { space, parent }, { title, at }) {
  const among = parent ? find(spaces, parent)?.task.kids : spaces.find((s) => s.id === space)?.tasks;
  return among?.find((t) => t.title === title && !t.id.startsWith("new-") && t.created > at - 300_000)?.id ?? null;
}

// ---- arranging

// `away`: which tasks aren't shown where they are kept, in this and the next ones.
export function nestDraft(spaces, draft, how, away = waits) {
  const { space, parent, after } = draft;
  if (how === "unnest") return parent ? { space, parent: find(spaces, parent)?.parent?.id ?? null, after: parent } : draft;
  const above = after ?? (parent ? find(spaces, parent)?.task.kids : spaces.find((s) => s.id === space)?.tasks)?.findLast((t) => !away(t))?.id;
  return above ? { space, parent: above, after: null } : draft;
}

export function addArgs({ space, parent, after }, title, text) {
  const place = after ? ["add", "--after", after] : parent ? ["add", "--under", parent] : ["--space", space, "add"];
  return [...place, ...(text ? [`--text=${text}`] : []), "--", title];
}

// The text that can be written below a title in the list, or null. A question
// says there who asks. A long text, or one with pictures, needs the pane.
export function brief({ ask, body }) {
  const text = body ?? "";
  return ask || text.length > 400 || text.split("\n").length > 6 || pieces(text).some((p) => p.file) ? null : text;
}

// The text without the line that ⌘↩ has just started in it, which an editor
// indents like the one above. `was`: what it said before, `at`: where the cursor
// is.
export function unbroken(text, at, was) {
  const started = /\n[ \t]*$/.exec(text.slice(0, at))?.[0] ?? "";
  const before = text.slice(0, at - started.length) + text.slice(at);
  return started && was.includes(before) ? before : text;
}

// Letters that take the room of two.
const WIDE = /[\u1100-\u115f\u2e80-\ua4cf\uac00-\ud7a3\uf900-\ufaff\ufe30-\ufe4f\uff00-\uff60\uffe0-\uffe6]|\p{Emoji_Presentation}/gu;

// The rows that `text` takes where it wraps at `cols` letters, counted up to
// `most`. No more of it is read than fills those, however long it is.
export function rowsIn(text, cols, most) {
  let rows = 0;
  for (let at = 0; at <= text.length && rows < most; ) {
    let end = text.indexOf("\n", at);
    if (end < 0) end = text.length;
    let used = 0;
    rows++;
    // A word that doesn't fit starts the next row, and one too long is cut.
    for (const word of text.slice(at, Math.min(end, at + cols * most)).split(/(?<= )/)) {
      const wide = word.length + (word.match(WIDE)?.length ?? 0) + 3 * (word.split("\t").length - 1);
      if (used && used + wide > cols) { rows++; used = 0; }
      for (used += wide; used > cols; used -= cols) rows++;
    }
    at = end + 1;
  }
  return Math.min(rows, most);
}

// Where a release would land. `i`: the row under the pointer, `frac`: how far
// down it, 0 to 1, `want`: the depth its sideways place asks for, `moving`: the
// ids that are being dragged. Into a row, or on a line below row `after`. Never
// among what waits on you: that sorts itself.
export function landing(rows, i, frac, want, moving, space) {
  const apart = (row) => row?.asks || row?.kind === ASKS;
  if (apart(rows[i])) return null;
  const still = (j) => j >= 0 && j < rows.length && !moving.has(rows[j].id) && !apart(rows[j]);
  const prev = (j) => { while (j >= 0 && !still(j)) j--; return j; };
  const next = (j) => { while (j < rows.length && !still(j)) j++; return j; };
  const top = (s, after) => {
    const first = rows.findIndex((r, j) => j > after && r.kind === "task" && r.space === s && r.depth === 0 && still(j));
    return { mode: "line", space: s, parent: null, before: first < 0 ? null : rows[first].id, depth: 0, after };
  };
  const row = rows[i];
  if (!row) return space ? top(space, -1) : null;
  let a;
  let b;
  if (!still(i)) {
    a = prev(i);
    b = next(i);
  } else if (row.kind === "space") {
    if (!(frac < 0.3 && prev(i - 1) >= 0)) return top(row.space, i);
    a = prev(i - 1);
    b = i;
  } else if (frac >= 0.3 && frac <= 0.7) {
    return { mode: "into", space: row.space, parent: row.id, before: null, row: i };
  } else if (frac < 0.3) {
    a = prev(i - 1);
    b = i;
  } else {
    a = i;
    b = next(i + 1);
  }
  const above = rows[a];
  if (!above) return top(row.space, -1);
  if (above.kind === "space") return top(above.space, a);
  const below = rows[b]?.kind === "task" && rows[b].space === above.space ? rows[b] : null;
  const least = below ? below.depth : 0;
  // Not inside something folded: you would lose sight of it.
  const most = above.kids && !above.open ? above.depth : above.depth + 1;
  const depth = Math.max(least, Math.min(most, want));
  let p = a;
  while (depth > 0 && p >= 0 && !(rows[p].kind === "task" && rows[p].depth === depth - 1 && still(p))) p--;
  return { mode: "line", space: above.space, parent: depth ? rows[p].id : null, before: below?.depth === depth ? below.id : null, depth, after: a };
}

// The command for a landing, or null where the task would stay in its place.
export function moveArgs(spaces, id, to, away = waits) {
  const from = find(spaces, id);
  if (!from || !to) return null;
  const siblings = to.parent ? find(spaces, to.parent)?.task.kids : spaces.find((s) => s.id === to.space)?.tasks;
  if (!siblings) return null;
  if (siblings === from.siblings && (siblings.slice(from.at + 1).find((t) => !away(t))?.id ?? null) === to.before) return null;
  if (to.before) return ["move", id, "--before", to.before];
  if (to.parent) return ["move", id, "--under", to.parent];
  return ["--space", to.space, "move", id]; // the end of its list
}

// What the keyboard's moves mean: the same as dragging, one step at a time.
export function keyMove(spaces, members, closed, id, how, away = waits) {
  const at = find(spaces, id);
  if (!at) return null;
  const { parent, space } = at;
  // Past what isn't shown there, or the task would seem to stay where it is.
  const siblings = closed.has(space) ? at.siblings : at.siblings.filter((t) => t.id === id || !away(t));
  const i = siblings.findIndex((t) => t.id === id);
  if (how === "nest") return i > 0 ? ["move", id, "--under", siblings[i - 1].id] : null;
  if (how === "unnest") return parent ? ["move", id, "--after", parent.id] : null;
  const step = how === "up" ? -1 : 1;
  const near = siblings[i + step];
  if (near) return ["move", id, how === "up" ? "--before" : "--after", near.id];
  // At the end of its list, it moves past its parent, or into the next space.
  if (parent) return ["move", id, how === "up" ? "--before" : "--after", parent.id];
  const from = members.findIndex((s) => s.id === space);
  for (let j = from + step; from >= 0 && members[j]; j += step) {
    const to = members[j];
    if (closed.has(to.id)) continue;
    const edge = how === "up" ? to.tasks.at(-1) : to.tasks[0];
    return edge ? ["move", id, how === "up" ? "--after" : "--before", edge.id] : ["--space", to.id, "move", id];
  }
  return null;
}

// The row to select when the one that was selected is no longer there.
export function nearest(before, rows, id) {
  rows = rows.filter((r) => !r.only);
  if (rows.some((r) => r.id === id)) return id;
  const ids = new Set(rows.map((r) => r.id));
  const at = before.findIndex((r) => r.id === id);
  const first = rows.find((r) => !isHead(r)) ?? rows[0];
  if (at < 0) return first?.id ?? null;
  const after = before.slice(at + 1).find((r) => ids.has(r.id));
  const ahead = before.slice(0, at).reverse().find((r) => ids.has(r.id));
  const { depth, space, group } = before[at];
  const same = (r) => r && !isHead(r) && (group ? r.group === group : r.depth === depth && r.space === space);
  return (same(after) ? after : same(ahead) ? ahead : after ?? ahead ?? first)?.id ?? null;
}

// ---- drawing only what is in view

// Drawing hundreds of rows takes longer than Herdr gives a mod for a frame.
// `heights`: of every row. Gives the rows to draw, `from` up to `to`, with
// `extra` pixels on both sides, and how much room the others take up.
export function inView(heights, offset, view, extra) {
  const sum = (a, b) => { let n = 0; for (let i = a; i < b; i++) n += heights[i]; return n; };
  let from = 0;
  let above = 0;
  while (from < heights.length - 1 && above + heights[from] < offset - extra) above += heights[from++];
  let to = from;
  for (let y = above; to < heights.length && y <= offset + view + extra; to++) y += heights[to];
  return { from, to, above, below: sum(to, heights.length) };
}

// What a decision's number takes of the first line of its title.
export const numberWidth = (task) => (task?.ask ? `#${task.ask.num}`.length * 6.5 + 12 : 0);

// How tall a row will be, until it has been measured. `room`: for its title.
export const guess = (row, room) => {
  const it = row.task ?? row.item;
  if (!it || isHead(row)) return 38;
  const lines = Math.max(1, Math.ceil((it.title.length * 6.7 + numberWidth(row.task)) / Math.max(60, room)));
  const second = row.task ? row.where || it.body || it.plan || it.ask || it.labels?.length || blocked(it) : it.id || it.gist || it.labels.length || it.needs.length;
  return 14 + lines * 18 + (second ? 17 : 0);
};

// ---- labels

export const sameLabel = (a, b) => a.toLowerCase() === b.toLowerCase();
export const hasLabel = (labels, name) => labels.some((l) => sameLabel(l, name));

// One of each, as it is written the first time: a task has its own, and one
// made from a row of the plan has the row's too.
export const allLabels = (...lists) => lists.flat().reduce((out, name) => (hasLabel(out, name) ? out : [...out, name]), []);

// What a project's labels are, the most used first. `more` are used by nothing
// in the list, such as those of the plan's rows.
export function byUse(lists, more = []) {
  const all = new Map(); // by the name without its case: [the name, how often]
  const put = (name, n) => {
    const at = all.get(name.toLowerCase());
    if (at) at[1] += n;
    else all.set(name.toLowerCase(), [name, n]);
  };
  for (const list of lists) for (const name of list) put(name, 1);
  for (const name of more) put(name, 0);
  return [...all.values()].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([name]) => name);
}

// What the menu shows for what is typed: the labels that hold it, and the typed
// one as a new label if none has that name.
export function labelChoices(known, typed) {
  const text = typed.replace(/\s+/g, " ").trim();
  return { found: known.filter((l) => l.toLowerCase().includes(text.toLowerCase())), make: text && !hasLabel(known, text) ? text : null };
}

// As many labels as fit into `room` px, and how many don't. A letter is about
// 6 px wide at this size. One is always there, however narrow it gets.
export const PILL = 90; // none is wider: a long one is cut
export function fitLabels(labels, room) {
  const wide = (name) => Math.min(PILL, [...name].length * 6 + 14);
  let used = 0;
  let n = 0;
  for (; n < labels.length; n++) {
    const count = n + 1 < labels.length ? 26 : 0; // it needs room too
    if (n && used + wide(labels[n]) + count > room) break;
    used += wide(labels[n]) + 4;
  }
  return { shown: labels.slice(0, n), rest: labels.slice(n) };
}

// ---- waiting for another task

// Who waited in the list `was` and can start in `now`: what is at the foot says
// so. null: nobody.
export function canStart(was, now) {
  const held = new Set();
  for (const s of was) each(s.tasks, (task) => { if (blocked(task)) held.add(task.id); });
  if (!held.size) return null;
  const free = [];
  for (const s of now) each(s.tasks, (task) => { if (held.has(task.id) && !blocked(task) && !isDone(task)) free.push(task); });
  if (!free.length) return null;
  return free.length > 2 ? `${free.length} tasks can start` : `${free.map((t) => `“${cut(t.title, 32)}”`).join(" and ")} can start`;
}

// What the task `id` could wait for, those nearby first: its siblings, its
// space, its project (`near`: the ids of those spaces), the rest. Open tasks,
// but not itself, what it is part of, what is part of it, or what would make a
// circle. The command refuses those too, see src/waits.rs.
export function couldWait(all, id, near) {
  const me = all.get(id);
  const under = (a, b) => { for (let at = all.get(a)?.parent; at; at = all.get(at.id)?.parent) if (at.id === b) return true; return false; };
  const waiting = new Map(); // by what is waited for
  for (const { task } of all.values()) {
    for (const other of task.waits_for ?? []) if (!under(task.id, other) && !under(other, task.id)) waiting.set(other, [...(waiting.get(other) ?? []), task.id]);
  }
  const after = new Set(); // what can't be finished before this one is
  const next = [id];
  while (next.length) {
    const x = next.pop();
    if (after.has(x)) continue;
    after.add(x);
    const up = all.get(x)?.parent;
    if (up) next.push(up.id);
    next.push(...(waiting.get(x) ?? []));
  }
  const rank = (at) => (at.space !== me.space ? (near.has(at.space) ? 2 : 3) : at.parent?.id === me.parent?.id ? 0 : 1);
  return [...all.values()].filter(({ task }) => !isDone(task) && !after.has(task.id) && !under(task.id, id)).sort((a, b) => rank(a) - rank(b));
}

// Those of `tasks` that have every typed word in the title, or are called so:
// "#12" or "k3f".
export function taskChoices(tasks, typed) {
  const words = wordsOf(typed);
  return tasks.filter(({ task }) => words.every((w) => task.title.toLowerCase().includes(w) || [task.id, task.ask && String(task.ask.num)].includes(w.replace(/^[#^]/, ""))));
}

// ---- back and forward

// Leaving `from` for somewhere else ends what was ahead, as in a browser.
export function visit(trail, from) {
  trail.past = [...trail.past.slice(-49), from];
  trail.future = [];
}

// Steps over places that are gone.
export function travel(trail, from, to, exists) {
  const [out, into] = to === "back" ? [trail.past, trail.future] : [trail.future, trail.past];
  while (out.length) {
    const place = out.pop();
    if (!exists(place)) continue;
    into.push(from);
    return place;
  }
  return null;
}

// ---- colors

// "#rrggbb", also from "#rgb" or a color with an alpha.
const solid = (hex) => (hex.length < 7 ? hex.replace(/[^#]/g, "$&$&") : hex).slice(0, 7);
export const fade = (color, alpha) => solid(color) + alpha;
const light = (hex) => [1, 3, 5].map((i) => parseInt(solid(hex).slice(i, i + 2), 16) / 255)
  .reduce((sum, c, i) => sum + [0.2126, 0.7152, 0.0722][i] * (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4), 0);
const contrast = (a, b) => (Math.max(light(a), light(b)) + 0.05) / (Math.min(light(a), light(b)) + 0.05);
// A theme says itself whether it is dark, but one of a person's own may say no
// with a black background. So this goes by the color.
export const isDark = (back) => contrast(back, "#ffffff") > contrast(back, "#000000");
// The one of these colors that reads best on `back`.
export const readable = (back, ...colors) => colors.reduce((best, c) => (contrast(back, c) > contrast(back, best) ? c : best));

// ---- words

export function ago(at, now) {
  const s = Math.max(0, Math.round((now - at) / 1000));
  if (s < 60) return "just now";
  const units = [["minute", 60], ["hour", 3600], ["day", 86400], ["month", 2629800], ["year", 31557600]];
  const [name, size] = units.findLast(([, size]) => s >= size);
  const n = Math.floor(s / size);
  return `${n} ${name}${n > 1 ? "s" : ""} ago`;
}

// The same in a few letters, for a row: "5m", "3h", "2d".
export function age(at, now) {
  const s = Math.max(0, Math.round((now - at) / 1000));
  if (s < 60) return "now";
  const [name, size] = [["m", 60], ["h", 3600], ["d", 86400], ["mo", 2629800], ["y", 31557600]].findLast(([, size]) => s >= size);
  return `${Math.floor(s / size)}${name}`;
}

// "Finish “X”" happened: "Finished “X”".
const PAST = { Add: "Added", Finish: "Finished", Start: "Started", Stop: "Stopped", Reopen: "Reopened", Park: "Parked", Drop: "Dropped", Edit: "Changed", Assign: "Assigned", Make: "Made", Move: "Moved", Delete: "Deleted", Ask: "Asked", Answer: "Answered", Keep: "Kept", Label: "Labeled", Take: "Took", Go: "Went", Tick: "Ticked", Untick: "Unticked", Remove: "Removed", Clear: "Cleared" };
export const past = (label) => label.replace(/^Change (the|what)/, "Changed $1").replace(/^\w+/, (w) => PAST[w] ?? w);

// What an agent goes by: its space, "/", and the name of its pane, else of its
// tab, else its app. The command must agree: `agent_name` in src/herdr.rs.
const spaced = (text) => (text ?? "").replace(/[\s\p{Cc}]+/gu, " ").trim();
export function agentName({ space_name, pane_name, tab_name, app }) {
  // A tab that nobody named is called by its place: a number is no name.
  const tab = spaced(tab_name);
  return `${spaced(space_name)}/${spaced(pane_name) || (/^\d*$/.test(tab) ? "" : tab) || spaced(app ?? "agent")}`;
}

// "auth/builder" is the builder in the space auth. The names of spaces and tabs
// may hold " / ": the slash between the two has no blank beside it.
const PARTS = /^(.*?\S)\/(\S.*)$/;
export const spaceIn = (who) => PARTS.exec(who)?.[1] ?? who;
export const short = (who) => (who === "you" ? "You" : PARTS.exec(who)?.[2] ?? who);
// The same on a page that has said which space it is about.
export const local = (who, space) => (who.startsWith(`${space}/`) ? who.slice(space.length + 1) : who);
export const initial = (who) => ([...short(who)][0] ?? "?").toUpperCase();

// ---- pictures

// Only a copy that the command made and named is ever drawn: see pictures.rs.
const KEPT = "[0-9a-f]{16}-(\\d{1,5})x(\\d{1,5})\\.(?:png|jpg)";
const MOVIE = "[0-9a-f]{16}\\.(?:mp4|page)"; // or a page. Neither can be drawn, so its still is
const CAPTION = "((?:(?!\\]\\().)*)";
const shown = new RegExp(`!\\[${CAPTION}\\]\\((?:(${KEPT})\\)|(${MOVIE})\\)\\{still=(${KEPT})\\})`, "g");
const named = new RegExp(`^${KEPT}$`);
const film = new RegExp(`^${MOVIE}$`);
const captions = new RegExp(`!\\[${CAPTION}\\]\\([^)]*\\)(?:\\{still=[^}]*\\})?`, "g");

const isPage = (movie) => Boolean(movie?.endsWith(".page"));
export const kindOf = ({ movie }) => (isPage(movie) ? "Page" : movie ? "Movie" : "Picture");
// What a click on one does that can't show here, and its icon.
export const opening = (movie) => (isPage(movie) ? { does: "Open in the browser", sign: "open" } : { does: "Play in the browser", sign: "play" });

export function pictureOf(file, label = "", movie = null) {
  const size = named.exec(file ?? "");
  return size && { file, label: label.trim(), width: Number(size[1]), height: Number(size[2]), ...(film.test(movie ?? "") ? { movie } : {}) };
}

// A text in the order it is drawn: pieces of Markdown, and pictures. One with a
// line of its own comes right there. Any other comes after its paragraph, list
// or table, with its caption left in its place.
export function pieces(body) {
  const out = [];
  let text = [];
  let waiting = [];
  let fence = null;
  const flush = () => {
    if (text.some((l) => l.trim())) out.push(text.join("\n").replace(/^\n+|\s+$/g, ""));
    out.push(...waiting);
    text = [];
    waiting = [];
  };
  for (const line of (body ?? "").split("\n")) {
    const mark = /^\s*(```|~~~)/.exec(line)?.[1];
    if (mark && (!fence || fence === mark)) fence = fence ? null : mark;
    const here = fence || mark ? [] : [...line.matchAll(shown)].map(([, label, file, , , movie, still]) => pictureOf(file ?? still, label, movie));
    const rest = here.length ? line.replace(shown, "$1") : line;
    const alone = here.length && !line.replace(shown, "").trim();
    if (alone || (!fence && !line.trim() && waiting.length)) flush();
    if (alone) out.push(...here);
    else {
      text.push(rest);
      waiting.push(...here);
    }
  }
  flush();
  return out;
}

// A line, or several, less the room it has in front as part of a list.
const outdent = (line, by) => {
  let i = 0;
  for (let left = by; left > 0 && /[ \t]/.test(line[i] ?? ""); i++) left -= line[i] === "\t" ? 4 : 1;
  return line.slice(i);
};

// Where the check is by now that said this, or -1. The command looks for it in
// the same way: `find` in src/checks.rs.
export function checkAt(checks, n, says) {
  const same = (checks ?? []).flatMap((c, i) => (c.text === says ? [i] : []));
  return same.length === 1 ? same[0] : same.includes(n) ? n : -1;
}

// A text in the parts it is drawn in, when it has checks: each check by itself,
// each heading that has some right below it, and what is written between them.
// Which lines are checks, only the command says.
export function portions(body, checks) {
  if (!checks?.length) return [{ text: body }];
  const lines = body.split("\n");
  const heads = new Map();
  for (const { head } of checks) if (head !== undefined) heads.set(head, null);
  const out = [];
  let from = 0;
  const put = (to) => {
    let some = lines.slice(from, to);
    // What goes on below a nested check is still indented, and four blanks would
    // make code of it.
    const on = out.at(-1)?.check ? some.findIndex((l) => l.trim() && !/^\s/.test(l)) : 0;
    const inner = some.slice(0, on < 0 ? undefined : on).filter((l) => l.trim());
    const by = Math.min(...inner.map((l) => /^\s*/.exec(l)[0].replace(/\t/g, "    ").length));
    if (inner.length) some = some.map((l, i) => (on < 0 || i < on ? outdent(l, by) : l));
    const text = some.join("\n").replace(/^(?:\s*\n)+|\s+$/g, "");
    if (text) out.push({ text });
    from = to;
  };
  const write = (to) => {
    for (let i = from; i < to; i++) {
      if (!heads.has(i)) continue;
      put(i);
      const under = checks.filter((c) => c.head === i);
      out.push({ text: lines[i].trim(), head: true, checks: under });
      from = i + 1;
    }
    put(to);
  };
  checks.forEach((check, n) => {
    write(check.line);
    // A picture in its line comes below it, with its caption left in its place.
    const own = check.text.match(shown) ?? [];
    const said = (from, to) => lines.slice(from, to).map((l) => outdent(l, check.inside));
    const tidy = (some) => some.join("\n").replace(/^(?:\s*\n)+|\s+$/g, "");
    const { notes = [] } = check;
    const ends = [...notes.map((note) => note.line), check.end];
    const rest = [...own, ...(own.length ? [""] : []), ...said(check.line + 1, ends[0])];
    // Each note, and what the text goes on with after it.
    const more = notes.map((note, i) => ({ note, text: tidy(said(note.end, ends[i + 1])) }));
    const says = own.length ? check.text.replace(shown, "").replace(/\s+/g, " ").trim() || check.text.replace(shown, "$1").trim() : check.text;
    out.push({ check, n, says: says || "Picture", text: rest.join("\n").trimEnd(), ...(more.length ? { more } : {}) });
    from = check.end;
  });
  write(lines.length);
  return out;
}

// The size it is drawn in: as large as it is, if there is room.
export function fitted({ width, height }, room, most) {
  const k = Math.min(1, room / width, most / height);
  return { w: Math.max(1, Math.round(width * k)), h: Math.max(1, Math.round(height * k)) };
}

// The first line of a text, without its Markdown marks.
export const firstLine = (body) =>
  (body ?? "").split("\n").map((l) => l.replace(captions, "$1").replace(/\[([^\[\]]+)\]\([^\s()]+\)/g, "$1").replace(/^[\s#>*+-]+(?:\[[ xX]\]\s)?|[*_`]+/g, "").trim()).find(Boolean) ?? "";

// Takes every image apart into "!" and a link, since showing one may fetch it.
// Only the two characters that start one matter, not where it leads: whoever
// reads the address may disagree with the app about it. The space keeps code
// such as `vec! [1, 2]` right.
export const withoutImages = (body) => body.replace(/!(?=\[)/g, "! ");

// Puts what was dropped into a text, where the cursor is, and says where that is
// then. A picture shows where it stands only if it has a line of its own.
export function placed(text, { start, end }, items) {
  const [before, after] = [text.slice(0, start), text.slice(end)];
  const lines = items.length > 1 || items.some((x) => x.startsWith("!["));
  const lead = lines ? /[^\n]$/.test(before) && "\n" : /[^\s([{“"‘'/]$/.test(before) && " ";
  const trail = lines ? !after.startsWith("\n") && "\n" : /^[^\s)\]},.;:!?”"’'/]/.test(after) && " ";
  const at = [before, lead || "", items.join("\n"), trail || ""].join("");
  return { text: at + after, at: at.length };
}

// A task that is dragged goes as a path too. It is no file to attach.
export const isMention = (path) => path.includes("<herdbook task=") || /[\\/]herdbook[\\/]tasks[\\/][^\\/]+\.md$/.test(path);

// Whether there is anything in it that Markdown would change.
export const marked = (text) => /[*_`~[\]<>|\\&]|https?:|^\s*(?:#{1,6}|[-+]|\d+[.)])\s/m.test(text);

// In a note, a new line is meant as one. Markdown needs to be told.
export function asTyped(text) {
  let fence = null;
  const all = text.split("\n");
  return all.map((line, i) => {
    const mark = /^\s*(```|~~~)/.exec(line)?.[1];
    if (mark && (!fence || fence === mark)) fence = fence ? null : mark;
    return fence || mark || !line.trim() || !all[i + 1]?.trim() ? line : `${line.trimEnd()}  `;
  }).join("\n");
}

// ---- links

const PART = "[^\\s()<>\"`|\\]\\\\]*";
const FILE = "[0-9a-f]{16}_[\\w.-]+"; // the copy of a file, see files.rs
const file = new RegExp(`^${FILE}$`);
const WEB = `https?:\\/\\/${PART}(?:\\(${PART}\\)${PART})*`;
const links = new RegExp(`https?:|\\]\\(${FILE}\\)`);
// Code, a link in each of its three forms, one to a file, bold and italic.
const inline = new RegExp(["`([^`]+)`", `\\[([^\\[\\]]+)\\]\\((?:(${WEB})|(${FILE}))\\)`, `<(${WEB})>`, `(${WEB})`, "\\*\\*([^*]+)\\*\\*", "(?<!\\w)\\*([^*\\s](?:[^*]*[^*\\s])?)\\*(?!\\w)"].join("|"), "g");
// Markdown that isn't read here, and scripts that run from right to left.
const odd = /[`[\]<*|\\]|__|(?:^|\W)_\w|&#?\w+;|~~|https?:|[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufefc]/;
const item = /^( *)([-*+]|\d{1,3}[.)]) +(?=\S)/;
const LONG = 36; // letters that are kept on one line

function runs(text) {
  const out = [];
  let at = 0;
  for (const m of text.matchAll(inline)) {
    out.push({ text: text.slice(at, m.index) });
    at = m.index + m[0].length;
    const [, code, label, to, file, angled, bare, bold, italic] = m;
    const url = to ?? angled ?? bare?.replace(/[.,;:!?'*_]+$/, "");
    if (bare) at -= bare.length - url.length;
    if (file) out.push({ text: squeezed(label), name: label, file });
    else if (url) out.push({ text: label?.replace(/[`*]/g, "") ?? url, url });
    else out.push(code ? { text: code, as: "code" } : { text: bold ?? italic, as: bold ? "bold" : "italic" });
  }
  out.push({ text: text.slice(at) });
  return out.some((r) => !r.url && !r.file && r.as !== "code" && odd.test(r.text)) ? null : out;
}

// The name of a file in one piece. How it ends says what it is.
const squeezed = (name) => {
  const all = [...name];
  return all.length <= LONG ? name : `${all.slice(0, LONG - 13).join("").trimEnd()}…${all.slice(-12).join("").trimStart()}`;
};

// Long words and addresses, cut where it disturbs least.
function slices(word) {
  if (word.length <= LONG) return word ? [word] : [];
  const out = [""];
  for (const part of word.match(/[^/?&=_-]*[/?&=_-]*/g).flatMap((p) => p.match(new RegExp(`.{1,${LONG}}`, "gu")) ?? [])) {
    if (out.at(-1).length + part.length > LONG) out.push("");
    out[out.length - 1] += part;
  }
  return out.filter(Boolean);
}

// Cuts them where a line may end. What stays together is a list of runs.
function atoms(runs) {
  const out = [{ runs: [], space: false }];
  for (const run of runs) {
    let parts = run.text.replace(/\s+/g, " ").split(" ");
    // So that a short link is one thing to point at.
    if (run.file) parts = [run.text];
    else if (run.url || run.as === "code") parts = parts.filter(Boolean).reduce((all, w) => (all.length && all.at(-1).length + w.length < LONG ? [...all.slice(0, -1), `${all.at(-1)} ${w}`] : [...all, w]), []);
    parts.forEach((part, i) => {
      if (i) { out.at(-1).space = true; out.push({ runs: [], space: false }); }
      slices(part).forEach((text, j) => {
        if (j) out.push({ runs: [], space: false });
        out.at(-1).runs.push({ ...run, text });
      });
    });
  }
  return out.filter((a) => a.runs.length);
}

// A paragraph or a list with a link in it, or `any`. Null for anything else.
function linked(block, any) {
  if ((!any && !links.test(block)) || block.length > 2000 || /^ {4}|\t| {2,}\n/.test(block)) return null;
  const out = [];
  for (const line of block.split("\n")) {
    const m = item.exec(line);
    if (!m && /^\s*(?:[#>|]|={2,}\s*$|-{2,}\s*$)/.test(line)) return null;
    if (m || !out.length) out.push({ depth: m ? m[1].length >> 1 : 0, mark: m ? (/\d/.test(m[2]) ? m[2] : "•") : null, text: line.slice(m?.[0].length ?? 0) });
    else out.at(-1).text += ` ${line.trim()}`;
  }
  const read = out.map(({ text, ...line }) => ({ ...line, runs: runs(text) }));
  if (read.some((l) => !l.runs) || (!any && !read.some((l) => l.runs.some((r) => r.url || r.file)))) return null;
  return read.map(({ runs, ...line }) => ({ ...line, atoms: atoms(runs) }));
}

// The app can't tell that the pointer is on a link inside a text. So what has
// links in it is taken apart here, to be drawn word by word. The rest stays
// Markdown, and so does everything that would come out different. With `any`, what
// has no links is taken apart too: a click on it goes to what is behind it.
export function prose(text, any = false) {
  if ((!any && !links.test(text)) || /^ {0,3}\[[^\]]+\]:/m.test(text)) return [text];
  const blocks = [[]];
  let fence = null;
  for (const line of text.split("\n")) {
    const mark = /^\s*(```|~~~)/.exec(line)?.[1];
    const head = !fence && /^#{1,6} /.test(line);
    if (head || (!fence && !line.trim())) blocks.push([]);
    if (mark && (!fence || fence === mark)) fence = fence ? null : mark;
    if (fence || line.trim()) blocks.at(-1).push(line);
    if (head) blocks.push([]);
  }
  const out = [];
  const all = blocks.filter((b) => b.length).map((b) => b.join("\n"));
  all.forEach((block, i) => {
    // What is indented after it belongs to it.
    const lines = /^\s/.test(all[i + 1] ?? "") ? null : linked(block, any);
    if (lines) out.push(lines);
    else if (typeof out.at(-1) === "string") out.push(`${out.pop()}\n\n${block}`);
    else out.push(block);
  });
  return out;
}

// A text for a field to write in, with what names a copy in one piece each: its
// caption is all that a person has to see of it, and one key takes it away.
export function chipped(text) {
  const all = new RegExp(`${shown.source}|\\[[^\\[\\]]+\\]\\(${FILE}\\)`, "g");
  const tokens = [...text.matchAll(all)].map((m, i) => {
    const [it] = m;
    const [one] = pieces(it);
    const label = one.file ? one.label || kindOf(one) : /^\[([^\]]+)/.exec(it)[1];
    return { range: { start: m.index, end: m.index + it.length }, token: { id: `${i}`, text: it, label: squeezed(label) } };
  });
  return tokens.length ? { text, tokens } : text;
}

export const isFile = (name) => file.test(name);

export const linksIn = (text) => [...new Set(prose(text).flatMap((part) => (typeof part === "string" ? [] : part.flatMap((l) => l.atoms.flatMap((a) => a.runs.flatMap((r) => r.url ?? []))))))];

// A task as a chat gets it: a tag like the ones Herdr puts around what agents tell
// each other. Herdr sets it in single quotes, as it would a path with spaces, and
// would take a title apart at an apostrophe. A title can't end the tag.
export const mentioned = (id, title) => `<herdbook task="${id}">${title.replace(/\p{Cc}+/gu, " ").replace(/'/g, "’").replace(/<(?=[\s/]*herdbook)/gi, "‹")}</herdbook>`;

// An address as one reads it. That it isn't encrypted stays visible.
export const address = (url) => url.replace(/^https:\/\//, "").replace(/^([^/]+)\/$/, "$1");
export const cut = (text, most) => ([...text].length > most ? `${[...text].slice(0, most).join("").trimEnd()}…` : text);

// ---- the list as text

// Where the cursor goes: after the title of the task, or else at the end.
export const titleEnd = (text, id) => {
  const at = id ? text.search(new RegExp(` *\\^${id}$`, "m")) : -1;
  return at < 0 ? text.length : at;
};

const IN_FULL = 6; // changes on a line each in a preview, the rest are counted
const NAMED = 20; // removed tasks, or notes, on a line each. Beyond that, one paragraph
const SIGNS = { added: "+", renamed: "~", moved: "→" };
const inOne = (list, join) => (list.length > NAMED ? [join(list)] : list);

// What `herdbook edit --preview` says, sorted into what is drawn: once for each
// answer, not once for each drawing. Every task that goes is named.
export const previewOf = ({ summary, changes, notes, errors, hidden, stamp }) => {
  const gone = changes.filter((c) => c.kind === "removed").map((c) => c.what);
  const rest = changes.filter((c) => c.kind !== "removed");
  const more = (list) => (list.length > IN_FULL ? [`and ${list.length - IN_FULL} more`] : []);
  return {
    summary, stamp, n: changes.length,
    errors: [...errors.slice(0, IN_FULL).map(({ line, why }) => (line ? `Line ${line}: ${why}` : why)), ...more(errors)],
    gone: inOne(gone.map((what) => `− ${what}`), () => `− Removed: ${gone.join("  ·  ")}`),
    lines: [...rest.slice(0, IN_FULL).map((c) => (SIGNS[c.kind] ? `${SIGNS[c.kind]} ${c.what}` : `${c.kind}: ${c.what}`)), ...more(rest)],
    notes: inOne(notes, (all) => all.join("  ·  ")),
    hidden: errors.length || !hidden ? null : `${hidden} finished ${hidden === 1 ? "task is" : "tasks are"} hidden, so not in the text. ${hidden === 1 ? "It stays" : "They stay"}, unless the task above is removed`,
  };
};
