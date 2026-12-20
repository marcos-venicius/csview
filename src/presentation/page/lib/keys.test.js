import assert from "node:assert/strict";
import { test } from "node:test";

import { keyName, matches, parse, tooltip } from "./keys.js";

const press = (key, held = {}) => ({
  key,
  ctrlKey: held.ctrl === true,
  shiftKey: held.shift === true,
  altKey: held.alt === true,
});

test("reads combinations", () => {
  assert.deepEqual(parse("Ctrl+Shift+Z"), { ctrl: true, shift: true, alt: false, key: "Z" });
  assert.deepEqual(parse("Alt+↓"), { ctrl: false, shift: false, alt: true, key: "↓" });
  assert.deepEqual(parse("F1"), { ctrl: false, shift: false, alt: false, key: "F1" });
  assert.deepEqual(parse("Ctrl+o"), { ctrl: true, shift: false, alt: false, key: "O" });
});

test("a modifier on its own is the key", () => {
  assert.deepEqual(parse("Ctrl"), { ctrl: false, shift: false, alt: false, key: "Ctrl" });
  assert.deepEqual(parse("Shift+Alt"), { ctrl: false, shift: true, alt: false, key: "Alt" });
});

test("a plus sign can be the key", () => {
  assert.deepEqual(parse("Ctrl++"), { ctrl: true, shift: false, alt: false, key: "+" });
  assert.deepEqual(parse("+"), { ctrl: false, shift: false, alt: false, key: "+" });
});

test("names keys as the table does", () => {
  assert.equal(keyName("Escape"), "Esc");
  assert.equal(keyName(" "), "Space");
  assert.equal(keyName("ArrowUp"), "↑");
  assert.equal(keyName("ArrowDown"), "↓");
  assert.equal(keyName("ArrowLeft"), "←");
  assert.equal(keyName("ArrowRight"), "→");
  assert.equal(keyName("PageUp"), "PgUp");
  assert.equal(keyName("PageDown"), "PgDn");
  assert.equal(keyName("o"), "O");
  assert.equal(keyName("Home"), "Home");
});

test("matches only the exact modifiers", () => {
  assert.ok(matches(press("o", { ctrl: true }), "Ctrl+O"));
  assert.ok(matches(press("O", { ctrl: true }), "Ctrl+O"));
  assert.ok(!matches(press("o"), "Ctrl+O"));
  assert.ok(!matches(press("o", { ctrl: true, shift: true }), "Ctrl+O"));
  assert.ok(!matches(press("o", { ctrl: true, alt: true }), "Ctrl+O"));
  assert.ok(!matches(press("p", { ctrl: true }), "Ctrl+O"));
  assert.ok(matches(press("Z", { ctrl: true, shift: true }), "Ctrl+Shift+Z"));
  assert.ok(matches(press("ArrowDown", { alt: true }), "Alt+↓"));
  assert.ok(matches(press("Escape"), "Esc"));
});

test("tooltips show the keys", () => {
  assert.equal(tooltip("Redo", ["Ctrl+Shift+Z", "Ctrl+Y"]), "Redo (Ctrl+Shift+Z / Ctrl+Y)");
  assert.equal(tooltip("Open", ["Ctrl+O"]), "Open (Ctrl+O)");
  assert.equal(tooltip("Clear", []), "Clear");
  assert.equal(tooltip("Clear", undefined), "Clear");
});
