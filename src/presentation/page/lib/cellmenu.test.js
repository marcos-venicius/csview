import assert from "node:assert/strict";
import { test } from "node:test";

import { CELL_MENU, cellMenu } from "./cellmenu.js";

const t = (key, values) => (values ? `${key} ${JSON.stringify(values)}` : key);
const shortcuts = { cut: ["Ctrl+X"], insert_rows: ["Ctrl+Alt+="], duplicate_rows: ["Ctrl+D", "X"] };

test("every item, with a line between the clipboard and the rows", () => {
  const items = cellMenu(t, 1, "1", false, shortcuts);
  assert.equal(items.length, CELL_MENU.length);
  assert.equal(items[3], null);
  assert.deepEqual(items[0], {
    action: "cut",
    label: "cellmenu.cut",
    keys: "Ctrl+X",
    disabled: false,
  });
  assert.deepEqual(items[2], {
    action: "paste",
    label: "cellmenu.paste",
    keys: "",
    disabled: false,
  });
  assert.equal(items[6].keys, "Ctrl+D / X");
});

test("the labels of the rows say how many", () => {
  const one = cellMenu(t, 1, "1", false, shortcuts);
  assert.equal(one[4].label, "cellmenu.insert_rows_one");
  assert.equal(one[6].label, "cellmenu.duplicate_rows_one");
  assert.equal(one[7].label, "cellmenu.delete_rows_one");
  const many = cellMenu(t, 1200, "1,200", false, shortcuts);
  assert.equal(many[4].label, 'cellmenu.insert_rows {"count":"1,200"}');
  assert.equal(many[5].label, 'cellmenu.insert_rows_below {"count":"1,200"}');
  assert.equal(many[6].label, 'cellmenu.duplicate_rows {"count":"1,200"}');
  assert.equal(many[7].label, 'cellmenu.delete_rows {"count":"1,200"}');
  assert.equal(many[1].label, "cellmenu.copy");
});

test("with no row shown, only what adds rows is on", () => {
  const items = cellMenu(t, 0, "0", false, shortcuts);
  const on = items.filter((item) => item && !item.disabled).map((item) => item.action);
  assert.deepEqual(on, ["paste", "insert_rows", "insert_rows_below"]);
  assert.equal(items[4].label, "cellmenu.insert_rows_one");
  assert.equal(items[7].label, "cellmenu.delete_rows_one");
  const locked = cellMenu(t, 0, "0", true, shortcuts);
  assert.deepEqual(
    locked.filter((item) => item && !item.disabled).map((item) => item.action),
    ["copy"],
  );
});

test("a file that cannot change can still be copied from", () => {
  const items = cellMenu(t, 2, "2", true, shortcuts);
  const off = items.filter((item) => item?.disabled).map((item) => item.action);
  assert.deepEqual(off, [
    "cut",
    "paste",
    "insert_rows",
    "insert_rows_below",
    "duplicate_rows",
    "delete_rows",
  ]);
  assert.equal(items[1].disabled, false);
});
