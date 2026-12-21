import assert from "node:assert/strict";
import { test } from "node:test";

import { ARROW_STEP, scrollKeyDelta, scrollToShow } from "./scrolling.js";

test("the arrows move a step", () => {
  assert.equal(ARROW_STEP, 40);
  assert.equal(scrollKeyDelta("ArrowDown", 400), 40);
  assert.equal(scrollKeyDelta("ArrowUp", 400), -40);
});

test("a page keeps a step of what was shown", () => {
  assert.equal(scrollKeyDelta("PageDown", 400), 360);
  assert.equal(scrollKeyDelta("PageUp", 400), -360);
  assert.equal(scrollKeyDelta("PageDown", 50), 40, "never less than a step");
  assert.equal(scrollKeyDelta("PageUp", 80), -40);
});

test("Home and End go all the way", () => {
  assert.equal(scrollKeyDelta("End", 400), Number.POSITIVE_INFINITY);
  assert.equal(scrollKeyDelta("Home", 400), Number.NEGATIVE_INFINITY);
});

test("other keys do not scroll", () => {
  assert.equal(scrollKeyDelta("a", 400), null);
  assert.equal(scrollKeyDelta("Tab", 400), null);
  assert.equal(scrollKeyDelta(" ", 400), null);
});

test("a line already shown keeps the scroll", () => {
  // A box 35 high, 8 in at each end: 19 of content shows.
  assert.equal(scrollToShow(0, 8, 19, 35, 8), 0);
  assert.equal(scrollToShow(19, 27, 19, 35, 8), 19);
});

test("a line below scrolls down just far enough", () => {
  assert.equal(scrollToShow(0, 27, 19, 35, 8), 19);
  assert.equal(scrollToShow(0, 84, 19, 35, 8), 76);
  assert.equal(scrollToShow(0, 9, 19, 35, 8), 1, "one pixel past");
});

test("a line above scrolls up to it, never past the top", () => {
  assert.equal(scrollToShow(76, 27, 19, 35, 8), 19);
  assert.equal(scrollToShow(76, 8, 19, 35, 8), 0);
  assert.equal(scrollToShow(76, 2, 19, 35, 8), 0);
  assert.equal(scrollToShow(20, 27, 19, 35, 8), 19, "one pixel above");
});

test("in a taller box a line shown anywhere keeps the scroll", () => {
  // A box 100 high: content shows from scrollTop + 8 to scrollTop + 92.
  assert.equal(scrollToShow(10, 30, 19, 100, 8), 10);
  assert.equal(scrollToShow(10, 18, 19, 100, 8), 10, "right at the top");
  assert.equal(scrollToShow(10, 83, 19, 100, 8), 10, "right at the bottom");
});

test("in a taller box a line below ends at the bottom", () => {
  assert.equal(scrollToShow(0, 100, 19, 50, 8), 77);
});

test("a line taller than the box shows its end", () => {
  assert.equal(scrollToShow(10, 18, 30, 35, 8), 21);
});
