// Everything the panel works out by itself, without Herdr or the command, so
// tests/panel.test.js can check it. `spaces` is what `herdbook list --all`
// prints; `live` is what Herdr says about its own spaces.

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

// The spaces of one project, its top one first, children under their parent.
// `order` is Herdr's, and closed spaces come last.
export function project(spaces, id, order = []) {
  const by = new Map(spaces.map((s) => [s.id, s]));
  let top = by.get(id);
  if (!top) return [];
  const seen = new Set([top.id]);
  while (by.has(top.parent) && !seen.has(top.parent)) {
    top = by.get(top.parent);
    seen.add(top.id);
  }
  const at = (s) => (order.includes(s.herdr) ? order.indexOf(s.herdr) : order.length);
  const out = [];
  const put = (space) => {
    if (out.includes(space)) return;
    out.push(space);
    spaces.filter((s) => s.parent === space.id).sort((a, b) => at(a) - at(b)).forEach(put);
  };
  put(top);
  return out;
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

const done = (task) => task.status === "done";

export function progress(task) {
  let all = 0;
  let finished = 0;
  each(task.kids, (t) => {
    all++;
    if (done(t)) finished++;
  });
  return { all, finished };
}

// How many tasks are left to do.
export function left(spaces) {
  let n = 0;
  for (const s of spaces) each(s.tasks, (t) => { if (!done(t)) n++; });
  return n;
}

// ---- the rows on screen

// shown: the spaces to list. heads: each gets a heading, as in a whole project.
// `through` says, for each level to the left, whether its line runs past the row.
export function rowsOf(shown, { heads = false, folded = new Set(), hideDone = false, query = "", closed = new Set() } = {}) {
  const rows = [];
  const words = wordsOf(query);
  const hit = (t) => words.every((w) => t.title.toLowerCase().includes(w) || (t.assignee ?? "").toLowerCase().includes(w));
  // While filtering, a task stays if it matches or leads to one that does.
  const keep = (t) => (words.length ? hit(t) || t.kids.some(keep) : !(hideDone && done(t)));
  for (const space of shown) {
    const gone = closed.has(space.id);
    const top = space.tasks.filter(keep);
    if (heads) {
      if ((words.length || gone) && !top.length) continue;
      const fold = !words.length && folded.has(space.id);
      rows.push({ kind: "space", id: space.id, space: space.id, name: space.name, depth: 0, count: left([space]), kids: top.length, open: !fold, gone });
      if (fold) continue;
    }
    const put = (tasks, depth) => tasks.forEach((task) => {
      const kids = task.kids.filter(keep);
      const open = kids.length > 0 && (words.length > 0 || !folded.has(task.id));
      rows.push({ kind: "task", id: task.id, space: space.id, task, depth, kids: kids.length, open, gone, hit: words.length > 0 && hit(task) });
      if (open) put(kids, depth + 1);
    });
    put(top, 0);
  }
  return lines(rows);
}

const wordsOf = (query) => query.trim().toLowerCase().split(/\s+/).filter(Boolean);

// A heading: a space among tasks, or a section of the plan.
export const isHead = (row) => row?.kind === "space" || row?.kind === "head";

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
  const hit = (r) => words.every((w) => [r.title, r.id ?? "", ...r.labels].some((x) => x.toLowerCase().includes(w)));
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
  const anchor = rows.findIndex((r) => r.kind === "task" && r.id === (draft.after ?? draft.parent));
  const depth = anchor < 0 ? 0 : rows[anchor].depth + (draft.after ? 0 : 1);
  let i = anchor + 1;
  if (anchor >= 0) while (rows[i]?.kind === "task" && rows[i].depth > rows[anchor].depth) i++;
  else i = rows.findLastIndex((r) => r.space === draft.space) + 1;
  const row = { kind: "draft", id: "draft", space: draft.space, depth, kids: 0 };
  return lines([...rows.slice(0, i).map((r) => ({ ...r })), row, ...rows.slice(i)]);
}

// Shows a task where its draft was, before the command has saved it.
export function putTask(spaces, { space, parent, after }, id, title) {
  const up = parent ? find(spaces, parent)?.task : null;
  const list = up?.kids ?? spaces.find((s) => s.id === space)?.tasks;
  const task = { id, title, body: null, status: "todo", assignee: null, importance: "normal", kids: [] };
  const at = list?.findIndex((t) => t.id === after) ?? -1;
  list?.splice(at < 0 ? list.length : at + 1, 0, task);
  return [...spaces];
}

export function nestDraft(spaces, draft, how) {
  const { space, parent, after } = draft;
  if (how === "unnest") return parent ? { space, parent: find(spaces, parent)?.parent?.id ?? null, after: parent } : draft;
  const above = after ?? (parent ? find(spaces, parent)?.task.kids : spaces.find((s) => s.id === space)?.tasks)?.at(-1)?.id;
  return above ? { space, parent: above, after: null } : draft;
}

export function addArgs({ space, parent, after }, title) {
  const place = after ? ["add", "--after", after] : parent ? ["add", "--under", parent] : ["--space", space, "add"];
  return [...place, "--", title];
}

// Where a release would land. `i`: the row under the pointer, `frac`: how far
// down it, 0 to 1, `want`: the depth its sideways place asks for, `moving`: the
// ids that are being dragged. Into a row, or on a line below row `after`.
export function landing(rows, i, frac, want, moving, space) {
  const still = (j) => j >= 0 && j < rows.length && !moving.has(rows[j].id);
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
export function moveArgs(spaces, id, to) {
  const from = find(spaces, id);
  if (!from || !to) return null;
  const siblings = to.parent ? find(spaces, to.parent)?.task.kids : spaces.find((s) => s.id === to.space)?.tasks;
  if (!siblings) return null;
  if (siblings === from.siblings && (siblings[from.at + 1]?.id ?? null) === to.before) return null;
  if (to.before) return ["move", id, "--before", to.before];
  if (to.parent) return ["move", id, "--under", to.parent];
  return ["--space", to.space, "move", id]; // the end of its list
}

// What the keyboard's moves mean: the same as dragging, one step at a time.
export function keyMove(spaces, members, closed, id, how) {
  const at = find(spaces, id);
  if (!at) return null;
  const { siblings, parent, space } = at;
  if (how === "nest") return at.at > 0 ? ["move", id, "--under", siblings[at.at - 1].id] : null;
  if (how === "unnest") return parent ? ["move", id, "--after", parent.id] : null;
  const step = how === "up" ? -1 : 1;
  const near = siblings[at.at + step];
  if (near) return ["move", id, how === "up" ? "--before" : "--after", near.id];
  // At the end of its list, it moves past its parent, or into the next space.
  if (parent) return ["move", id, how === "up" ? "--before" : "--after", parent.id];
  const i = members.findIndex((s) => s.id === space);
  for (let j = i + step; i >= 0 && members[j]; j += step) {
    const to = members[j];
    if (closed.has(to.id)) continue;
    const edge = how === "up" ? to.tasks.at(-1) : to.tasks[0];
    return edge ? ["move", id, how === "up" ? "--after" : "--before", edge.id] : ["--space", to.id, "move", id];
  }
  return null;
}

// The row to select when the one that was selected is no longer there.
export function nearest(before, rows, id) {
  if (rows.some((r) => r.id === id)) return id;
  const ids = new Set(rows.map((r) => r.id));
  const at = before.findIndex((r) => r.id === id);
  const first = rows.find((r) => !isHead(r)) ?? rows[0];
  if (at < 0) return first?.id ?? null;
  const after = before.slice(at + 1).find((r) => ids.has(r.id));
  const ahead = before.slice(0, at).reverse().find((r) => ids.has(r.id));
  const same = (r) => r && !isHead(r) && r.depth === before[at].depth && r.space === before[at].space;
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

// How tall a row will be, until it has been measured. `room`: for its title.
export const guess = (row, room) => {
  const it = row.task ?? row.item;
  if (!it || isHead(row)) return 38;
  const lines = Math.max(1, Math.ceil((it.title.length * 6.7) / Math.max(60, room)));
  const second = row.task ? it.body || it.plan : it.id || it.gist || it.labels.length || it.needs.length;
  return 14 + lines * 18 + (second ? 17 : 0);
};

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

// ---- words

export function ago(at, now) {
  const s = Math.max(0, Math.round((now - at) / 1000));
  if (s < 60) return "just now";
  const units = [["minute", 60], ["hour", 3600], ["day", 86400], ["month", 2629800], ["year", 31557600]];
  const [name, size] = units.findLast(([, size]) => s >= size);
  const n = Math.floor(s / size);
  return `${n} ${name}${n > 1 ? "s" : ""} ago`;
}

// "Finish “X”" happened: "Finished “X”".
const PAST = { Add: "Added", Finish: "Finished", Start: "Started", Stop: "Stopped", Reopen: "Reopened", Edit: "Changed", Assign: "Assigned", Make: "Made", Move: "Moved", Delete: "Deleted" };
export const past = (label) => label.replace(/^\w+/, (w) => PAST[w] ?? w);

// "auth/builder" is the builder in the space auth.
export const initial = (who) => ([...(who === "you" ? "Y" : who.split("/").pop())][0] ?? "?").toUpperCase();

// The first line of a text, without its Markdown marks.
export const firstLine = (body) =>
  (body ?? "").split("\n").map((l) => l.replace(/^[\s#>*+-]+|[*_`]+/g, "").trim()).find(Boolean) ?? "";

// Takes every image apart into "!" and a link, since showing one may fetch it.
// Only the two characters that start one matter, not where it leads: whoever
// reads the address may disagree with the app about it. The space keeps code
// such as `vec! [1, 2]` right.
export const withoutImages = (body) => body.replace(/!(?=\[)/g, "! ");
