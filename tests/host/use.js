// Puts the stand-ins in place of Herdr's own modules, and a development build
// with a list of its own in place of the installed command.
import { spawnSync } from "node:child_process";
import { registerHooks } from "node:module";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// Git tells its hooks which repository they are in, and then every git they
// start works on that one, wherever it is run. Nothing here may ever do that.
for (const name of Object.keys(process.env)) if (name.startsWith("GIT_")) delete process.env[name];
// As in a hook, but with a repository that isn't there: what forgets to take
// this away fails, and can't write to a real one.
Object.assign(process.env, { GIT_DIR: "/nowhere/.git", GIT_INDEX_FILE: "/nowhere/.git/index" });

// An answer is sent by a program of its own, with what it finds here. These
// tests may run in a terminal of Herdr, whose agents must not hear of them.
delete process.env.HC_TERMINAL_ID;
export const STUBS = mkdtempSync(join(tmpdir(), "herdbook-stubs-"));
const stub = (name, script) => writeFileSync(join(STUBS, name), `#!/bin/sh\n${script}\n`, { mode: 0o755 });
stub("herdr-app", `echo '{"spaces":[{"id":"s2","name":"auth","tabs":[{"terminals":[{"terminal":"t7","app":"codex","name":"builder"}]}]}]}'`);
// An answer is on its way for as long as HOLD is there.
export const HOLD = join(STUBS, "hold"), SENT = join(STUBS, "sent");
// `hc get` says what runs in a terminal, if a test wrote it to get-TERMINAL.
stub("hc", `[ "$1" = get ] && { cat "${STUBS}/get-$4" 2>/dev/null || exit 3; exit 0; }\nwhile [ -e "${HOLD}" ]; do sleep 0.02; done; echo "$*" >> "${SENT}"`);
// What would be shown in its folder.
export const REVEALED = join(STUBS, "revealed");
for (const name of ["open", "xdg-open"]) stub(name, `echo "$*" >> "${REVEALED}"`);
// No test asks a site for anything. Told to, the command asks this one.
process.env.HERDBOOK_PREVIEWS = "off";
stub("curl", `printf 'HTTP/2 200\\r\\nContent-Type: text/html\\r\\n\\r\\n<title>Tokens, explained</title><meta name=description content="How they work">'`);
process.env.PATH = `${STUBS}:${process.env.PATH}`;

const root = join(import.meta.dirname, "../..");
export const BIN = join(root, "target/debug/herdbook");
export const DIR = process.env.HERDBOOK_TEST_DIR = mkdtempSync(join(tmpdir(), "herdbook-panel-"));
// What is still waiting to send an answer would find the real programs once
// the stand-ins are gone.
process.on("exit", () => spawnSync("pkill", ["-f", DIR]));
process.on("exit", () => [DIR, STUBS].forEach((dir) => rmSync(dir, { recursive: true, force: true })));
const url = (file) => new URL(file, import.meta.url).href;
registerHooks({
  resolve(name, context, next) {
    if (name === "gpui-kit" || name === "gpui-base") return { url: url("./gpui.js"), shortCircuit: true };
    if (name === "herdr") return { url: url("./herdr.js"), shortCircuit: true };
    if (name === "./config.js") return { url: `data:text/javascript,${encodeURIComponent(`export const BIN=${JSON.stringify(BIN)},DIR=${JSON.stringify(DIR)},ON=${process.env.HERDBOOK_TEST_ON ?? null},NAMES=${process.env.HERDBOOK_TEST_NAMES ?? "{}"}`)}`, shortCircuit: true };
    // The pane's copy of the list, as scripts/panel.sh makes it.
    if (name === "./panel.js") return { url: url("../../mods/herdbook/main.js"), shortCircuit: true };
    if (name === "./host.js" && /mods\/herdbook-look\//.test(context.parentURL)) return { url: url("../../mods/herdbook/host.js"), shortCircuit: true };
    if (name === "fs/promises" && /\/mods\//.test(context.parentURL)) return { url: url("./fs.js"), shortCircuit: true };
    if (name === "./lib.js") return { url: url("../../mods/herdbook/lib.js"), shortCircuit: true };
    if (name === "./place.js") return { url: url("../../mods/herdbook-toggle/place.js"), shortCircuit: true };
    return next(name, context);
  },
});
// What Herdr's engine has and this Node may not.
Uint8Array.fromBase64 ??= (text) => new Uint8Array(Buffer.from(text, "base64"));
Uint8Array.prototype.toBase64 ??= function () { return Buffer.from(this.buffer, this.byteOffset, this.byteLength).toString("base64"); };
const store = new Map();
globalThis.localStorage = { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, String(v)) };
