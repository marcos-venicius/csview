import { keyOf } from "./keys.js";

// Moving the active cell with the keyboard (REQUIREMENTS.md, section 12),
// without the DOM. Selection with Shift comes with range selection.

/**
 * The cell a key moves the active cell to, or null when the key does not
 * move it.
 * @param {{row: number, column: number}} cell
 * @param {{key: string, ctrlKey: boolean, shiftKey: boolean, altKey: boolean}} event
 * @param {{rows: number, columns: number, pageRows: number, hidden?: number[]}} size
 *   `hidden` holds the columns hidden (FR-42), which the active cell skips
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
  const hidden = new Set(size.hidden);
  // The next column shown from `from` going `by`, or `from` with none.
  const toward = (from, by, start = from) => {
    for (let next = start + by; next >= 0 && next <= lastColumn; next += by) {
      if (!hidden.has(next)) {
        return next;
      }
    }
    return from;
  };
  const first = toward(column, 1, -1);
  const last = toward(column, -1, lastColumn + 1);
  if (key === "Tab" && !ctrl) {
    return at(row, toward(column, event.shiftKey ? -1 : 1));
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
      return at(row, ctrl ? first : toward(column, -1));
    case "ArrowRight":
      return at(row, ctrl ? last : toward(column, 1));
    case "PageUp":
      return ctrl ? null : at(row - size.pageRows, column);
    case "PageDown":
      return ctrl ? null : at(row + size.pageRows, column);
    case "Home":
      return at(ctrl ? 0 : row, first);
    case "End":
      return at(ctrl ? lastRow : row, last);
    default:
      return null;
  }
}
