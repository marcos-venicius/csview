import assert from "node:assert/strict";
import { test } from "node:test";
import {
  cellReference,
  cellText,
  columnWidth,
  editbarRows,
  MAX_WIDTH,
  MIN_WIDTH,
  numberFormat,
  numbersWidth,
  statusTexts,
} from "./format.js";
import { translator } from "./i18n.js";

const t = translator({
  "status.rows": "{rows} rows",
  "status.rows_one": "1 row",
  "status.indexing": "Indexing… {percent}% · ~{rows} rows",
  "status.cell": "Row {row}, column {letter} ({title})",
  "status.ragged": "{count} ragged rows",
  "status.ragged_one": "1 ragged row",
  "status.delimiter": "Delimiter: {name}",
  "delimiter.comma": "comma",
  "delimiter.semicolon": "semicolon",
  "delimiter.tab": "tab",
  "delimiter.pipe": "pipe",
  "encoding.utf-8": "UTF-8",
});
const count = numberFormat("pt-BR");
const doc = {
  columns: [
    { title: "id", letter: "A" },
    { title: "nome", letter: "B" },
  ],
  rows: 1234567,
  estimatedRows: 2000000,
  complete: true,
  percent: 100,
  delimiter: ",",
  encoding: "utf-8",
  raggedRows: 0,
};

test("line breaks show as arrows", () => {
  assert.equal(cellText("a\nb\r\nc\rd"), "a ↵ b ↵ c ↵ d");
  assert.equal(cellText("plain"), "plain");
});

test("column widths", () => {
  assert.equal(columnWidth("id", []), MIN_WIDTH);
  assert.equal(columnWidth("id", ["x".repeat(1000)]), MAX_WIDTH);
  assert.equal(columnWidth("", ["x".repeat(20)]), 168);
  assert.equal(columnWidth("t".repeat(20), []), 183);
  assert.equal(columnWidth("", ["a\nb"]), MIN_WIDTH);
  assert.equal(columnWidth("", ["a\nbcdefghi"]), 109);
});

test("numbers follow the language", () => {
  assert.equal(numberFormat("pt-BR")(20000000), "20.000.000");
  assert.equal(numberFormat("en-US")(20000000), "20,000,000");
});

test("status of a complete file", () => {
  assert.deepEqual(statusTexts(t, count, doc, { row: 9, column: 1 }), {
    rows: "1.234.567 rows",
    cell: "Row 10, column B (nome)",
    ragged: "",
    delimiter: "Delimiter: comma",
    encoding: "UTF-8",
  });
});

test("status while indexing", () => {
  const indexing = { ...doc, complete: false, percent: 42 };
  assert.equal(statusTexts(t, count, indexing, null).rows, "Indexing… 42% · ~2.000.000 rows");
  assert.equal(statusTexts(t, count, indexing, null).cell, "");
});

test("one row and ragged rows", () => {
  assert.equal(statusTexts(t, count, { ...doc, rows: 1 }, null).rows, "1 row");
  assert.equal(statusTexts(t, count, { ...doc, raggedRows: 1 }, null).ragged, "1 ragged row");
  assert.equal(
    statusTexts(t, count, { ...doc, raggedRows: 2000 }, null).ragged,
    "2.000 ragged rows",
  );
});

test("delimiters by name, or as themselves", () => {
  const named = (delimiter) => statusTexts(t, count, { ...doc, delimiter }, null).delimiter;
  assert.equal(named(";"), "Delimiter: semicolon");
  assert.equal(named("\t"), "Delimiter: tab");
  assert.equal(named("|"), "Delimiter: pipe");
  assert.equal(named("#"), "Delimiter: #");
});

test("a cell outside the columns has no texts", () => {
  assert.equal(statusTexts(t, count, doc, { row: 0, column: 7 }).cell, "");
  assert.equal(cellReference(count, doc, { row: 0, column: 7 }), "");
});

test("cell references", () => {
  assert.equal(cellReference(count, doc, { row: 9876, column: 1 }), "B · 9.877");
});

test("the edit bar grows with the value, up to five lines", () => {
  assert.equal(editbarRows(""), 1);
  assert.equal(editbarRows("a\nb\r\nc"), 3);
  assert.equal(editbarRows("a\rb"), 2);
  assert.equal(editbarRows("1\n2\n3\n4\n5\n6\n7"), 5);
});

test("the row number column fits its numbers", () => {
  assert.equal(numbersWidth("1"), 48);
  assert.equal(numbersWidth("1.000"), 60);
  assert.equal(numbersWidth("20.000.000"), 100);
});
