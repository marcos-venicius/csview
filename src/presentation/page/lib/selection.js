// The selection (FR-43), without the DOM: a block of cells between the
// active cell and another corner, or whole rows, whole columns or all of
// them. What it holds is counted and summed (FR-56) and copied (FR-44) in
// Rust; this only says which cells, and how the status bar puts it.

import { keyOf } from "./keys.js";
import { navigate } from "./navigation.js";

/** Copying more cells than this asks first (FR-44). */
export const CONFIRM_ABOVE = 1_000_000;

/**
 * A selection of the active cell alone. The active cell is one corner of
 * every selection; `end` is the other, and `whole` says whether it spans
 * whole rows ("rows"), whole columns ("columns") or everything ("all").
 * @param {{row: number, column: number}} cell
 */
export function single(cell) {
  return { end: { row: cell.row, column: cell.column }, whole: null };
}

/**
 * The block selected: rows `top` to `bottom` and columns `left` to
 * `right`, with `toEnd` when it runs to the last row shown, which may grow.
 * @param {{row: number, column: number}} active
 * @param {{end: {row: number, column: number}, whole: string | null}} selection
 * @param {{rows: number, columns: number}} size
 */
export function block(active, selection, size) {
  const { end, whole } = selection;
  const allRows = whole === "columns" || whole === "all";
  const allColumns = whole === "rows" || whole === "all";
  return {
    top: allRows ? 0 : Math.min(active.row, end.row),
    bottom: allRows ? size.rows - 1 : Math.max(active.row, end.row),
    left: allColumns ? 0 : Math.min(active.column, end.column),
    right: allColumns ? size.columns - 1 : Math.max(active.column, end.column),
    toEnd: allRows,
  };
}

/** Whether the block holds the cell at `row` and `column`. */
export function holds(selected, row, column) {
  return (
    row >= selected.top &&
    row <= selected.bottom &&
    column >= selected.left &&
    column <= selected.right
  );
}

/** How many cells the block holds. */
export function cellCount(selected) {
  const rows = Math.max(0, selected.bottom - selected.top + 1);
  const columns = Math.max(0, selected.right - selected.left + 1);
  return rows * columns;
}

/** Whether the block is more than the active cell, so worth counting. */
export function isRange(selected) {
  return selected.toEnd || cellCount(selected) > 1;
}

/** The block as Rust reads it (presentation/selections.rs). */
export function rangeOf(selected) {
  return {
    firstRow: selected.top,
    lastRow: selected.toEnd ? null : selected.bottom,
    firstColumn: selected.left,
    lastColumn: selected.right,
  };
}

/**
 * The selection a key makes, or null when the key does not change it:
 * Shift with a key that moves the active cell moves the other corner
 * instead (Shift+Tab still moves the active cell).
 * @param {{end: {row: number, column: number}, whole: string | null}} selection
 * @param {{key: string, ctrlKey: boolean, shiftKey: boolean, altKey: boolean}} event
 * @param {{rows: number, columns: number, pageRows: number}} size
 */
export function extend(selection, event, size) {
  if (!event.shiftKey || keyOf(event) === "Tab") {
    return null;
  }
  // A key event's fields are not its own, so they are copied one by one.
  const moved = {
    key: keyOf(event),
    ctrlKey: event.ctrlKey,
    shiftKey: false,
    altKey: event.altKey,
  };
  const end = navigate(selection.end, moved, size);
  return end ? { end, whole: selection.whole } : null;
}

/** The selection grown to whole rows (Shift+Space), or to all with columns. */
export function wholeRows(selection) {
  const all = selection.whole === "columns" || selection.whole === "all";
  return { end: selection.end, whole: all ? "all" : "rows" };
}

/** The selection grown to whole columns (Ctrl+Space), or to all with rows. */
export function wholeColumns(selection) {
  const all = selection.whole === "rows" || selection.whole === "all";
  return { end: selection.end, whole: all ? "all" : "columns" };
}

/**
 * Roughly how many bytes copying the block takes: the file's share of the
 * rows and of the columns selected.
 * @param {{bytes: number, rows: number, estimatedRows: number, columns: object[]}} doc
 * @param {number} shownRows the rows shown
 */
export function copySize(doc, selected, shownRows) {
  const rows = Math.min(selected.bottom, shownRows - 1) - selected.top + 1;
  const columns = selected.right - selected.left + 1;
  const total = Math.max(doc.complete ? doc.rows : doc.estimatedRows, 1);
  return Math.round((doc.bytes * Math.max(rows, 0) * columns) / total / doc.columns.length);
}

/**
 * A sum Rust wrote plainly ("-1234.5") in the interface language's style
 * ("-1.234,5" in pt-BR), every digit kept.
 * @param {string} language
 */
export function sumFormat(language) {
  // Large enough to have a group in both languages of the interface.
  const parts = new Intl.NumberFormat(language).formatToParts(1234567.5);
  const group = parts.find((part) => part.type === "group").value;
  const decimal = parts.find((part) => part.type === "decimal").value;
  return (plain) => {
    // A "-" before the digits is no word character, so no group goes after it.
    const [whole, fraction] = plain.split(".");
    const grouped = whole.replace(/\B(?=(\d{3})+$)/g, group);
    return fraction === undefined ? grouped : `${grouped}${decimal}${fraction}`;
  };
}

/**
 * What the status bar says of the selection: nothing for the active cell
 * alone, how the count is going, or the count and the sum.
 * @param {(key: string, values?: object) => string} t
 * @param {(value: number) => string} count number formatter
 * @param {(plain: string) => string} sum sum formatter
 * @param {{percent: number, count: number | null, sum: string | null} | null} measured
 */
export function selectionText(t, count, sum, measured) {
  if (!measured) {
    return "";
  }
  if (measured.count === null) {
    return t("selection.counting", { percent: measured.percent });
  }
  const counted = t("selection.count", { count: count(measured.count) });
  return measured.sum === null
    ? counted
    : `${counted} · ${t("selection.sum", { sum: sum(measured.sum) })}`;
}
