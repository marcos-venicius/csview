import assert from "node:assert/strict";
import { test } from "node:test";
import {
  cellReference,
  cellText,
  columnWidth,
  fileSize,
  MAX_WIDTH,
  MIN_WIDTH,
  numberFormat,
  numbersWidth,
  openedAt,
  optionsLabel,
  recentDetails,
  shownRows,
  statusTexts,
} from "./format.js";
import { translator } from "./i18n.js";

const t = translator({
  "status.rows": "{rows} rows",
  "status.rows_one": "1 row",
  "status.indexing": "Indexing… {percent}% · ~{rows} rows",
  "status.types": "Analyzing columns… {percent}%",
  "status.filtered": "{shown} of {rows} rows",
  "status.filtering": "Filtering… {percent}%",
  "status.sorting": "Sorting… {percent}%",
  "column.options": "Fixed options: {count}",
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
  profileComplete: true,
  profilePercent: 100,
  delimiter: ",",
  encoding: "utf-8",
  raggedRows: 0,
};

test("line breaks show as arrows", () => {
  assert.equal(cellText("a\nb\r\nc\rd"), "a ↵ b ↵ c ↵ d");
  assert.equal(cellText("plain"), "plain");
});

test("column widths", () => {
  const titled = (title, options = null) => ({ title, options });
  assert.equal(columnWidth(titled("id"), []), MIN_WIDTH);
  assert.equal(columnWidth(titled("id"), ["x".repeat(1000)]), MAX_WIDTH);
  assert.equal(columnWidth(titled(""), ["x".repeat(20)]), 168);
  assert.equal(columnWidth(titled("id"), ["x".repeat(100)], 2000), 760, "fitted, past the most");
  assert.equal(columnWidth(titled("id"), ["x".repeat(1000)], 2000), 2000);
  assert.equal(columnWidth(titled(""), ["a\nb"]), MIN_WIDTH);
  assert.equal(columnWidth(titled(""), ["a\nbcdefghi"]), 109);
  // The title's text, with its padding, border and menu button around it,
  // and the icon of fixed options when it has them.
  assert.equal(columnWidth(titled("t".repeat(20)), []), 219);
  assert.equal(columnWidth(titled("t".repeat(20), ["a", "b"]), []), 236);
  assert.equal(columnWidth(titled("amount"), ["1"]), 93, "a title wider than its values");
  assert.equal(columnWidth(titled("t".repeat(20)), ["x".repeat(30)]), 242, "values wider");
});

test("a sorted column's title makes room for its mark", () => {
  const amount = { title: "amount", options: null };
  // "↓1": two characters and the gap before them, on top of the 93 above.
  assert.equal(columnWidth(amount, ["1"], MAX_WIDTH, "↓1"), 113);
  assert.equal(columnWidth(amount, ["1"], MAX_WIDTH, "↑12"), 121, "a longer priority");
  assert.equal(columnWidth(amount, ["1"], MAX_WIDTH, ""), 93, "not sorted");
  assert.equal(columnWidth(amount, ["1"]), 93, "no mark given");
  assert.equal(
    columnWidth(amount, ["x".repeat(30)], MAX_WIDTH, "↓1"),
    242,
    "values wider than the title and its mark",
  );
});

test("numbers follow the language", () => {
  assert.equal(numberFormat("pt-BR")(20000000), "20.000.000");
  assert.equal(numberFormat("en-US")(20000000), "20,000,000");
});

test("status of a complete file", () => {
  assert.deepEqual(statusTexts(t, count, doc, { row: 9, column: 1 }), {
    busy: "",
    working: false,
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
  assert.equal(statusTexts(t, count, indexing, null).busy, "");
  assert.equal(statusTexts(t, count, indexing, null).working, true);
  const both = { ...indexing, profileComplete: false, profilePercent: 30 };
  assert.equal(statusTexts(t, count, both, null).busy, "", "the rows are said first");
  assert.equal(statusTexts(t, count, both, null).working, true);
});

test("status of a filtered file", () => {
  const filtered = { ...doc, filter: { rows: 1234, percent: 40, complete: false } };
  const texts = statusTexts(t, count, filtered, null);
  assert.equal(texts.rows, "1.234 of 1.234.567 rows");
  assert.equal(texts.busy, "Filtering… 40%");
  assert.equal(texts.working, true);
  const done = { ...doc, filter: { rows: 1, percent: 100, complete: true } };
  assert.equal(statusTexts(t, count, done, null).busy, "");
  assert.equal(statusTexts(t, count, done, null).working, false);
  const analyzing = { ...done, profileComplete: false, profilePercent: 20 };
  assert.equal(statusTexts(t, count, analyzing, null).busy, "Analyzing columns… 20%");
  const indexing = { ...filtered, complete: false, percent: 10 };
  assert.equal(statusTexts(t, count, indexing, null).rows, "1.234 of ~2.000.000 rows");
  assert.equal(statusTexts(t, count, indexing, null).busy, "Filtering… 40%");
});

test("status of a file being sorted", () => {
  const sorting = { ...doc, sorting: { percent: 30 } };
  const texts = statusTexts(t, count, sorting, null);
  assert.equal(texts.busy, "Sorting… 30%");
  assert.equal(texts.working, true);
  const filtering = { ...sorting, filter: { rows: 5, percent: 60, complete: false } };
  assert.equal(statusTexts(t, count, filtering, null).busy, "Filtering… 60%", "the filter first");
  const analyzing = { ...sorting, profileComplete: false, profilePercent: 20 };
  assert.equal(statusTexts(t, count, analyzing, null).busy, "Sorting… 30%", "then the sort");
  const done = { ...doc, sorting: null };
  assert.equal(statusTexts(t, count, done, null).busy, "");
  assert.equal(statusTexts(t, count, done, null).working, false);
});

test("rows shown", () => {
  assert.equal(shownRows(doc), 1234567);
  assert.equal(shownRows({ ...doc, complete: false, rows: 10, estimatedRows: 50 }), 50);
  assert.equal(shownRows({ ...doc, complete: false, rows: 60, estimatedRows: 50 }), 60);
  assert.equal(shownRows({ ...doc, filter: { rows: 3, percent: 1, complete: false } }), 3);
});

test("the label of a column with fixed options", () => {
  assert.equal(optionsLabel(t, count, { title: "uf", options: ["RJ", "SP"] }), "Fixed options: 2");
  assert.equal(optionsLabel(t, count, { title: "id", options: null }), "");
  assert.equal(optionsLabel(t, count, { title: "id" }), "");
});

test("status while the column types are worked out", () => {
  const analyzing = { ...doc, profileComplete: false, profilePercent: 73 };
  const texts = statusTexts(t, count, analyzing, null);
  assert.equal(texts.busy, "Analyzing columns… 73%");
  assert.equal(texts.working, true);
  assert.equal(texts.rows, "1.234.567 rows");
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

test("the row number column fits its numbers", () => {
  assert.equal(numbersWidth("1"), 48);
  assert.equal(numbersWidth("1.000"), 60);
  assert.equal(numbersWidth("20.000.000"), 100);
});

const sizes = {
  "size.b": "{size} B",
  "size.kb": "{size} kB",
  "size.mb": "{size} MB",
  "size.gb": "{size} GB",
  "size.tb": "{size} TB",
  "recent.details": "{size} · {opened}",
};
const st = (key, values = {}) =>
  sizes[key].replace(/\{(\w+)\}/g, (_, name) => String(values[name]));

test("file sizes", () => {
  assert.equal(fileSize(st, "en-US", 0), "0 B");
  assert.equal(fileSize(st, "en-US", 999), "999 B");
  assert.equal(fileSize(st, "en-US", 1000), "1 kB");
  assert.equal(fileSize(st, "en-US", 1250), "1.3 kB");
  assert.equal(fileSize(st, "pt-BR", 1_234_567_890), "1,2 GB");
  assert.equal(fileSize(st, "en-US", 5_000_000), "5 MB");
  assert.equal(fileSize(st, "en-US", 7_100_000_000_000), "7.1 TB");
  // Past the largest unit, the number grows instead.
  assert.equal(fileSize(st, "en-US", 2_500_000_000_000_000), "2,500 TB");
});

test("a size that rounds up to the next unit takes it", () => {
  assert.equal(fileSize(st, "en-US", 999_950), "1 MB");
  assert.equal(fileSize(st, "en-US", 999_949), "999.9 kB");
  assert.equal(fileSize(st, "en-US", 999_999), "1 MB");
});

test("when a file was opened", () => {
  // 2026-12-20 14:30 UTC.
  const at = Date.UTC(2026, 11, 20, 14, 30) / 1000;
  // ICU puts a plain or a narrow space before PM, depending on its version.
  assert.match(openedAt("en-US", at, "UTC"), /^Dec 20, 2026, 2:30\sPM$/u);
  assert.equal(openedAt("pt-BR", at, "UTC"), "20 de dez. de 2026, 14:30");
});

test("a recent file's details", () => {
  const at = Date.UTC(2026, 11, 20, 14, 30) / 1000;
  assert.equal(
    recentDetails(st, "pt-BR", { size: 1_500_000, opened: at }, "UTC"),
    "1,5 MB · 20 de dez. de 2026, 14:30",
  );
  assert.equal(
    recentDetails(st, "pt-BR", { size: null, opened: at }, "UTC"),
    "20 de dez. de 2026, 14:30",
  );
  assert.equal(
    recentDetails(st, "pt-BR", { size: 0, opened: at }, "UTC"),
    "0 B · 20 de dez. de 2026, 14:30",
  );
});
