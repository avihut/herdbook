// What scripts/panel.sh puts in the Herdr app.
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import "./host/use.js";
import { host } from "./host/herdr.js";

const root = join(import.meta.dirname, "..");
const app = mkdtempSync(join(tmpdir(), "herdbook-app-"));
after(() => rmSync(app, { recursive: true, force: true }));
mkdirSync(join(app, "mods"));
const install = (...args) => {
  const r = spawnSync("sh", [join(root, "scripts/panel.sh"), ...args], { encoding: "utf8", env: { ...process.env, HERDR_APP_HOME: app } });
  assert.equal(r.status, 0, r.stderr);
};
const read = (file) => readFileSync(join(app, "mods", file), "utf8");

test("the real panel is installed as it is", () => {
  install("herdbook", "/bin/herdbook");
  for (const file of ["herdbook/mod.json", "herdbook/main.js", "herdbook-toggle/mod.json", "herdbook-toggle/main.js", "herdbook-toggle/place.js", "herdbook-focus/main.js"]) {
    assert.equal(read(file), readFileSync(join(root, "mods", file), "utf8"), file);
  }
});

test("a development copy opens in a pane, and leaves the real panel alone", async () => {
  install("herdbook-dev", "/bin/herdbook", join(app, "list"));
  assert.equal(JSON.parse(read("herdbook-dev/mod.json")).overlay, undefined, "a window would move when a task is dragged");
  const [{ command, args }] = JSON.parse(read("herdbook-dev-toggle/mod.json")).palette;
  assert.deepEqual([command, args], ["mod.open", { name: "herdbook-dev-toggle" }]);
  assert.doesNotMatch(read("herdbook-dev-toggle/main.js"), /"herdbook(?!-dev)/);

  const { default: Toggle } = await import(pathToFileURL(join(app, "mods/herdbook-dev-toggle/main.js")));
  const use = (panes, here) => {
    Object.assign(host, { props: { overlay: "o9" }, panes, focused: here, ran: [], layout: null });
    new Toggle().init();
    return host.ran;
  };
  const chat = { terminal: "t7", tab: "b1", pane: "p1" };
  const real = { tab: "b1", pane: "p2", mod: "herdbook" }, copy = { tab: "b1", pane: "p3", mod: "herdbook-dev" };
  // The real one is open beside the chat already. That is not the copy.
  assert.deepEqual(use([real], chat), [["pane.split", { direction: "right", mod: "herdbook-dev" }], ["overlay.close", "o9"]]);
  assert.deepEqual(use([real, copy], chat), [["pane.focus", { pane: "p3" }], ["herdbook-dev.focus"], ["overlay.close", "o9"]]);
  assert.deepEqual(use([real, copy], { tab: "b1", pane: "p3" }), [["herdbook-dev.hide"], ["overlay.close", "o9"]]);
});
