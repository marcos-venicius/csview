import { keyOf } from "./keys.js";

// Moving the active cell with the keyboard (REQUIREMENTS.md, section 12),
// without the DOM. Selection with Shift comes with range selection.

/**
 * The cell a key moves the active cell to, or null when the key does not
 * move it.
 * @param {{row: number, column: number}} cell
 * @param {{key: string, ctrlKey: boolean, shiftKey: boolean, altKey: boolean}} event
 * @param {{rows: number, columns: number, pageRows: number}} size
 */
export function navigate(cell, event, size) {
  if (event.altKey || size.rows === 0 || size.columns === 0) {
    return null;
  }
  const lastRow = size.rows - 1;
  const lastColumn = size.columns - 1;
  const at = (row, column) => ({
    row: Math.min(Math.max(row, 0), lastRow),
    column: Math.min(Math.max(column, 0), lastColumn),
  });
  const { row, column } = cell;
  const ctrl = event.ctrlKey;
  const key = keyOf(event);
  if (key === "Tab" && !ctrl) {
    return at(row, column + (event.shiftKey ? -1 : 1));
  }
  if (event.shiftKey) {
    return null;
  }
  switch (key) {
    case "ArrowUp":
      return at(ctrl ? 0 : row - 1, column);
    case "ArrowDown":
      return at(ctrl ? lastRow : row + 1, column);
    case "ArrowLeft":
      return at(row, ctrl ? 0 : column - 1);
    case "ArrowRight":
      return at(row, ctrl ? lastColumn : column + 1);
    case "PageUp":
      return ctrl ? null : at(row - size.pageRows, column);
    case "PageDown":
      return ctrl ? null : at(row + size.pageRows, column);
    case "Home":
      return at(ctrl ? 0 : row, 0);
    case "End":
      return at(ctrl ? lastRow : row, lastColumn);
    default:
      return null;
  }
}
