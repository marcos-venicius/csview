import assert from "node:assert/strict";
import { test } from "node:test";
import { actionOf, endOf, jumped, placed, stepped } from "./dropdown.js";

const closed = { alt: false, ctrl: false, open: false };
const open = { alt: false, ctrl: false, open: true };

test("closed, Enter, Space and Alt+Down open the list", () => {
  assert.equal(actionOf("Enter", closed), "open");
  assert.equal(actionOf(" ", closed), "open");
  assert.equal(actionOf("ArrowDown", { ...closed, alt: true }), "open");
});

test("closed, Up and Down change the value at once", () => {
  assert.equal(actionOf("ArrowDown", closed), "step-down");
  assert.equal(actionOf("ArrowUp", closed), "step-up");
  assert.equal(actionOf("ArrowUp", { ...closed, alt: true }), null);
});

test("closed, Esc, Tab, Home and End are left to the page", () => {
  for (const key of ["Escape", "Tab", "Home", "End", "PageDown", "F2"]) {
    assert.equal(actionOf(key, closed), null, key);
  }
});

test("open, the keys move, choose and close", () => {
  assert.equal(actionOf("ArrowDown", open), "step-down");
  assert.equal(actionOf("ArrowUp", open), "step-up");
  assert.equal(actionOf("Home", open), "first");
  assert.equal(actionOf("End", open), "last");
  assert.equal(actionOf("Enter", open), "choose");
  assert.equal(actionOf(" ", open), "choose");
  assert.equal(actionOf("Escape", open), "cancel");
  assert.equal(actionOf("Tab", open), "choose-and-leave");
  assert.equal(actionOf("ArrowDown", { ...open, alt: true }), null);
  assert.equal(actionOf("PageDown", open), null);
});

test("a letter, open or closed, jumps", () => {
  assert.equal(actionOf("s", closed), "jump");
  assert.equal(actionOf("S", open), "jump");
  assert.equal(actionOf("ç", open), "jump");
  assert.equal(actionOf("…", closed), "jump");
  assert.equal(actionOf("s", { ...closed, alt: true }), null);
});

test("keys held with Ctrl are left alone", () => {
  for (const key of ["Enter", "ArrowDown", "Escape", "s"]) {
    assert.equal(actionOf(key, { ...open, ctrl: true }), null, key);
    assert.equal(actionOf(key, { ...closed, ctrl: true }), null, key);
  }
});

test("named keys are no letter", () => {
  assert.equal(actionOf("Shift", closed), null);
  assert.equal(actionOf("Backspace", open), null);
  assert.equal(actionOf("\t", closed), null);
});

const options = [
  { label: "Automatic", disabled: false },
  { label: "comma", disabled: true },
  { label: "semicolon", disabled: false },
  { label: "  Tab", disabled: false },
  { label: "Other…", disabled: true },
];

test("a step skips disabled options and stops at the ends", () => {
  assert.equal(stepped(options, 0, 1), 2);
  assert.equal(stepped(options, 2, -1), 0);
  assert.equal(stepped(options, 2, 1), 3);
  assert.equal(stepped(options, 3, 1), 3, "only a disabled one past it");
  assert.equal(stepped(options, 0, -1), 0, "nothing before the first");
});

test("the ends are the first and last options that can be chosen", () => {
  assert.equal(endOf(options, "first"), 0);
  assert.equal(endOf(options, "last"), 3);
  const none = [{ label: "x", disabled: true }];
  assert.equal(endOf(none, "first"), -1);
  assert.equal(endOf(none, "last"), -1);
  assert.equal(endOf([{ label: "a", disabled: true }, ...options], "first"), 1);
});

test("a letter reaches the next option that starts with it, coming round", () => {
  const cities = [
    { label: "Belém", disabled: false },
    { label: "Natal", disabled: false },
    { label: "Brasília", disabled: false },
    { label: "Boa Vista", disabled: true },
  ];
  assert.equal(jumped(cities, 0, "b"), 2);
  assert.equal(jumped(cities, 2, "B"), 0, "past the end, and the disabled one");
  assert.equal(jumped(cities, 0, "n"), 1);
  assert.equal(jumped(cities, 1, "n"), 1, "itself, once round");
  assert.equal(jumped(cities, 0, "z"), -1);
  assert.equal(jumped(options, 0, "t"), 3, "spaces before the label do not count");
});

test("the list goes under the trigger while it fits", () => {
  const trigger = { top: 100, bottom: 130 };
  assert.deepEqual(placed(trigger, 200, 800, 4), { top: 134, above: false });
  assert.deepEqual(placed(trigger, 666, 800, 4), { top: 134, above: false }, "just fits");
});

test("over the trigger when there is no room below and more above", () => {
  const trigger = { top: 600, bottom: 630 };
  assert.deepEqual(placed(trigger, 200, 700, 4), { top: 396, above: true });
  assert.deepEqual(placed(trigger, 700, 700, 4), { top: 4, above: true }, "kept inside");
});

test("under it, even if it does not fit, when there is less room above", () => {
  const trigger = { top: 300, bottom: 330 };
  assert.deepEqual(placed(trigger, 500, 700, 4), { top: 334, above: false });
  assert.deepEqual(placed({ top: 335, bottom: 365 }, 500, 700, 4).above, false, "equal room");
});

test("under it while it fits, even with more room above", () => {
  // 166 pixels below, 496 above.
  const trigger = { top: 500, bottom: 530 };
  assert.deepEqual(placed(trigger, 100, 700, 4), { top: 534, above: false });
  assert.deepEqual(placed(trigger, 166, 700, 4), { top: 534, above: false }, "just fits");
  assert.deepEqual(placed(trigger, 167, 700, 4), { top: 329, above: true }, "a pixel too tall");
});
