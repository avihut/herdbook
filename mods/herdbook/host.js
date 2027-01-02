// Between the panel and Herdr, so that the list can be on another computer than
// the window: see ON in config.js. Every command runs where the list is, and
// what the panel needs of the files beside it comes and goes with commands too.
//
// Each computer's Herdr has its own names for the others, and a space's id
// begins with such a name. The list has the ids of its own computer's Herdr, so
// what the panel gets from here is translated into those. Spaces that only this
// window has are left out. And nothing from here may ever tell the list which
// spaces there are: it would get all of them a second time.
import * as fs from "fs/promises";
import * as herdr from "herdr";
import { BIN, DIR, NAMES, ON } from "./config.js";

export const FAR = ON; // the computer that has the list, if that isn't this one

// ---- names

const parts = (id) => {
  const at = id.indexOf("/");
  return at < 0 ? ["", id] : [id.slice(0, at), id.slice(at + 1)];
};

// What the list's computer calls a space or a terminal that is called `id` here.
// null: it doesn't know it.
export function there(id) {
  if (!ON || !id) return id ?? null;
  const [machine, own] = parts(id);
  if (machine === ON) return own;
  const name = Object.hasOwn(NAMES, machine) ? NAMES[machine] : machine;
  return name ? `${name}/${own}` : null;
}

// And back: how Herdr calls it here.
export function here(id) {
  if (!ON || !id) return id;
  const [machine, own] = parts(id);
  if (!machine) return `${ON}/${own}`;
  const name = Object.keys(NAMES).find((name) => NAMES[name] === machine) ?? machine;
  return name ? `${name}/${own}` : own;
}

const known = (all, by, f) => (ON ? all.flatMap((one) => { const id = there(one[by]); return id === null ? [] : [f(one, id)]; }) : all);

export const spaces = () => known(herdr.spaces(), "id", (s, id) => ({ ...s, id, machine: parts(id)[0] || null }));
export const agents = () => known(herdr.agents(), "address", (a, address) => ({ ...a, address, space: there(a.space) }));

// Of the computers in the list `of` that this window isn't connected to, it
// can't tell what is open there.
export function machines(of) {
  const all = herdr.machines();
  if (!ON) return all;
  const connected = all.flatMap(({ name, layout }) => {
    const id = there(name ? `${name}/` : "/");
    return id === null ? [] : [{ name: parts(id)[0] || null, layout }];
  });
  const named = new Set((of ?? []).map((s) => parts(s.herdr ?? "")[0]).filter((name) => name && !connected.some((m) => m.name === name)));
  return [...connected, ...[...named].map((name) => ({ name, layout: "unavailable" }))];
}

// Whether Herdr is connected to the list's computer, as far as it says.
export const link = () => (ON ? herdr.machines().find((m) => m.name === ON)?.layout ?? "unavailable" : "ready");

// ---- commands

const SPACES = "Only the computer that has the list says which spaces there are";

// The one place where the command is run. `away`: nobody knows whether it was, as
// its computer is off, asleep or too busy to answer. `missing`: it isn't installed.
export async function ask(args, wait = (what) => what) {
  // The command refuses it as well, see `only_here` in src/main.rs.
  if (ON && args.find((arg) => !arg.startsWith("--")) === "spaces") throw new Error(SPACES);
  const all = [...(DIR ? ["--dir", DIR] : []), ...(ON ? ["--far"] : []), "--as", "you", "--json", ...(ON ? await shortened(args, wait) : args)];
  let r;
  try {
    r = await wait(ON ? herdr.exec(BIN, all, { on: ON }) : herdr.exec(BIN, all));
  } catch (e) {
    const why = String(e?.message ?? e);
    // Herdr says "cannot start …" or "cannot run hc: …" if nothing was run at all.
    if (ON && (e?.lost || !/cannot (start|run) /.test(why))) throw Object.assign(new Error(`${ON} can't be reached`), { away: true, why });
    if (e?.lost) throw e;
    throw Object.assign(new Error(why), { missing: /not found|no such file|cannot find|not installed|ENOENT/i.test(why) });
  }
  let out = null;
  try { out = JSON.parse(r.stdout); } catch {}
  if (r.code !== 0 || !out) throw new Error(out?.error ?? (r.stderr.trim() || `herdbook stopped with ${r.code}`));
  return out;
}

// Windows starts a program with at most 32,767 characters, and Herdr starts one
// for each command. So a longer text goes ahead, and the command is told where
// it is: see `in_full` in src/main.rs.
const ROOM = 24_000;
const size = (args) => args.reduce((n, arg) => n + arg.length + 3 + (arg.match(/["\\]/g)?.length ?? 0), 0);
async function shortened(args, wait) {
  if (!windows() || size(args) <= ROOM || args[0] === "far" && args[1] === "send") return args;
  const at = args.reduce((most, arg, i) => (size([arg]) > size([args[most]]) ? i : most), 0);
  const [, name = "", text] = /^(--[a-z-]+=)?([^]*)$/.exec(args[at]);
  const key = await send(Uint8Array.from(unescape(encodeURIComponent(text)), (c) => c.charCodeAt(0)), (args) => ask(args, wait));
  return shortened([`--long=${key}`, ...args.with(at, `${name}${key}`)], wait);
}

// Sends bytes to the list's computer, and gives the word they are kept under.
// The first part has to be there before the others, which don't wait for each other.
async function send(bytes, call) {
  const key = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 10)}`;
  const [part, n] = windows() ? [16 * 1024, 1] : [90 * 1024, 6]; // as Base64, each fits in one argument, also on Linux
  const one = (at) => call(["far", "send", `--at=${at}`, "--", key, ...Array.from({ length: n }, (_, i) => bytes.subarray(at + i * part, at + (i + 1) * part)).filter((some) => some.length).map(packed)]);
  await one(0);
  let next = part * n;
  await Promise.all(Array.from({ length: 6 }, async () => {
    while (next < bytes.length) { const at = next; next += part * n; await one(at); }
  }));
  return key;
}

// ---- pictures and other files of the list

// The app draws only what is in its own folder, and finds it from there on. So
// what is on the other computer is copied into one here. null: there is no way.
const COPIES = ON ? `memory/from-${ON.replace(/[^\w.-]/g, "-")}/herdbook` : null;
export const shelf = () => COPIES ?? (DIR ? (DIR.startsWith(`${herdr.appHome()}/`) ? `${DIR.slice(herdr.appHome().length + 1)}/herdbook` : null) : "memory/herdbook");
export const folder = () => DIR ?? `${herdr.appHome()}/memory`; // where the list is, if it is here
const copy = (name) => `${herdr.appHome()}/${COPIES}/${name}`;
const NAME = /^(?:play\/|tasks\/)?[^/\\.][^/\\]*$/;

const copied = new Map(); // what is here: true, or a promise while it is coming
export const isHere = (name) => !ON || copied.get(name) === true;

// Copies a file of the list, unless it is here. The name of most says what is
// in them; `anew`: this one may have changed.
export function bring(name, anew = false) {
  if (!ON) return Promise.resolve();
  if (anew) copied.delete(name);
  if (!copied.has(name)) copied.set(name, fetched(name, anew).then(() => { copied.set(name, true); }, (e) => { copied.delete(name); throw e; }));
  return Promise.resolve(copied.get(name)).then(() => {});
}

async function fetched(name, anew) {
  if (!NAME.test(name)) throw new Error(`${name} is no file of the list`);
  const to = copy(name);
  if (!anew && (await fs.exists(to))) return;
  const all = [];
  let at = 0;
  for (let size = 1; at < size; ) {
    const r = await ask(["far", "read", `--from=${at}`, "--", name]);
    const bytes = unpacked(r.data);
    if (!bytes.length && r.size > at) throw new Error(`${name} ended too soon`);
    all.push(bytes);
    at += bytes.length;
    size = r.size;
  }
  const whole = new Uint8Array(at);
  let end = 0;
  for (const bytes of all) { whole.set(bytes, end); end += bytes.length; }
  await fs.mkdir(to.slice(0, to.lastIndexOf("/")), { recursive: true });
  await fs.writeFile(to, whole);
}

// Newer than what TypeScript and Node know.
const unpacked = (text) => /** @type {any} */ (Uint8Array).fromBase64(text);
const packed = (bytes) => /** @type {any} */ (bytes).toBase64();

// Copies a file to the list, and gives what to write in a text to show it or
// link to it. null: what was copied, if that is no text.
export async function attach(file, call) {
  if (!ON) return (await call(["attach", ...(file === null ? ["--pasted"] : ["--", file])])).texts;
  const texts = [];
  for (const path of file === null ? await pasted() : [file]) {
    const name = file === null && path === clipboard() ? "Pasted picture.png" : path.split(/[\\/]/).at(-1);
    let bytes;
    try { bytes = await fs.readFile(path); } catch (e) { throw new Error(`${name} can't be read: ${e?.message ?? e}`); }
    texts.push((await call(["far", "attach", "--", await send(bytes, call), name])).text);
  }
  return texts;
}

// ---- what opens outside Herdr

const windows = () => /^[a-z]:|\\/i.test(herdr.appHome());
const own = (path) => (windows() ? path.replaceAll("/", "\\") : path);
export const copyAt = (name) => own(copy(name)); // where a copy is, for other programs here
const mac = () => herdr.home().startsWith("/Users/");

async function start(name, ...args) {
  const r = await herdr.exec(name, args);
  if (r.code !== 0 && !windows()) throw new Error(r.stderr.trim() || `${name} stopped with ${r.code}`); // Explorer always says 1
}

// Shows a movie or a page of a task in the browser, and a copy in its folder.
export async function play(id, movie, wait) {
  const r = await ask(["play", id, movie], wait);
  if (!ON) return;
  // It is opened here, so it has to be the page of this task and nothing else.
  if (![`play/${id}.html`, `play/${id}-page.html`].includes(r.page)) throw new Error(`${r.page} is no page of this task`);
  await Promise.all([...new Set(r.files)].map((name) => bring(name)));
  await bring(r.page, true);
  await start(windows() ? "explorer.exe" : mac() ? "open" : "xdg-open", copyAt(r.page));
}

export async function reveal(name, wait) {
  if (!ON) return void (await ask(["reveal", "--", name], wait));
  await bring(name);
  const at = copyAt(name);
  if (windows()) await start("explorer.exe", `/select,${at}`);
  else if (mac()) await start("open", "-R", at);
  else await start("xdg-open", at.slice(0, at.lastIndexOf("/")));
}

// What was copied here, as paths: files, or a picture, which is written to one.
const clipboard = () => copyAt("pasted.png");
const PASTE = `Add-Type -AssemblyName System.Windows.Forms, System.Drawing
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$files = [Windows.Forms.Clipboard]::GetFileDropList()
$picture = [Windows.Forms.Clipboard]::GetImage()
if ($files.Count) { [Console]::Write(($files -join [char]0)) }
elseif ($picture) { $picture.Save($env:HERDBOOK_TO, [Drawing.Imaging.ImageFormat]::Png); [Console]::Write($env:HERDBOOK_TO) }`;
async function pasted() {
  const to = clipboard();
  await fs.mkdir(`${herdr.appHome()}/${COPIES}`, { recursive: true });
  const r = windows()
    ? await herdr.exec("powershell.exe", ["-NoProfile", "-STA", "-Command", PASTE.replaceAll("$env:HERDBOOK_TO", `'${to.replaceAll("'", "''")}'`)])
    : await herdr.exec("osascript", ["-l", "JavaScript", `${herdr.appHome()}/${MOD}/paste.js`, to]);
  if (r.code !== 0) throw new Error(`what was copied can't be read: ${r.stderr.trim()}`);
  const paths = r.stdout.replace(/\r?\n$/, "");
  if (!paths) throw new Error("there is nothing to attach in what was copied");
  return paths.split("\0");
}
const MOD = "mods/herdbook"; // scripts/panel.sh puts a development copy's name here

// ---- the unsaved text of a space

// `doc`: { space, draft }, and `had` what the file should still say.
export const readDraft = async (doc) => (ON ? (await ask(["far", "draft", doc.space])).text : herdr.readTextFile(doc.draft));
export async function writeDraft(doc, text, had) {
  if (ON) return void (await ask(["far", "draft", doc.space, `--text=${text}`]));
  await herdr.writeTextFile(doc.draft, text, had);
}
