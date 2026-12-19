// Draws every state of the panel in Herdr's checker, with the made-up tasks of
// scripts/states.js. By itself the checker sees only the first frame, "Loading".
// With names of states, it draws only those.
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";

const root = resolve(import.meta.dirname, "..");
function check(folder, what) {
  // A busy computer misses the checker's time limits, so those get another try.
  let r;
  for (let tries = 0; tries < 4; tries++) {
    r = spawnSync("herdr-app", ["check", folder], { encoding: "utf8" });
    if (r.status === 0 || !/^interrupted$|did not connect/m.test(r.stderr + r.stdout)) break;
  }
  if (r.error || r.status !== 0) {
    console.error(`${what}: ${r.error?.message ?? (r.stderr || r.stdout).trim()}`);
    process.exitCode = 1;
  } else console.log(`${what}: ok`);
}
const only = process.argv.slice(2);
if (!only.length) {
  check(join(root, "mods/herdbook"), "herdbook");
  check(join(root, "mods/herdbook-toggle"), "herdbook-toggle");
}

const temp = mkdtempSync(join(tmpdir(), "herdbook-"));
try {
  cpSync(join(root, "mods/herdbook"), temp, { recursive: true });
  cpSync(join(import.meta.dirname, "states.js"), join(temp, "states.js"));
  writeFileSync(join(temp, "panel.js"), readFileSync(join(temp, "main.js"), "utf8").replace('from "herdr"', 'from "./host.js"'));
  writeFileSync(join(temp, "host.js"), `import { live } from "./states.js";
export { appHome, checking, nextCommand, run, setShared, settings, theme, watchFolder } from "herdr";
export const spaces = () => live.spaces, machines = () => live.machines, agents = () => live.agents, shared = (key) => live.shared[key] ?? null;
export const focused = () => null, keys = () => [], panes = () => [], exec = () => new Promise(() => {});`);
  const { states } = await import(pathToFileURL(join(temp, "states.js")));
  const names = Object.keys(states).filter((name) => !only.length || only.includes(name));
  const AT_ONCE = 2; // more don't fit in one frame's time
  for (let i = 0; i < names.length; i += AT_ONCE) {
    const group = names.slice(i, i + AT_ONCE);
    writeFileSync(join(temp, "main.js"), `import { div } from "gpui-kit";
import { v_flex } from "gpui-base";
import Panel from "./panel.js";
import { set } from "./states.js";
export default class States extends Panel {
  render(cx) {
    return v_flex().children(${JSON.stringify(group)}.map((name) => {
      try { set(this, name); return div().id(name).h(700).child(super.render(cx)); }
      catch (e) { throw new Error(name + ": " + e.message); }
    }));
  }
}`);
    check(temp, group.join(", "));
  }
} finally {
  rmSync(temp, { recursive: true, force: true });
}
