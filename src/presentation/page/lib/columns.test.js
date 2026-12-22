import assert from "node:assert/strict";
import { test } from "node:test";

import {
  canHide,
  columnsAt,
  dropAt,
  frozenColumn,
  hiddenColumns,
  hiddenRuns,
  MAX_WIDTH,
  MIN_WIDTH,
  moves,
  resized,
  resizedColumns,
  shownNear,
  TITLE_MENU,
  titleAfterInsert,
  titleDue,
  titleMenu,
  wholeColumns,
  widthsOf,
} from "./columns.js";

const t = (key, values) => (values ? `${key} ${JSON.stringify(values)}` : key);
const shortcuts = { insert_rows: ["Ctrl+Alt+="], delete_rows: ["Ctrl+Alt+-", "X"] };
const plain = { hidden: false, frozen: false, hideable: true };

test("whole columns are those of a selection of whole columns", () => {
  const selected = { top: 0, bottom: 9, left: 2, right: 4 };
  assert.deepEqual(wholeColumns(selected, "columns"), { first: 2, count: 3 });
  assert.equal(wholeColumns(selected, null), null);
  assert.equal(wholeColumns(selected, "rows"), null);
  assert.equal(wholeColumns(selected, "all"), null);
});

test("a title's action is on the columns selected when it is one of them", () => {
  const selected = { top: 0, bottom: 9, left: 2, right: 4 };
  assert.deepEqual(columnsAt(selected, "columns", 2), { first: 2, count: 3 });
  assert.deepEqual(columnsAt(selected, "columns", 4), { first: 2, count: 3 });
  assert.deepEqual(columnsAt(selected, "columns", 5), { first: 5, count: 1 });
  assert.deepEqual(columnsAt(selected, "columns", 1), { first: 1, count: 1 });
  assert.deepEqual(columnsAt(selected, null, 3), { first: 3, count: 1 }, "cells, not columns");
});

test("every item of the title menu, with a line before rename", () => {
  const items = titleMenu(t, 1, "1", false, true, shortcuts, plain);
  assert.equal(items.length, TITLE_MENU.length - 1, "unhide only with columns hidden");
  assert.equal(items[4], null);
  assert.equal(items[6], null);
  assert.deepEqual(
    items.slice(7).map((item) => item.action),
    ["hide_columns", "freeze"],
  );
  assert.deepEqual(items[0], {
    action: "insert_columns",
    label: "titlemenu.insert_columns_one",
    keys: "Ctrl+Alt+=",
    disabled: false,
  });
  assert.deepEqual(items[5], {
    action: "rename",
    label: "menu.rename",
    keys: "",
    disabled: false,
  });
  assert.equal(items[3].keys, "Ctrl+Alt+- / X");
  assert.equal(items[1].keys, "");
  assert.equal(items[2].keys, "");
});

test("the labels say how many columns", () => {
  const one = titleMenu(t, 1, "1", false, true, shortcuts, plain);
  assert.equal(one[1].label, "titlemenu.insert_columns_right_one");
  assert.equal(one[2].label, "titlemenu.duplicate_columns_one");
  assert.equal(one[3].label, "titlemenu.delete_columns_one");
  const many = titleMenu(t, 3, "3", false, true, shortcuts, plain);
  assert.equal(many[0].label, 'titlemenu.insert_columns {"count":"3"}');
  assert.equal(many[1].label, 'titlemenu.insert_columns_right {"count":"3"}');
  assert.equal(many[2].label, 'titlemenu.duplicate_columns {"count":"3"}');
  assert.equal(many[3].label, 'titlemenu.delete_columns {"count":"3"}');
  assert.equal(many[5].label, "menu.rename");
});

test("nothing changes a file that cannot; rename wants one titled column", () => {
  const off = (items) => items.filter(Boolean).map((item) => item.disabled);
  const items = (count, locked, titled, keys) =>
    off(titleMenu(t, count, String(count), locked, titled, keys, plain)).join(" ");
  // Insert, insert right, duplicate, delete, rename, hide, freeze.
  assert.equal(items(1, true, true, shortcuts), "true true true true true false false");
  assert.equal(items(1, false, false, shortcuts), "false false false false true false false");
  assert.equal(items(2, false, true, shortcuts), "false false false false true false false");
  assert.equal(items(1, false, true, {}), "false false false false false false false");
  const lastShown = { hidden: true, frozen: false, hideable: false };
  assert.deepEqual(
    titleMenu(t, 1, "1", false, true, shortcuts, lastShown)
      .filter(Boolean)
      .filter((item) => item.disabled)
      .map((item) => item.action),
    ["hide_columns"],
    "hiding the last column shown is off",
  );
  const hiding = { hidden: true, frozen: false, hideable: true };
  assert.deepEqual(off(titleMenu(t, 1, "1", true, true, shortcuts, hiding)).slice(5), [
    false,
    false,
    false,
  ]);
});

test("hiding says how many; freezing says what it will do", () => {
  const one = titleMenu(t, 1, "1", false, true, shortcuts, {
    hidden: true,
    frozen: false,
    hideable: true,
  });
  assert.deepEqual(
    one.slice(7).map((item) => item.label),
    ["titlemenu.hide_columns_one", "titlemenu.unhide_columns", "titlemenu.freeze"],
  );
  const many = titleMenu(t, 4, "4", false, true, shortcuts, {
    hidden: false,
    frozen: true,
    hideable: true,
  });
  assert.deepEqual(
    many.slice(7).map((item) => item.label),
    ['titlemenu.hide_columns {"count":"4"}', "titlemenu.unfreeze"],
  );
});

test("a title dropped goes before the column whose middle is past it", () => {
  const offsets = [0, 100, 150, 250];
  assert.equal(dropAt(offsets, -10), 0);
  assert.equal(dropAt(offsets, 49), 0);
  assert.equal(dropAt(offsets, 50), 1, "the middle goes to the right");
  assert.equal(dropAt(offsets, 124), 1);
  assert.equal(dropAt(offsets, 125), 2);
  assert.equal(dropAt(offsets, 199), 2);
  assert.equal(dropAt(offsets, 200), 3, "after the last");
  assert.equal(dropAt(offsets, 900), 3);
  assert.equal(dropAt([0], 5), 0, "no column");
});

test("columns dropped where they are do not move", () => {
  assert.equal(moves(2, 2, 2), false);
  assert.equal(moves(2, 2, 3), false);
  assert.equal(moves(2, 2, 4), false);
  assert.equal(moves(2, 2, 1), true);
  assert.equal(moves(2, 2, 5), true);
});

const column = (key, hidden = false, width = null) => ({ key, title: key, hidden, width });

test("a column hidden has no width; one set keeps it; the rest are measured", () => {
  const columns = [column("a"), column("b", true, 90), column("c", false, 120)];
  assert.deepEqual(
    widthsOf(columns, (each) => each.title.length * 10),
    [10, 0, 120],
  );
});

test("the column frozen is the first one shown", () => {
  const columns = [column("a", true), column("b"), column("c")];
  assert.equal(frozenColumn(columns, true), 1);
  assert.equal(frozenColumn(columns, false), -1);
  assert.equal(frozenColumn([column("a")], true), 0);
  assert.equal(frozenColumn([column("a", true)], true), -1);
});

test("the runs of columns hidden, and the border that shows each", () => {
  const columns = [
    column("a", true),
    column("b"),
    column("c", true),
    column("d", true),
    column("e"),
    column("f", true),
  ];
  assert.deepEqual(hiddenRuns(columns), [
    { first: 0, count: 1, before: 1, after: null },
    { first: 2, count: 2, before: 4, after: null },
    { first: 5, count: 1, before: null, after: 4 },
  ]);
  assert.deepEqual(hiddenRuns([column("a"), column("b")]), []);
  assert.deepEqual(hiddenRuns([column("a", true)]), [], "none shown to show them");
  assert.deepEqual(hiddenRuns([column("a"), column("b", true), column("c", true)]), [
    { first: 1, count: 2, before: null, after: 0 },
  ]);
});

test("a column resized keeps whole pixels within bounds", () => {
  assert.equal(resized(100, 50, 1), 150);
  assert.equal(resized(100, 50, 2), 125, "screen pixels at 200%");
  assert.equal(resized(100, 25.4, 1), 125);
  assert.equal(resized(100, -500, 1), MIN_WIDTH);
  assert.equal(resized(100, 5000, 1), MAX_WIDTH);
  assert.equal(resized(MIN_WIDTH, 0, 1), MIN_WIDTH);
  assert.equal(resized(MAX_WIDTH, 0, 1), MAX_WIDTH);
});

test("a cell in a column hidden goes to the nearest shown", () => {
  const columns = [column("a"), column("b", true), column("c"), column("d", true)];
  assert.equal(shownNear(columns, 0), 0);
  assert.equal(shownNear(columns, 1), 2, "the next one shown");
  assert.equal(shownNear(columns, 3), 2, "none after: the last one shown");
  assert.equal(shownNear([column("a", true)], 0), -1);
  assert.deepEqual(hiddenColumns(columns), [1, 3]);
  assert.deepEqual(hiddenColumns([column("a")]), []);
});

test("a border resizes the columns selected with its own, or all of them", () => {
  const columns = [column("a"), column("b", true), column("c"), column("d"), column("e")];
  const selected = { top: 0, bottom: 9, left: 1, right: 3 };
  assert.deepEqual(resizedColumns(columns, selected, "all", 4), [0, 2, 3, 4], "all selected");
  assert.deepEqual(resizedColumns(columns, selected, "columns", 2), [2, 3], "hidden left out");
  assert.deepEqual(resizedColumns(columns, selected, "columns", 1), [2, 3]);
  assert.deepEqual(resizedColumns(columns, selected, "columns", 3), [2, 3]);
  assert.deepEqual(resizedColumns(columns, selected, "columns", 4), [4], "not one of them");
  assert.deepEqual(resizedColumns(columns, selected, "columns", 0), [0]);
  assert.deepEqual(resizedColumns(columns, selected, null, 2), [2], "cells, not columns");
  assert.deepEqual(resizedColumns(columns, selected, "rows", 2), [2], "whole rows");
});

test("columns can be hidden while another stays shown", () => {
  const columns = [column("a", true), column("b"), column("c"), column("d", true)];
  assert.equal(canHide(columns, 1, 1), true);
  assert.equal(canHide(columns, 2, 1), true);
  assert.equal(canHide(columns, 1, 2), false, "the two shown");
  assert.equal(canHide(columns, 0, 4), false, "all");
  assert.equal(canHide(columns, 0, 2), true, "c stays");
  assert.equal(canHide(columns, 2, 2), true, "b stays");
  assert.equal(canHide([column("a")], 0, 1), false, "the only column");
});

test("inserting opens the title of the first column inserted", () => {
  assert.deepEqual(titleAfterInsert(7, 2, 3, false, 5), { tab: 7, column: 2, columns: 8 });
  assert.deepEqual(titleAfterInsert(7, 2, 3, true, 5), { tab: 7, column: 5, columns: 8 });
  assert.deepEqual(titleAfterInsert(1, 0, 1, true, 1), { tab: 1, column: 1, columns: 2 });
});

test("the title opens once the columns are there, in a file with a header", () => {
  const pending = { tab: 7, column: 5, columns: 8 };
  const columns = (count) => Array.from({ length: count }, () => ({}));
  assert.equal(titleDue(pending, 7, { header: true, columns: columns(8) }), 5);
  assert.equal(titleDue(pending, 7, { header: true, columns: columns(9) }), 5);
  assert.equal(titleDue(pending, 7, { header: true, columns: columns(7) }), -1, "not yet");
  assert.equal(titleDue(pending, 3, { header: true, columns: columns(8) }), -1, "another tab");
  assert.equal(titleDue(pending, 7, { header: false, columns: columns(8) }), -1, "no header");
  assert.equal(titleDue(null, 7, { header: true, columns: columns(8) }), -1, "none waits");
});
