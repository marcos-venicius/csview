import assert from "node:assert/strict";
import { test } from "node:test";

import { navigate } from "./navigation.js";

const size = { rows: 100, columns: 5, pageRows: 20 };
const middle = { row: 50, column: 2 };
const key = (name, held = {}) => ({
  key: name,
  ctrlKey: held.ctrl === true,
  shiftKey: held.shift === true,
  altKey: held.alt === true,
});

test("arrows move one cell", () => {
  assert.deepEqual(navigate(middle, key("ArrowUp"), size), { row: 49, column: 2 });
  assert.deepEqual(navigate(middle, key("ArrowDown"), size), { row: 51, column: 2 });
  assert.deepEqual(navigate(middle, key("ArrowLeft"), size), { row: 50, column: 1 });
  assert.deepEqual(navigate(middle, key("ArrowRight"), size), { row: 50, column: 3 });
});

test("Ctrl and an arrow go to the edge", () => {
  const ctrl = { ctrl: true };
  assert.deepEqual(navigate(middle, key("ArrowUp", ctrl), size), { row: 0, column: 2 });
  assert.deepEqual(navigate(middle, key("ArrowDown", ctrl), size), { row: 99, column: 2 });
  assert.deepEqual(navigate(middle, key("ArrowLeft", ctrl), size), { row: 50, column: 0 });
  assert.deepEqual(navigate(middle, key("ArrowRight", ctrl), size), { row: 50, column: 4 });
});

test("the edges hold", () => {
  const corner = { row: 0, column: 0 };
  assert.deepEqual(navigate(corner, key("ArrowUp"), size), corner);
  assert.deepEqual(navigate(corner, key("ArrowLeft"), size), corner);
  const last = { row: 99, column: 4 };
  assert.deepEqual(navigate(last, key("ArrowDown"), size), last);
  assert.deepEqual(navigate(last, key("ArrowRight"), size), last);
  assert.deepEqual(navigate(last, key("Tab"), size), last);
});

test("pages", () => {
  assert.deepEqual(navigate(middle, key("PageUp"), size), { row: 30, column: 2 });
  assert.deepEqual(navigate(middle, key("PageDown"), size), { row: 70, column: 2 });
  assert.deepEqual(navigate({ row: 5, column: 2 }, key("PageUp"), size), { row: 0, column: 2 });
  assert.deepEqual(navigate({ row: 95, column: 2 }, key("PageDown"), size), {
    row: 99,
    column: 2,
  });
  assert.equal(navigate(middle, key("PageUp", { ctrl: true }), size), null);
  assert.equal(navigate(middle, key("PageDown", { ctrl: true }), size), null);
});

test("Home and End", () => {
  assert.deepEqual(navigate(middle, key("Home"), size), { row: 50, column: 0 });
  assert.deepEqual(navigate(middle, key("End"), size), { row: 50, column: 4 });
  assert.deepEqual(navigate(middle, key("Home", { ctrl: true }), size), { row: 0, column: 0 });
  assert.deepEqual(navigate(middle, key("End", { ctrl: true }), size), { row: 99, column: 4 });
});

test("Tab moves right and Shift Tab left", () => {
  assert.deepEqual(navigate(middle, key("Tab"), size), { row: 50, column: 3 });
  assert.deepEqual(navigate(middle, key("Tab", { shift: true }), size), { row: 50, column: 1 });
  assert.equal(navigate(middle, key("Tab", { ctrl: true }), size), null);
});

test("other keys and modifiers do not move", () => {
  assert.equal(navigate(middle, key("a"), size), null);
  assert.equal(navigate(middle, key("Enter"), size), null);
  assert.equal(navigate(middle, key("ArrowDown", { shift: true }), size), null);
  assert.equal(navigate(middle, key("ArrowDown", { alt: true }), size), null);
});

test("an empty grid has nowhere to go", () => {
  assert.equal(navigate(middle, key("ArrowDown"), { ...size, rows: 0 }), null);
  assert.equal(navigate(middle, key("ArrowDown"), { ...size, columns: 0 }), null);
});

test("Shift+Tab moves left as WebKitGTK sends it", () => {
  const shiftTab = {
    key: "Unidentified",
    code: "Tab",
    ctrlKey: false,
    shiftKey: true,
    altKey: false,
  };
  assert.deepEqual(navigate(middle, shiftTab, size), { row: 50, column: 1 });
  assert.equal(navigate(middle, { ...shiftTab, ctrlKey: true }, size), null);
});
