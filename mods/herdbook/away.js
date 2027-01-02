// A list on another computer, when that one is away: it sleeps, or the network
// is down. The panel says so and shows the list as it was. What you write goes
// nowhere then, so it is kept here, also when Herdr is closed, and is saved in
// the order it was written once that computer is back. It stays here until the
// list has it, so nothing is lost if Herdr is closed in between.
import { div } from "gpui-kit";
import { h_flex, v_flex } from "gpui-base";
import { FAR, writeDraft } from "./host.js";
import { addArgs, clock, fade, savedSince, withKept } from "./lib.js";

const load = () => { try { return JSON.parse(localStorage.getItem("kept")) ?? []; } catch { return []; } };
const save = (all) => localStorage.setItem("kept", JSON.stringify(all));

// Whose turn it is to save all that. A panel that was closed meanwhile never
// says that it is through, so a turn ends by itself: after longer than a panel
// waits for a command, see LOST in lib.js.
const TURN = 60_000;
const turn = () => { try { return JSON.parse(localStorage.getItem("kept.turn")) ?? {}; } catch { return {}; } };
const setTurn = (one) => localStorage.setItem("kept.turn", JSON.stringify(one));

export const awayState = () => ({
  since: null, // when it was noticed. null: it is there
  asOf: null, // when the list was read last
  answers: 0, // how many commands were answered
  // What wasn't saved, oldest first: { key, kind, at, sent, why, ... }. `sent`:
  // it may have arrived after all. `why`: the list didn't want it.
  // kind "add": { id, draft, title, text }, "edit": { id, title, text, had },
  // "draft": { space, draft, text }
  kept: FAR ? load() : [],
  paying: new Set(), // those on their way, by key
  me: Math.random().toString(36).slice(2), // which panel this is
  waits: false, // for another one that saves
  theirs: new Map(), // what the list says of a task that you have edited, by key
});

export const awayMethods = {
  isAway() { return this.gone.since !== null; },

  // Every command tells whether the other computer answered.
  answered(error) {
    if (error?.away) this.gone.since ??= Date.now();
    else if (this.isAway()) {
      this.gone.since = null;
      if (this.error?.away) this.error = null;
      this.stale = true;
    }
  },

  // Keeps what you wrote. Every tab has a panel, and they all have the same.
  keepWritten(what) {
    const one = { key: `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 7)}`, at: Date.now(), ...what };
    const others = load().filter((w) => w.key !== one.key && !(one.kind === "draft" && w.kind === "draft" && w.space === one.space));
    save((this.gone.kept = [...others, one].sort((a, b) => a.at - b.at)));
    if (this.spaces && one.kind !== "add") this.spaces = withKept(this.spaces, [one]);
  },

  // Takes it out again. null: it isn't there any more.
  unkeep(key) {
    const all = load();
    const one = all.find((w) => w.key === key) ?? null;
    if (one) save(all.filter((w) => w !== one));
    this.gone.kept = load();
    return one;
  },

  // It is about to be saved. Should nobody hear how that went, it may be there.
  // Gives it as it was before.
  claim(key) {
    const all = load();
    const one = all.find((w) => w.key === key) ?? null;
    if (one) save(all.map((w) => (w === one ? { ...w, sent: true } : w)));
    return one;
  },

  // All of it has been written by now.
  forgetDraft(space) {
    const one = this.gone.kept.find((w) => w.kind === "draft" && w.space === space);
    if (one) this.unkeep(one.key);
  },

  // They are in the list as it is drawn, though it doesn't have them yet.
  addKept() {
    if (FAR) this.gone.kept = load(); // the panel of another tab may have more
    for (const w of this.gone.kept) {
      const task = w.kind === "edit" && this.get(w.id)?.task;
      if (task) this.gone.theirs.set(w.key, { title: task.title, text: task.body ?? "" });
      this.spaces = withKept(this.spaces, [w], (draft) => this.settled(draft));
    }
  },
  isKept(id) { return this.gone.kept.some((w) => !w.why && w.id && (w.id === id || this.real(w.id) === id)); },

  // Saves what was kept, as soon as the list was read again. Only one panel at a
  // time does: a task has to be there before one that belongs below it.
  pay(cx) {
    if (this.isAway()) return;
    this.gone.asOf = Date.now();
    const some = this.gone.kept.filter((w) => !w.why && !this.gone.paying.has(w.key));
    if (!some.length) return;
    if (!this.myTurn()) return this.waitTurn(cx);
    for (const { key } of some) this.gone.paying.add(key);
    for (const { key, kind } of some) (kind === "draft" ? this.payDraft : this.payOne).call(this, cx, key);
  },
  paid(key) {
    this.gone.paying.delete(key);
    if (!this.gone.paying.size && turn().by === this.gone.me) setTurn({});
  },

  myTurn() {
    const { by, at } = turn();
    if (by && by !== this.gone.me && Math.abs(Date.now() - at) < TURN) return false;
    setTurn({ by: this.gone.me, at: Date.now() });
    return true;
  },
  // The other one saves it all, and then the list is another one.
  waitTurn(cx) {
    if (this.gone.waits) return;
    this.gone.waits = true;
    cx.timer.after(500, (cx) => {
      this.gone.waits = false;
      const { by, at } = turn();
      if (by && Math.abs(Date.now() - at) < TURN) return this.waitTurn(cx);
      this.stale = true;
      cx.notify();
    });
  },

  payOne(cx, key) {
    let one = null;
    const again = () => one;
    const paid = () => this.paid(key);
    this.act(cx, () => {
      // What came before it may have found the computer away again.
      one = !this.isAway() && this.myTurn() ? this.claim(key) : null;
      if (!one) return paid();
      if (one.kind === "add") {
        const there = one.sent && savedSince(this.spaces, this.settled(one.draft), one);
        if (!there) return addArgs(this.settled(one.draft), one.title, one.text);
        this.unkeep(key);
        this.gotId(one.id, there);
        this.stale = true;
        return paid();
      }
      // Somebody else may have changed it meanwhile. Then it is up to you.
      const now = this.gone.theirs.get(key);
      const other = (part) => one[part] !== undefined && now[part] !== one.had[part] && now[part] !== one[part];
      if (!one.sure && now && (other("title") || other("text"))) throw new Error("it has changed since");
      return ["edit", one.id, ...(one.text === undefined ? [] : [`--text=${one.text}`]), ...(one.title === undefined ? [] : ["--", one.title])];
    }, { quiet: true, write: again, done: paid, fail: paid, saved: (r) => { this.unkeep(key); if (one.kind === "add") this.gotId(one.id, r.id); } });
  },

  payDraft(cx, key) {
    this.queue(cx, async (cx, wait) => {
      const one = !this.isAway() && this.myTurn() ? this.claim(key) : null;
      try {
        if (!one) return;
        // An open text has all of it, and maybe more.
        const open = this.txt.doc?.space === one.space && !this.txt.doc.loading;
        await wait(open ? this.writeDraft() : writeDraft(one, one.text));
        this.unkeep(key);
        this.stale = true;
      } catch (e) {
        if (this.gone.kept.some((w) => w.key === key)) this.keepWritten({ ...one, why: e.away ? undefined : e.message });
      } finally {
        this.paid(key);
      }
    }, () => this.paid(key));
  },

  // A new task has got its id. What was written about it since goes to that one.
  gotId(before, id) {
    this.names.set(before, id);
    const of = (x) => (x === before ? id : x);
    const all = load();
    if (!all.length) return;
    save((this.gone.kept = all.map((w) => ({ ...w, ...(w.id ? { id: of(w.id) } : {}), ...(w.draft?.space ? { draft: { ...w.draft, parent: of(w.draft.parent), after: of(w.draft.after) } } : {}) }))));
  },

  // ---- drawing

  // What is wrong, above the list: that computer is away, or something that was
  // written couldn't be saved. And which tasks these are, where the space has none.
  notice(t, warn) {
    const { since, asOf, kept } = this.gone;
    const strip = (id, color, lines, ...links) => v_flex().id(id).flex_none().px(16).py(8).gap(3).border_b(1).border_color(t.border).bg(fade(color, "16")).text_size(12).line_height("17px")
      .children(lines.map((line, i) => div().text_color(i ? t.muted : t.foreground).child(line)))
      .when(links.length > 0, (el) => el.child(h_flex().pt(2).gap(14).children(links)));
    if (since !== null) {
      if (!this.spaces) return null; // then it is all there is to say
      const mine = kept.length;
      return strip("away", warn, [
        `${FAR} can't be reached`,
        `${asOf ? `This is the list as it was at ${clock(asOf)}. ` : ""}${mine ? `${mine === 1 ? "What you wrote is" : `${mine} things you wrote are`} kept here, and saved once it is back.` : "You can go on writing. Nothing else can be changed until it is back."}`,
      ], this.link("again", "Try now", t, () => this.tryAgain()));
    }
    const no = kept.find((w) => w.why);
    if (no) {
      const what = no.title ?? (no.text ?? "").split("\n")[0];
      return strip("unsaved", warn, [`Not saved: “${what}”`, `${no.why[0].toUpperCase()}${no.why.slice(1)}`],
        this.link("save-kept", "Save it anyway", t, (cx) => {
          const one = this.unkeep(no.key);
          if (one) this.keepWritten({ ...one, why: undefined, sure: true });
          this.pay(cx);
        }),
        this.link("drop-kept", "Throw it away", t, () => { this.unkeep(no.key); this.stale = true; }));
    }
    return this.foreign && this.place.scope === "all" ? strip("foreign", t.muted, ["This space has no tasks", `The list has the spaces that ${FAR} shows, and this isn't one of them. Here are all its tasks.`]) : null;
  },

  tryAgain() {
    this.error = null;
    this.synced = null;
  },
};
