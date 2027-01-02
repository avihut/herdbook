// The list, what it takes from other files, and the pane that extends it are
// one object in the end. A field with the name of a method takes its place, and
// what calls it stops with "not a function", if anybody ever gets there.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (file) => readFileSync(new URL(`../mods/${file}`, import.meta.url), "utf8");
const own = ["main", "history", "text", "whole", "away"].map((name) => `herdbook/${name}.js`);
const METHOD = /^  (?:async )?(\w+)\(.*\) \{/gm;
const FIELD = /\bthis\.(\w+)(?:, this\.\w+)* (?:\?\?)?= /g;
const all = (file, what) => [...read(file).matchAll(what)].map(([, name]) => name);

test("no field has the name of a method", () => {
  const files = [...own, "herdbook-read/main.js"];
  const methods = new Set(files.flatMap((file) => all(file, METHOD)));
  assert.ok(methods.size > 200, "they were found");
  for (const file of files) for (const field of all(file, FIELD)) assert.ok(!methods.has(field), `this.${field} in ${file}`);
});

test("no file takes a method of another one away", () => {
  const seen = new Map();
  for (const file of own) for (const name of new Set(all(file, METHOD))) {
    assert.ok(!seen.has(name), `${name} is in ${file} and in ${seen.get(name)}`);
    seen.set(name, file);
  }
});
