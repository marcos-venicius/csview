import assert from "node:assert/strict";
import { test } from "node:test";

import { markOf, markText, moved, sortedBy, toggled, unsorted } from "./sortlist.js";

const up = (column) => ({ column, direction: "ascending" });
const down = (column) => ({ column, direction: "descending" });

test("a column sorted comes last", () => {
  assert.deepEqual(sortedBy([], 2, "ascending"), [up(2)]);
  assert.deepEqual(sortedBy([up(2)], 0, "descending"), [up(2), down(0)]);
});

test("a column sorted again keeps its priority", () => {
  const list = [up(2), down(0), up(5)];
  assert.deepEqual(sortedBy(list, 0, "ascending"), [up(2), up(0), up(5)]);
  assert.deepEqual(sortedBy(list, 0, "descending"), list);
  assert.deepEqual(list, [up(2), down(0), up(5)], "the list given stays as it was");
});

test("a column taken out", () => {
  assert.deepEqual(unsorted([up(2), down(0), up(5)], 0), [up(2), up(5)]);
  assert.deepEqual(unsorted([up(2)], 9), [up(2)]);
});

test("a criterion turned around", () => {
  const list = [up(2), down(0)];
  assert.deepEqual(toggled(list, 0), [down(2), down(0)]);
  assert.deepEqual(toggled(list, 1), [up(2), up(0)]);
  assert.deepEqual(toggled(list, 5), list);
});

test("a criterion moved", () => {
  const list = ["a", "b", "c", "d"];
  assert.deepEqual(moved(list, 0, 2), ["b", "c", "a", "d"]);
  assert.deepEqual(moved(list, 3, 0), ["d", "a", "b", "c"]);
  assert.deepEqual(moved(list, 1, 1), list);
  assert.deepEqual(moved(list, 2, 3), ["a", "b", "d", "c"]);
  assert.deepEqual(list, ["a", "b", "c", "d"]);
});

test("marks", () => {
  const list = [up(2), down(0)];
  assert.deepEqual(markOf(list, 2), { arrow: "↑", priority: 1 });
  assert.deepEqual(markOf(list, 0), { arrow: "↓", priority: 2 });
  assert.equal(markOf(list, 1), null);
  assert.equal(markText(list, 2), "↑1");
  assert.equal(markText(list, 0), "↓2");
  assert.equal(markText(list, 1), "");
});
