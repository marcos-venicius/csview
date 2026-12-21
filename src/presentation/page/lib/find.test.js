import assert from "node:assert/strict";
import { test } from "node:test";

import { findLabel, queryOf, rowAsked, wentToNotice } from "./find.js";
import { translator } from "./i18n.js";

const t = translator({
  "find.searching": "Searching… {percent}%",
  "find.none": "No results",
  "find.position": "{index} of {total}",
  "find.total": "{total} results",
  "find.total_one": "1 result",
  "goto.hidden": "Row {row} is hidden by the filter; showing row {shown}",
  "goto.hidden_none": "Row {row} is hidden by the filter, and so are the rows after it",
});
const count = (value) => value.toLocaleString("pt-BR");

test("a query", () => {
  assert.equal(queryOf("", { regex: true, sensitive: true }), null);
  assert.deepEqual(queryOf("Sã", { regex: false, sensitive: true }), {
    text: "Sã",
    regex: false,
    sensitive: true,
  });
  assert.deepEqual(queryOf(" ", { regex: true, sensitive: false }), {
    text: " ",
    regex: true,
    sensitive: false,
  });
});

test("the find bar's count", () => {
  assert.equal(findLabel(t, count, null, null), "");
  assert.equal(
    findLabel(t, count, { percent: 40, complete: false, total: 0 }, null),
    "Searching… 40%",
  );
  assert.equal(findLabel(t, count, { percent: 100, complete: true, total: 0 }, null), "No results");
  assert.equal(findLabel(t, count, { percent: 100, complete: true, total: 1 }, null), "1 result");
  assert.equal(
    findLabel(t, count, { percent: 100, complete: true, total: 12345 }, null),
    "12.345 results",
  );
  assert.equal(
    findLabel(t, count, { percent: 100, complete: true, total: 12345 }, 1200),
    "1.200 of 12.345",
  );
  assert.equal(findLabel(t, count, { percent: 100, complete: true, total: 0 }, 3), "No results");
});

test("the row asked for", () => {
  assert.equal(rowAsked("1", 10), 0);
  assert.equal(rowAsked("10", 10), 9);
  assert.equal(rowAsked("11", 10), null);
  assert.equal(rowAsked("0", 10), null);
  assert.equal(rowAsked(" 1.234 ", 5000), 1233);
  assert.equal(rowAsked("1,234", 5000), 1233);
  assert.equal(rowAsked("1 234", 5000), 1233);
  assert.equal(rowAsked("", 10), null);
  assert.equal(rowAsked("-2", 10), null);
  assert.equal(rowAsked("2a", 10), null);
  assert.equal(rowAsked("1e3", 5000), null);
});

test("what going to a row says", () => {
  assert.equal(wentToNotice(t, count, 4, { position: 2, row: 4 }), "");
  assert.equal(
    wentToNotice(t, count, 1999, { position: 7, row: 2099 }),
    "Row 2.000 is hidden by the filter; showing row 2.100",
  );
  assert.equal(
    wentToNotice(t, count, 1999, null),
    "Row 2.000 is hidden by the filter, and so are the rows after it",
  );
});
