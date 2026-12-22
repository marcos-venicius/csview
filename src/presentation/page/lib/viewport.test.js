import assert from "node:assert/strict";
import { test } from "node:test";

import {
  clampTop,
  columnAt,
  columnOffsets,
  columnOnScreen,
  ensureColumnVisible,
  ensureVisible,
  MIN_THUMB,
  maxTop,
  ROW_HEIGHT,
  rowAt,
  thumb,
  topFromThumb,
  visibleColumns,
  visibleRows,
  wheelPixels,
  wheelRows,
} from "./viewport.js";

test("the last screenful is the limit", () => {
  assert.equal(maxTop(100, 10), 90);
  assert.equal(maxTop(5, 10), 0);
  assert.equal(maxTop(10, 10), 0);
  assert.equal(clampTop(-3, 100, 10), 0);
  assert.equal(clampTop(95, 100, 10), 90);
  assert.equal(clampTop(42.5, 100, 10), 42.5);
});

test("rows on screen", () => {
  assert.deepEqual(visibleRows(0, 10, 100), { first: 0, count: 10, offset: 0 });
  assert.deepEqual(visibleRows(4.5, 10, 100), { first: 4, count: 11, offset: 0.5 });
  assert.deepEqual(visibleRows(0, 10.5, 100), { first: 0, count: 11, offset: 0 });
  assert.deepEqual(visibleRows(0, 10, 3), { first: 0, count: 3, offset: 0 });
  assert.deepEqual(visibleRows(0, 10, 0), { first: 0, count: 0, offset: 0 });
  assert.deepEqual(visibleRows(5, 10, 3), { first: 5, count: 0, offset: 0 });
});

test("bringing a row on screen", () => {
  assert.equal(ensureVisible(10, 12, 10), 10);
  assert.equal(ensureVisible(10, 10, 10), 10);
  assert.equal(ensureVisible(10, 5, 10), 5);
  assert.equal(ensureVisible(10, 19, 10), 10);
  assert.equal(ensureVisible(10, 20, 10), 11);
  assert.equal(ensureVisible(10, 20, 10.5), 11);
  assert.equal(ensureVisible(10.5, 10, 10), 10);
  assert.equal(ensureVisible(10, 20, 0.5), 20);
});

test("the thumb", () => {
  assert.deepEqual(thumb(0, 5, 10, 400), { size: 400, position: 0 });
  assert.deepEqual(thumb(0, 10, 10, 400), { size: 400, position: 0 });
  assert.deepEqual(thumb(0, 40, 10, 400), { size: 100, position: 0 });
  assert.deepEqual(thumb(30, 40, 10, 400), { size: 100, position: 300 });
  assert.deepEqual(thumb(15, 40, 10, 400), { size: 100, position: 150 });
  assert.deepEqual(thumb(0, 50_000_000, 30, 400), { size: MIN_THUMB, position: 0 });
  assert.equal(thumb(49_999_970, 50_000_000, 30, 400).position, 400 - MIN_THUMB);
  assert.equal(thumb(0, 11, 10, 10).size, 10);
});

test("dragging the thumb", () => {
  assert.equal(topFromThumb(0, 40, 10, 400), 0);
  assert.equal(topFromThumb(150, 40, 10, 400), 15);
  assert.equal(topFromThumb(300, 40, 10, 400), 30);
  assert.equal(topFromThumb(999, 40, 10, 400), 30);
  assert.equal(topFromThumb(-5, 40, 10, 400), 0);
  assert.equal(topFromThumb(100, 5, 10, 400), 0);
  // A track too short for anything but a full thumb cannot scroll.
  assert.equal(topFromThumb(5, 40, 10, 10), 0);
  assert.equal(topFromThumb(0, 40, 10, 10), 0);
  for (const top of [0, 7, 22.5, 30]) {
    const { position } = thumb(top, 40, 10, 400);
    assert.equal(topFromThumb(position, 40, 10, 400), top);
  }
});

test("wheel deltas in each unit", () => {
  assert.equal(wheelRows(ROW_HEIGHT * 3, 0, 20, 1), 3);
  assert.equal(wheelRows(ROW_HEIGHT * 3, 0, 20, 1.5), 2);
  assert.equal(wheelRows(-2, 1, 20, 2), -2);
  assert.equal(wheelRows(1, 2, 20, 2), 20);
  assert.equal(wheelRows(-1, 2, 20, 2), -20);
});

test("the wheel sideways", () => {
  assert.equal(wheelPixels(60, 0, 800, 1), 60);
  assert.equal(wheelPixels(60, 0, 800, 1.5), 40);
  assert.equal(wheelPixels(-2, 1, 800, 2), -2 * ROW_HEIGHT);
  assert.equal(wheelPixels(1, 2, 800, 2), 800);
});

test("column offsets", () => {
  assert.deepEqual(columnOffsets([]), [0]);
  assert.deepEqual(columnOffsets([100, 50, 80]), [0, 100, 150, 230]);
});

test("columns on screen", () => {
  const offsets = columnOffsets([100, 50, 80, 120]);
  assert.deepEqual(visibleColumns(offsets, 0, 120), { first: 0, end: 2 });
  assert.deepEqual(visibleColumns(offsets, 0, 100), { first: 0, end: 1 });
  assert.deepEqual(visibleColumns(offsets, 100, 50), { first: 1, end: 2 });
  assert.deepEqual(visibleColumns(offsets, 99, 2), { first: 0, end: 2 });
  assert.deepEqual(visibleColumns(offsets, 160, 1000), { first: 2, end: 4 });
  assert.deepEqual(visibleColumns(offsets, 0, 1000), { first: 0, end: 4 });
  assert.deepEqual(visibleColumns(columnOffsets([]), 0, 500), { first: 0, end: 0 });
  assert.deepEqual(visibleColumns(offsets, 5000, 100), { first: 4, end: 4 });
  assert.deepEqual(visibleColumns(offsets, 350, 100), { first: 4, end: 4 });
});

test("bringing a column on screen", () => {
  const offsets = columnOffsets([100, 50, 80, 120]);
  assert.equal(ensureColumnVisible(offsets, 1, 0, 200), 0);
  assert.equal(ensureColumnVisible(offsets, 0, 120, 200), 0);
  assert.equal(ensureColumnVisible(offsets, 3, 0, 200), 150);
  assert.equal(ensureColumnVisible(offsets, 2, 0, 230), 0);
  assert.equal(ensureColumnVisible(offsets, 2, 0, 229), 1);
  assert.equal(ensureColumnVisible(offsets, 3, 0, 100), 230);
  assert.equal(ensureColumnVisible(offsets, 1, 100, 50), 100);
});

test("a column comes out from under the one frozen", () => {
  const offsets = columnOffsets([100, 50, 80, 120]);
  // Scrolled 200: column 2 starts at 150, under the first 100 pixels.
  assert.equal(ensureColumnVisible(offsets, 2, 200, 300, 0), 50);
  assert.equal(ensureColumnVisible(offsets, 1, 120, 300, 0), 0, "never before the start");
  assert.equal(ensureColumnVisible(offsets, 3, 0, 300, 0), 50, "its end on screen");
  assert.equal(ensureColumnVisible(offsets, 3, 140, 300, 0), 130, "past the one frozen");
  assert.equal(ensureColumnVisible(offsets, 0, 200, 300, 0), 200, "the one frozen stays");
  assert.equal(ensureColumnVisible(offsets, 2, 200, 300, -1), 150, "none frozen");
  // The first column shown frozen, after one hidden.
  const hidden = columnOffsets([0, 100, 80]);
  assert.equal(ensureColumnVisible(hidden, 2, 150, 300, 1), 0);
});

test("the row under the pointer, kept within the rows", () => {
  assert.equal(rowAt(10, 0, 100), 10);
  assert.equal(rowAt(10.5, ROW_HEIGHT * 0.4, 100), 10);
  assert.equal(rowAt(10.5, ROW_HEIGHT * 0.5, 100), 11);
  assert.equal(rowAt(10, ROW_HEIGHT * 3, 100), 13);
  assert.equal(rowAt(0, -5, 100), 0, "above the grid");
  assert.equal(rowAt(95, ROW_HEIGHT * 10, 100), 99, "below the last row");
  assert.equal(rowAt(0, 50, 0), 0, "no rows");
});

test("the column under the pointer, kept within the columns", () => {
  const offsets = columnOffsets([100, 50, 80]);
  assert.equal(columnAt(offsets, 0), 0);
  assert.equal(columnAt(offsets, 99), 0);
  assert.equal(columnAt(offsets, 100), 1);
  assert.equal(columnAt(offsets, 229), 2);
  assert.equal(columnAt(offsets, 230), 2, "past the last column");
  assert.equal(columnAt(offsets, -10), 0, "left of the first");
  assert.equal(columnAt([0], 10), 0, "no columns");
});

test("the column under the pointer with one frozen", () => {
  const offsets = columnOffsets([100, 50, 80]);
  assert.equal(columnOnScreen(offsets, 99, 120, 0), 0, "over the one frozen");
  assert.equal(columnOnScreen(offsets, 100, 120, 0), 2);
  assert.equal(columnOnScreen(offsets, 10, 120, -1), 1, "none frozen");
  assert.equal(columnOnScreen(offsets, -5, 120, -1), 1, "left of the grid, none frozen");
  const hidden = columnOffsets([0, 100, 80]);
  assert.equal(columnOnScreen(hidden, 99, 50, 1), 1);
  assert.equal(columnOnScreen(hidden, 100, 50, 1), 2);
});
