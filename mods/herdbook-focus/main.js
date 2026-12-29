// `herdbook focus` and `herdbook highlight`: an agent points at tasks, and you
// see them beside its terminal. This sees to it that a list is there, and closes
// itself. The list does the rest, see `pointed` in its main.js.
import { View, div } from "gpui-kit";
import { appHome, closeOverlay, focused, panes, props, readTextFile, run, setShared, shared, writeTextFile } from "herdr";
import { DIR } from "./config.js";
import { inLayout } from "./place.js";

const NAME = "herdbook"; // a development copy has another one
const PATIENCE = 8000; // ms: less than the command waits, see SHOWN in src/herdr.rs

export default class Focus extends View {
  init(_props, cx) {
    const overlay = props()?.overlay;
    if (!overlay) return; // herdr-app check
    cx.timer.after(PATIENCE, () => closeOverlay(overlay)); // or the next one to ask would only close it
    cx.spawn(async () => {
      const file = `${DIR ?? `${appHome()}/memory`}/herdbook/focus.json`;
      let text, wish, answer;
      try {
        text = await readTextFile(file);
        wish = JSON.parse(text);
        answer = wish.answer ? null : place(wish);
      } finally {
        closeOverlay(overlay); // before the agent hears anything: the next one to ask would close this, and see nothing
      }
      if (answer) await writeTextFile(file, JSON.stringify({ ...wish, answer }), text);
    });
  }
  render() { return div(); }
}

// Returns what the agent has to know, or nothing if the list will say it. All of
// it happens at once, so no key that you press can end up in the new pane.
function place(wish) {
  if (wish.ids?.length === 0) { // it takes its highlight away, and needs no list for that
    const { [wish.terminal]: had, ...others } = shared(`${NAME}.marks`) ?? {};
    if (had) setShared(`${NAME}.marks`, others);
    const waiting = Object.entries(shared(`${NAME}.wish`) ?? {});
    const kept = waiting.filter(([, w]) => !w.ids || w.terminal !== wish.terminal); // you may not have seen it yet
    if (kept.length < waiting.length) setShared(`${NAME}.wish`, Object.fromEntries(kept));
    return had || kept.length < waiting.length ? "off" : "none";
  }
  const all = panes();
  const from = all.find((p) => p.terminal === wish.terminal);
  if (!from) return "nowhere";
  const { tab } = from;
  const side = inLayout(NAME);
  const list = all.find((p) => p.tab === tab && p.mod === NAME);
  const full = all.find((p) => p.tab === tab && p.zoomed);
  if (!side && full && full !== list) return "zoomed";

  const here = focused();
  const others = Object.entries(shared(`${NAME}.wish`) ?? {}).filter(([id]) => all.some((p) => p.tab === id));
  setShared(`${NAME}.wish`, { ...Object.fromEntries(others), [tab]: { ...wish, alone: !side && !list } });
  if (side) {
    if (here?.tab === tab && !side.shown) side.show();
  } else if (!list) {
    setShared(`${NAME}.fit`, { ...shared(`${NAME}.fit`), [tab]: from.pane });
    run("pane.split", { direction: "right", pane: from.pane, mod: NAME });
    if (here) run("pane.focus", here.pane ? { pane: here.pane } : { terminal: here.terminal });
  }
  return here?.tab === tab ? null : "tab";
}
