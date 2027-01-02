// The pane beside an agent: one task, or one row of the plan, with everything
// there is to read and to decide. It shows what is selected in the list, and
// what belongs to the list it passes on. Everything else it does as the list
// does: panel.js is a copy of that mod's main.js, made by scripts/panel.sh.
import { div } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import { focused, panes, run, shared, theme } from "herdr";
import Herdbook, { HISTORY, NAME, READER } from "./panel.js";
import { planKey } from "./lib.js";

const WIDTH = 440;
const NAMES = /^(Task|Plan|History|Decision #\d+)$/; // what it calls itself. Any other name is yours.
const PASSED_ON = ["up", "down", "j", "k", "n", "u", "shift-u", "o", "x", "z", "[", "]", "{", "}"]; // keys that are about the list

// What the pane of each tab shows.
const opened = () => { try { return JSON.parse(localStorage.getItem("opened")) ?? {}; } catch { return {}; } };

export default class Reader extends Herdbook {
  init(props, cx) {
    super.init(props, cx);
    this.synced = ""; // telling which spaces there are is up to the list
    this.stale = true;
  }

  tick(cx) {
    if (this.stale && !this.error) this.read(cx);
    // Other tabs have a list of their own.
    const { tab, id } = shared(`${NAME}.open`) ?? {};
    if (id && tab === this.tab()) this.wanted = id;
    // The list has told only the last tab's pane. After a restart the others
    // go by what they showed.
    else if (this.wanted === undefined && this.tab()) this.wanted = opened()[this.tab()] ?? null;
    const { place } = this;
    const plan = planKey(this.wanted);
    const space = plan?.top ?? this.get(this.wanted)?.space;
    if (space && this.spaces?.some((s) => s.id === space)) {
      Object.assign(place, { space, scope: plan ? "plan" : "space" });
      this.checkPlans(cx);
    }
    const { open } = place;
    place.open = this.spaces && this.wanted && this.there(this.wanted) ? this.wanted : null;
    if (place.open !== open) this.menu = null; // it was about the other one
    this.picked(cx);
    if (place.open === HISTORY) this.historyTick(cx);
    this.fill(cx);
    this.wholeTick(cx);
    this.entitle();
    this.remember(cx);
    this.previewed(cx);
    this.rest(cx, this.list.is_focused() ? place.open : null);
    this.share(cx, "writing", Boolean(this.writing)); // nothing may take its place then
  }

  remember(cx) {
    const { open } = this.place;
    const tab = this.tab();
    if (!open || open === HISTORY || !tab || open === this.noted) return;
    this.noted = open;
    cx.spawn(async () => {
      await null; // drawing is under way
      const { [tab]: _, ...others } = opened();
      localStorage.setItem("opened", JSON.stringify(Object.fromEntries([...Object.entries(others).slice(-39), [tab, open]])));
    });
  }

  // The name of the pane says what is in it.
  entitle() {
    const { open } = this.place;
    const at = panes().find((p) => p.mod === READER && p.tab === this.tab());
    if (!open || !at || (at.name && !NAMES.test(at.name))) return;
    const { ask } = this.get(open)?.task ?? {};
    const name = open === HISTORY ? "History" : planKey(open) ? "Plan" : ask ? `Decision #${ask.num}` : "Task";
    if (name === (this.named ?? at.name)) return;
    run("pane.rename", { pane: at.pane, name: (this.named = name) });
  }

  // ---- what the list does

  ask(what, id) { run(`${NAME}.${what} ${id}`); }
  go(_cx, { task }) { this.ask("go", task); }
  adopt(_cx, id) { this.ask("adopt", id); }
  only(_cx, name) { this.ask("only", name); }
  toPlan(_cx, task) { this.ask("plan", task.id); }
  nextAsk() { this.ask("key", "n"); }
  enter(_cx, id) { this.ask("go", id); }
  toList(_cx, scope, id) { this.ask(scope, id); }
  closeText(cx) { this.leave(cx); }
  beside() { return false; }
  closeHistory(_cx) { this.ask("history", "off"); } // the list knows what was here before
  showFromHistory(_cx, id) { this.ask("show", id); }

  // Not `close`: Herdr calls that when the pane is gone.
  leave(cx) {
    const close = () => {
      const pane = this.pane(READER);
      if (pane) run("pane.close", { pane });
      run(`${NAME}.focus`);
    };
    this.commit(cx, false);
    if (this.writing) this.list.focus(); // or a pane that stays would have its keys in a field that is gone
    cx.notify();
    if (!this.busy) return close();
    // What was written is saved first. If that fails the pane stays, to say so.
    const { note } = this;
    this.queue(cx, async () => { if (this.note === note || !this.note?.bad) close(); });
  }

  commands(cx) {
    if (this.place.open === HISTORY) {
      const { "?": _, ...keys } = this.historyKeys(cx); // the list of keys is the list's
      return keys;
    }
    const id = this.asking();
    const { open } = this.place;
    const task = open && !planKey(open) ? open : null;
    return {
      ...Object.fromEntries(PASSED_ON.map((k) => [k, () => this.ask("key", k)])),
      ...(id ? { ...Object.fromEntries([...Array(9).keys()].map((i) => [String(i + 1), () => this.choose(cx, id, i)])), "cmd-enter": () => this.send(cx, id) } : {}),
      ...(task ? { c: () => this.look(task), t: () => this.tag(cx, task), w: () => this.waitMenu(cx, task) } : {}),
      ...(task && !id ? { space: () => this.finish(cx, task), s: () => this.startStop(cx, task), "shift-s": () => { if (!this.get(task).task.ask) this.statusMenu(task); }, e: () => this.compose(cx, task) } : {}),
      "cmd-z": () => this.step(cx, "undo"), "cmd-shift-z": () => this.step(cx, "redo"),
      escape: () => this.leave(cx),
      ...this.checkKeys(cx),
    };
  }

  // ---- drawing

  head(t) {
    const { open } = this.place;
    const close = this.iconButton("close", "close", "Close", t, (cx) => (open === HISTORY ? this.closeHistory(cx) : this.leave(cx)));
    return div().relative().flex_none().child(open ? this.heading(open, t, close) : h_flex().h(42).pr(8).justify_end().items_center().border_b(1).border_color(t.border).child(close))
      .child(div().absolute().left(0).top(0).bottom(0).w(3).bg(t.accent)); // as the row in the list
  }

  body(t) {
    if (this.nothing()) return this.failed(t);
    if (this.place.open) return this.reading(t);
    const plan = planKey(this.wanted);
    const coming = !this.spaces || (plan && !this.plans.get(plan.top)?.groups);
    if (coming || (this.wanted && this.busy)) return this.loading(t);
    return this.message(t, "Nothing to read here", ["Select a task in the list."]);
  }

  loading(t) {
    return v_flex().id("loading").flex_1().px(16).py(16).gap(12).accessibility_label("Loading the task").children([[250, 13], [130, 9], [330, 10], [300, 10], [210, 10]].map(([w, h]) => this.bar(w, t, h)));
  }

  sized({ width, height }) {
    this.height = height;
    this.width = width;
    this.fit(READER, null, width, WIDTH);
  }

  overheard() {} // the list does that

  scene() {
    const t = theme();
    return v_flex().id(READER).on_size_change((size, cx) => { this.sized(size); cx.notify(); }).size_full().min_h(0).overflow_hidden().bg(t.background).text_color(t.foreground).text_size(13).track_focus(this.list)
      .on_key_down((e, cx) => this.key(e, cx)).on_mouse_down("left", (_e, cx) => { this.list.focus(); this.see(cx, this.place.open); })
      .child(this.head(t)).children([this.notice(t, this.warning(t))].filter(Boolean)).child(v_flex().id("body").flex_1().min_h(0).child(this.body(t)))
      .when(Boolean(this.note?.bad || (this.slow && this.place.open === HISTORY)), (el) => el.child(this.foot(t)));
  }
}
