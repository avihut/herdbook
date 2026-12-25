// Shows the tasks and puts the keyboard there, or hides them, then closes
// itself. A key, the palette or a button runs it with mod.open. The list is in
// the layout's side panel if the layout has one for it, and otherwise in a pane.
import { View, div } from "gpui-kit";
import { closeOverlay, focused, panes, props, run, shared, setShared } from "herdr";
import { inLayout } from "./place.js";

export default class Toggle extends View {
  init() {
    const overlay = props()?.overlay;
    if (!overlay) return; // herdr-app check
    const here = focused() ?? {};
    const keyboard = Boolean(shared("herdbook.keyboard"));
    const focus = () => run("herdbook.focus");
    const side = inLayout("herdbook");
    if (side) {
      if (side.shown && keyboard) {
        side.hide();
        const back = shared("herdbook.terminal");
        if (back) run("pane.focus", { terminal: back });
      } else {
        side.show();
        focus();
      }
    } else {
      const pane = panes().find((p) => p.tab === here.tab && p.mod === "herdbook");
      if (!pane) {
        setShared("herdbook.fit", { ...shared("herdbook.fit"), [here.tab]: here.pane ?? null }); // a split takes half the tab: the new pane narrows itself
        run("pane.split", { direction: "right", mod: "herdbook" });
      } else if (here.pane === pane.pane) run("herdbook.hide");
      else { run("pane.focus", { pane: pane.pane }); focus(); }
    }
    closeOverlay(overlay);
  }
  render() { return div(); }
}
