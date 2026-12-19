// Shows the tasks and puts the keyboard there, or hides them, then closes
// itself. A key, the palette or a button runs it with mod.open. The list is in
// the layout's side panel if the layout has one for it, and otherwise in a pane.
import { View, div } from "gpui-kit";
import { closeOverlay, focused, layout, panes, props, run, shared, setShared } from "herdr";

const find = (node, test) => (!node ? null : test(node) ? node : (node.children ?? []).map((c) => find(c, test)).find(Boolean) ?? null);

export default class Toggle extends View {
  init() {
    const overlay = props()?.overlay;
    if (!overlay) return; // herdr-app check
    const here = focused() ?? {};
    const root = layout();
    const block = find(root, (n) => n.content?.mod === "herdbook");
    const keyboard = Boolean(shared("herdbook.keyboard"));
    const focus = () => run("herdbook.focus");
    if (block) {
      const stack = find(root, (n) => n.type === "stack" && n.children?.includes(block));
      const panel = find(root, (n) => n !== root && n.hidden !== undefined && find(n, (c) => c === block)) ?? stack ?? block;
      const shown = !panel.hidden && (!stack || stack.active === block.id);
      if (shown && keyboard) {
        run("layout.hide", { id: panel.id });
        const back = shared("herdbook.terminal");
        if (back) run("pane.focus", { terminal: back });
      } else {
        if (stack) run("layout.select", { stack: stack.id, child: block.id });
        run("layout.show", { id: panel.id });
        focus();
      }
    } else {
      const pane = panes().find((p) => p.tab === here.tab && p.mod === "herdbook");
      if (!pane) {
        setShared("herdbook.fit", here.tab); // a split takes half the tab: the new pane narrows itself
        run("pane.split", { direction: "right", mod: "herdbook" });
      } else if (here.pane === pane.pane) run("pane.close", { pane: pane.pane });
      else { run("pane.focus", { pane: pane.pane }); focus(); }
    }
    closeOverlay(overlay);
  }
  render() { return div(); }
}
