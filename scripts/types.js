// Checks every call the mods make against Herdr's own typings, also those in
// handlers, which neither drawing the panel nor the tests' stand-in for Herdr
// can vouch for. Needs the Herdr app, whose typings these are.
import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";

const mods = join(import.meta.dirname, "../mods");
const typings = join(process.env.HERDR_APP_HOME ?? join(homedir(), ".config/herdr-app"), "gpui-kit.d.ts");
if (!existsSync(typings)) throw new Error(`Herdr's typings aren't at ${typings}`);

// What the methods that take an event are given. Everything else is inferred.
const EVENTS = { key: "KeyEvent", handle: "KeyEvent", press: "MouseButtonEvent", dragTo: "MouseMoveEvent", dragOver: "MouseMoveEvent" };
const METHOD = /^  (\w+)\((.*)\) \{$/gm;
// The list gets these by Object.assign, which TypeScript doesn't follow.
const added = new Set(["history.js", "text.js", "whole.js", "away.js"].flatMap((file) => [...readFileSync(join(mods, "herdbook", file), "utf8").matchAll(/^  (?:async )?(\w+)\(.*\) \{/gm)].map(([, name]) => name)));
const typed = (name, type) => `/** @type {import("gpui-kit").${type}} */ ${name}`;

const temp = mkdtempSync(join(tmpdir(), "herdbook-types-"));
try {
  // TypeScript can't follow an interface that extends an import.
  const own = "extends import(\"gpui-kit\").Point {";
  const text = readFileSync(typings, "utf8");
  if (!text.includes(`ElementBounds ${own}`)) throw new Error("Herdr's typings have changed: look at ElementBounds");
  writeFileSync(join(temp, "gpui-kit.d.ts"), text.replace(`ElementBounds ${own}`, "ElementBounds { x: number; y: number;"));
  writeFileSync(join(temp, "jsconfig.json"), JSON.stringify({ compilerOptions: { target: "ES2023", lib: ["ES2023"], module: "ES2022", moduleResolution: "bundler", checkJs: true, strict: false, skipLibCheck: true, noEmit: true } }));
  for (const mod of readdirSync(mods)) {
    cpSync(join(mods, mod), join(temp, mod), { recursive: true });
    if (mod === "herdbook-read") for (const file of ["main.js", "lib.js", "history.js", "text.js", "whole.js", "away.js", "host.js", "config.js"]) cpSync(join(mods, "herdbook", file), join(temp, mod, file === "main.js" ? "panel.js" : file)); // as scripts/panel.sh does
    if (mod === "herdbook-look") for (const file of ["lib.js", "host.js", "config.js"]) cpSync(join(mods, "herdbook", file), join(temp, mod, file));
    if (mod === "herdbook-focus") for (const file of ["herdbook/config.js", "herdbook-toggle/place.js"]) cpSync(join(mods, file), join(temp, mod, file.split("/")[1]));
    for (const file of ["main.js", "history.js", "text.js", "whole.js", "away.js"].map((name) => join(temp, mod, name)).filter(existsSync)) {
      writeFileSync(file, readFileSync(file, "utf8").replace(METHOD, (line, name, args) =>
        `  ${name}(${args.replace(/\bcx\b/, typed("cx", "Context")).replace(/^e\b/, EVENTS[name] ? typed("e", EVENTS[name]) : "e")}) {`));
    }
  }
  const r = spawnSync("pnpm", ["dlx", "--package", "typescript@5.9.3", "tsc", "-p", "jsconfig.json", "--pretty", "false"], { cwd: temp, encoding: "utf8" });
  const errors = r.stdout.split("\n").filter((line) => /: error TS/.test(line));
  if (r.error || (r.status && !errors.length)) throw new Error(`TypeScript didn't run: ${r.error?.message ?? r.stderr + r.stdout}`);
  // Only what isn't there, or is called with too much or too little. The mods
  // have no types of their own, so the rest says little.
  const real = errors.filter((line) => /TS(2304|2305|2307|2339|2551|2554|2555|2724):/.test(line) && !/on type '\{\}'/.test(line) && !added.has(line.match(/Property '(\w+)' does not exist on type '(Herdbook|Reader)'/)?.[1]));
  if (real.length) {
    console.error(real.join("\n"));
    process.exitCode = 1;
  } else console.log("types: ok");
} finally {
  rmSync(temp, { recursive: true, force: true });
}
