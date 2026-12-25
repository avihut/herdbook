// Where the list is when it isn't in a pane: the layout can have a place for it.
// scripts/panel.sh copies this to the mods that need it.
import { layout, run } from "herdr";

const find = (node, test) => (!node ? null : test(node) ? node : (node.children ?? []).map((c) => find(c, test)).find(Boolean) ?? null);

export function inLayout(mod) {
  const root = layout();
  const block = find(root, (n) => n.content?.mod === mod);
  if (!block) return null;
  const stack = find(root, (n) => n.type === "stack" && n.children?.includes(block));
  const panel = find(root, (n) => n !== root && n.hidden !== undefined && find(n, (c) => c === block)) ?? stack ?? block;
  return {
    shown: !panel.hidden && (!stack || stack.active === block.id),
    show() {
      if (stack) run("layout.select", { stack: stack.id, child: block.id });
      run("layout.show", { id: panel.id });
    },
    hide() { run("layout.hide", { id: panel.id }); },
  };
}
