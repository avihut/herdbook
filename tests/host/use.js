// Puts the stand-ins in place of Herdr's own modules, and a development build
// with a list of its own in place of the installed command.
import { registerHooks } from "node:module";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const root = join(import.meta.dirname, "../..");
export const BIN = join(root, "target/debug/herdbook");
export const DIR = mkdtempSync(join(tmpdir(), "herdbook-panel-"));
process.on("exit", () => rmSync(DIR, { recursive: true, force: true }));
const url = (file) => new URL(file, import.meta.url).href;
registerHooks({
  resolve(name, context, next) {
    if (name === "gpui-kit" || name === "gpui-base") return { url: url("./gpui.js"), shortCircuit: true };
    if (name === "herdr") return { url: url("./herdr.js"), shortCircuit: true };
    if (name === "./config.js") return { url: `data:text/javascript,${encodeURIComponent(`export const BIN=${JSON.stringify(BIN)},DIR=${JSON.stringify(DIR)}`)}`, shortCircuit: true };
    return next(name, context);
  },
});
const store = new Map();
globalThis.localStorage = { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, String(v)) };
