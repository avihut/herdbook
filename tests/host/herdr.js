// Stands in for the `herdr` module. Programs really run.
import { execFile } from "node:child_process";
export const host = { spaces: [], shared: {}, ran: [], calls: [], watchers: [], panes: [], waiting: [], slow: 0, missing: false, full: false };
const colors = new Proxy({}, { get: () => "#112233" });
export const spaces = () => host.spaces;
export const machines = () => [{ name: null, layout: "ready" }];
export const agents = () => [{ space: "s2", space_name: "auth", pane_name: "builder", app: "codex" }];
export const panes = () => host.panes;
export const focused = () => ({ terminal: "t7", tab: "b1" });
export const keys = () => [];
export const settings = () => ({ zoom: 1, dark: true });
export const theme = () => colors;
export const shared = (key) => host.shared[key] ?? null;
export const setShared = (key, value) => { host.shared[key] = value; };
export const appHome = () => "/nowhere";
export const checking = () => false;
export const nextCommand = () => new Promise((go) => host.waiting.push(go));
export const watchFolder = () => (host.full ? Promise.reject(new Error("too many watched folders")) : new Promise((go) => host.watchers.push(go)));
export const run = (...args) => { host.ran.push(args); };
export async function exec(command, args) {
  if (host.missing) throw new Error("No such file or directory (os error 2)");
  if (host.slow) await new Promise((go) => setTimeout(go, host.slow));
  host.calls.push(args);
  return new Promise((go) => execFile(command, args, (e, stdout, stderr) => go({ code: e?.code ?? 0, stdout, stderr })));
}
