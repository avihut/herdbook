// Stands in for the `herdr` module. Programs really run.
import { execFile } from "node:child_process";
import { existsSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { join } from "node:path";
export const host = { spaces: [], shared: {}, ran: [], overlays: [], calls: [], watchers: [], panes: [], waiting: [], slow: 0, missing: false, deaf: false, full: false, columns: 160 };
const colors = new Proxy({}, { get: () => "#112233" });
export const spaces = () => host.spaces;
export const machines = () => [{ name: null, layout: "ready" }];
export const props = () => host.props ?? {};
export const terminals = () => [{ address: "t7", cols: host.columns }];
export const agents = () => host.agents ?? [{ address: "t7", space: "s2", space_name: "auth", pane_name: "builder", tab_name: "1", app: "codex" }];
export const panes = () => host.panes;
export const focused = () => host.focused ?? { terminal: "t7", tab: "b1" };
export const layout = () => host.layout ?? null;
export const readTextFile = (path) => readFile(path, "utf8").catch(() => null);
// Herdr compares and replaces it at once, too.
export async function writeTextFile(path, text, expected) {
  if ((existsSync(path) ? readFileSync(path, "utf8") : null) !== expected) throw new Error("stale");
  writeFileSync(`${path}.new`, text);
  renameSync(`${path}.new`, path);
}
// What a person picks, or null when it is called off.
export const pickFiles = async (how) => { host.asked = how; return host.pick(); };
export const keys = () => [];
export const settings = () => ({ zoom: 1, dark: true });
export const theme = () => colors;
export const shared = (key) => host.shared[key] ?? null;
export const setShared = (key, value) => { host.shared[key] = value; };
export const appHome = () => host.home ?? "/nowhere";
export const checking = () => false;
export const nextCommand = () => new Promise((go) => host.waiting.push(go));
export const watchFolder = () => (host.full ? Promise.reject(new Error("too many watched folders")) : new Promise((go) => host.watchers.push(go)));
export const openOverlay = (spec) => { host.overlays.push(spec); return "o1"; };
export const closeOverlay = (id) => {
  const file = join(process.env.HERDBOOK_TEST_DIR ?? "/nowhere", "herdbook/focus.json");
  host.closedAfter = existsSync(file) ? JSON.parse(readFileSync(file, "utf8")).answer ?? null : null;
  host.ran.push(["overlay.close", id]);
};
export const run = (...args) => { host.ran.push(args); };
export async function exec(command, args) {
  if (host.deaf) return new Promise(() => {}); // what Herdr can do on a very busy computer
  if (host.missing) throw new Error("No such file or directory (os error 2)");
  if (host.slow) await new Promise((go) => setTimeout(go, host.slow));
  host.calls.push(args);
  return new Promise((go) => execFile(command, args, (e, stdout, stderr) => go({ code: e?.code ?? 0, stdout, stderr })));
}
