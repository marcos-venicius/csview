import assert from "node:assert/strict";
import { test } from "node:test";

import { translator } from "./i18n.js";
import {
  block,
  CONFIRM_ABOVE,
  cellCount,
  copySize,
  extend,
  holds,
  isRange,
  rangeOf,
  selectionText,
  single,
  sumFormat,
  wholeColumns,
  wholeRows,
} from "./selection.js";

const size = { rows: 100, columns: 5, pageRows: 20 };
// Like a KeyboardEvent, whose fields are its prototype's, not its own.
const key = (name, held = {}) =>
  Object.create({
    key: name,
    ctrlKey: held.ctrl === true,
    shiftKey: held.shift === true,
    altKey: held.alt === true,
  });
const t = translator({
  "selection.counting": "Counting… {percent}%",
  "selection.count": "Count: {count}",
  "selection.sum": "Sum: {sum}",
});
const count = (value) => value.toLocaleString("pt-BR");

test("the active cell alone", () => {
  const active = { row: 4, column: 2 };
  const selection = single(active);
  assert.deepEqual(selection, { end: { row: 4, column: 2 }, whole: null });
  assert.notEqual(selection.end, active, "a copy, not the active cell itself");
  const selected = block(active, selection, size);
  assert.deepEqual(selected, { top: 4, bottom: 4, left: 2, right: 2, toEnd: false });
  assert.equal(cellCount(selected), 1);
  assert.equal(isRange(selected), false);
});

test("a block between two corners, either way round", () => {
  const selection = { end: { row: 1, column: 4 }, whole: null };
  const selected = block({ row: 3, column: 2 }, selection, size);
  assert.deepEqual(selected, { top: 1, bottom: 3, left: 2, right: 4, toEnd: false });
  assert.equal(cellCount(selected), 9);
  assert.equal(isRange(selected), true);
  assert.deepEqual(rangeOf(selected), { firstRow: 1, lastRow: 3, firstColumn: 2, lastColumn: 4 });
  assert.deepEqual(
    block({ row: 1, column: 4 }, { end: { row: 3, column: 2 }, whole: null }, size),
    selected,
  );
});

test("whole rows, whole columns and everything", () => {
  const active = { row: 7, column: 3 };
  const end = { row: 9, column: 1 };
  assert.deepEqual(block(active, { end, whole: "rows" }, size), {
    top: 7,
    bottom: 9,
    left: 0,
    right: 4,
    toEnd: false,
  });
  const columns = block(active, { end, whole: "columns" }, size);
  assert.deepEqual(columns, { top: 0, bottom: 99, left: 1, right: 3, toEnd: true });
  assert.deepEqual(rangeOf(columns), {
    firstRow: 0,
    lastRow: null,
    firstColumn: 1,
    lastColumn: 3,
  });
  assert.deepEqual(block(active, { end, whole: "all" }, size), {
    top: 0,
    bottom: 99,
    left: 0,
    right: 4,
    toEnd: true,
  });
  // A whole column of a file with one row is still more than one cell.
  const one = block(active, { end: active, whole: "columns" }, { rows: 1, columns: 5 });
  assert.equal(cellCount(one), 1);
  assert.equal(isRange(one), true);
});

test("which cells a block holds", () => {
  const selected = { top: 2, bottom: 4, left: 1, right: 3 };
  assert.equal(holds(selected, 2, 1), true);
  assert.equal(holds(selected, 4, 3), true);
  assert.equal(holds(selected, 1, 2), false);
  assert.equal(holds(selected, 5, 2), false);
  assert.equal(holds(selected, 3, 0), false);
  assert.equal(holds(selected, 3, 4), false);
  assert.equal(cellCount({ top: 0, bottom: -1, left: 0, right: 2 }), 0, "no rows");
  assert.equal(cellCount({ top: 0, bottom: 2, left: 3, right: 2 }), 0, "no columns");
});

test("Shift moves the other corner", () => {
  const selection = { end: { row: 50, column: 2 }, whole: null };
  assert.deepEqual(extend(selection, key("ArrowDown", { shift: true }), size), {
    end: { row: 51, column: 2 },
    whole: null,
  });
  assert.deepEqual(extend(selection, key("ArrowLeft", { shift: true, ctrl: true }), size), {
    end: { row: 50, column: 0 },
    whole: null,
  });
  assert.deepEqual(
    extend({ ...selection, whole: "rows" }, key("PageDown", { shift: true }), size),
    {
      end: { row: 70, column: 2 },
      whole: "rows",
    },
  );
  assert.equal(extend(selection, key("ArrowDown"), size), null, "no Shift: the active cell moves");
  assert.equal(extend(selection, key("Tab", { shift: true }), size), null, "Shift+Tab moves left");
  assert.equal(extend(selection, key("x", { shift: true }), size), null);
  // Shift+Alt is no move.
  assert.equal(extend(selection, key("ArrowDown", { shift: true, alt: true }), size), null);
  // WebKitGTK may name the key only by its physical key.
  const unidentified = Object.create({
    key: "Unidentified",
    code: "ArrowUp",
    ctrlKey: false,
    shiftKey: true,
    altKey: false,
  });
  assert.deepEqual(extend(selection, unidentified, size), {
    end: { row: 49, column: 2 },
    whole: null,
  });
});

test("Shift+Space and Ctrl+Space grow to whole rows and columns", () => {
  const end = { row: 3, column: 1 };
  assert.deepEqual(wholeRows({ end, whole: null }), { end, whole: "rows" });
  assert.deepEqual(wholeRows({ end, whole: "rows" }), { end, whole: "rows" });
  assert.deepEqual(wholeRows({ end, whole: "columns" }), { end, whole: "all" });
  assert.deepEqual(wholeRows({ end, whole: "all" }), { end, whole: "all" });
  assert.deepEqual(wholeColumns({ end, whole: null }), { end, whole: "columns" });
  assert.deepEqual(wholeColumns({ end, whole: "columns" }), { end, whole: "columns" });
  assert.deepEqual(wholeColumns({ end, whole: "rows" }), { end, whole: "all" });
  assert.deepEqual(wholeColumns({ end, whole: "all" }), { end, whole: "all" });
});

test("how much a copy takes", () => {
  const doc = { bytes: 1000, rows: 100, estimatedRows: 90, complete: true, columns: [{}, {}] };
  assert.equal(CONFIRM_ABOVE, 1_000_000);
  // Half the rows, one column of two: a quarter.
  assert.equal(copySize(doc, { top: 0, bottom: 49, left: 1, right: 1 }, 100), 250);
  // Past the rows shown counts only those shown.
  assert.equal(copySize(doc, { top: 50, bottom: 99, left: 0, right: 1 }, 60), 100);
  assert.equal(copySize(doc, { top: 70, bottom: 99, left: 0, right: 1 }, 60), 0);
  // While indexing, of the rows expected.
  const indexing = { ...doc, complete: false, rows: 10, estimatedRows: 200 };
  assert.equal(copySize(indexing, { top: 0, bottom: 99, left: 0, right: 1 }, 100), 500);
  const empty = { ...doc, rows: 0 };
  assert.equal(copySize(empty, { top: 0, bottom: 0, left: 0, right: 1 }, 1), 1000);
});

test("sums in the interface's style, every digit kept", () => {
  const br = sumFormat("pt-BR");
  assert.equal(br("1234567.891"), "1.234.567,891");
  assert.equal(br("-1234.5"), "-1.234,5");
  assert.equal(br("123"), "123");
  assert.equal(br("-0.04"), "-0,04");
  assert.equal(br("-123456"), "-123.456");
  assert.equal(br("12345678901234567890.25"), "12.345.678.901.234.567.890,25");
  const us = sumFormat("en-US");
  assert.equal(us("1234.50"), "1,234.50");
  assert.equal(us("1000"), "1,000");
});

test("what the status bar says of the selection", () => {
  const sum = sumFormat("pt-BR");
  assert.equal(selectionText(t, count, sum, null), "");
  assert.equal(
    selectionText(t, count, sum, { percent: 42, count: null, sum: null }),
    "Counting… 42%",
  );
  assert.equal(
    selectionText(t, count, sum, { percent: 100, count: 1234, sum: null }),
    "Count: 1.234",
  );
  assert.equal(
    selectionText(t, count, sum, { percent: 100, count: 3, sum: "1234.5" }),
    "Count: 3 · Sum: 1.234,5",
  );
});
