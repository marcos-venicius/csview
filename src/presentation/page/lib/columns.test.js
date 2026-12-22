import assert from "node:assert/strict";
import { test } from "node:test";

import { columnsAt, dropAt, moves, TITLE_MENU, titleMenu, wholeColumns } from "./columns.js";

const t = (key, values) => (values ? `${key} ${JSON.stringify(values)}` : key);
const shortcuts = { insert_rows: ["Ctrl+Alt+="], delete_rows: ["Ctrl+Alt+-", "X"] };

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
  const items = titleMenu(t, 1, "1", false, true, shortcuts);
  assert.equal(items.length, TITLE_MENU.length);
  assert.equal(items[4], null);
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
  const one = titleMenu(t, 1, "1", false, true, shortcuts);
  assert.equal(one[1].label, "titlemenu.insert_columns_right_one");
  assert.equal(one[2].label, "titlemenu.duplicate_columns_one");
  assert.equal(one[3].label, "titlemenu.delete_columns_one");
  const many = titleMenu(t, 3, "3", false, true, shortcuts);
  assert.equal(many[0].label, 'titlemenu.insert_columns {"count":"3"}');
  assert.equal(many[1].label, 'titlemenu.insert_columns_right {"count":"3"}');
  assert.equal(many[2].label, 'titlemenu.duplicate_columns {"count":"3"}');
  assert.equal(many[3].label, 'titlemenu.delete_columns {"count":"3"}');
  assert.equal(many[5].label, "menu.rename");
});

test("nothing changes a file that cannot; rename wants one titled column", () => {
  const off = (items) => items.filter(Boolean).map((item) => item.disabled);
  assert.deepEqual(off(titleMenu(t, 1, "1", true, true, shortcuts)), [
    true,
    true,
    true,
    true,
    true,
  ]);
  assert.deepEqual(off(titleMenu(t, 1, "1", false, false, shortcuts)), [
    false,
    false,
    false,
    false,
    true,
  ]);
  assert.deepEqual(off(titleMenu(t, 2, "2", false, true, shortcuts)), [
    false,
    false,
    false,
    false,
    true,
  ]);
  assert.deepEqual(off(titleMenu(t, 1, "1", false, true, {})), [false, false, false, false, false]);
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
