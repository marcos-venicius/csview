// Editing a cell (FR-33, FR-34), without the DOM: which keys start it, what
// each key does while it goes on, the options offered for a column with
// fixed options, and where the active cell goes once a cell is written.

import { folded } from "./filtermenu.js";
import { keyOf } from "./keys.js";

/**
 * The character a key on the grid types, which starts editing the active
 * cell with it in place of what the cell held; null for a key that types
 * nothing, or that is a shortcut (Ctrl, Alt, Shift+Space).
 * @param {{key: string, ctrlKey: boolean, shiftKey: boolean, altKey: boolean}} event
 */
export function typedStart(event) {
  const key = keyOf(event);
  if (event.ctrlKey || event.altKey || [...key].length !== 1) {
    return null;
  }
  return key === " " && event.shiftKey ? null : key;
}

/** The moves keys make, as cells to go by. */
const MOVES = {
  down: { row: 1, column: 0 },
  up: { row: -1, column: 0 },
  right: { row: 0, column: 1 },
  left: { row: 0, column: -1 },
};

/** The arrows, by the move they make. */
const ARROWS = {
  ArrowDown: "down",
  ArrowUp: "up",
  ArrowRight: "right",
  ArrowLeft: "left",
};

/**
 * What a key does while a cell is edited: write the cell and move
 * ("down", "up", "right", "left"), give up ("cancel"), break the line
 * ("break"), or go through the options offered ("next", "previous"); null
 * for a key the text field handles. Editing started by typing gives the
 * arrows to the grid, as a spreadsheet does; started with F2, Enter or a
 * double click, they move in the text.
 * @param {{key: string, ctrlKey: boolean, shiftKey: boolean, altKey: boolean}} event
 * @param {{typed: boolean, listing: boolean}} state
 */
export function editorKey(event, state) {
  const key = keyOf(event);
  if (key === "Enter") {
    if (event.ctrlKey || event.altKey) {
      return "break";
    }
    return event.shiftKey ? "up" : "down";
  }
  if (key === "Tab") {
    return event.shiftKey ? "left" : "right";
  }
  if (key === "Escape") {
    return "cancel";
  }
  const arrow = ARROWS[key];
  if (!arrow || event.ctrlKey || event.altKey || event.shiftKey) {
    return null;
  }
  if (state.listing && (arrow === "down" || arrow === "up")) {
    return arrow === "down" ? "next" : "previous";
  }
  return state.typed ? arrow : null;
}

/**
 * What a key does in the edit bar, a text field of its own above the grid:
 * Shift+Enter writes the cell and goes back to it in the grid ("commit");
 * Enter, alone or with Alt or Ctrl, breaks the line ("break"); Esc gives up
 * ("cancel"); Tab and Shift+Tab write the cell and go back to the grid,
 * moving ("right", "left"); null for a key the field handles.
 * @param {{key: string, ctrlKey: boolean, shiftKey: boolean, altKey: boolean}} event
 */
export function barKey(event) {
  const key = keyOf(event);
  if (key === "Enter") {
    const only = event.shiftKey && !event.ctrlKey && !event.altKey;
    return only ? "commit" : "break";
  }
  if (key === "Escape") {
    return "cancel";
  }
  if (key === "Tab" && !event.ctrlKey && !event.altKey) {
    return event.shiftKey ? "left" : "right";
  }
  return null;
}

/**
 * Where the active cell goes once `cell` is written, by `move`, kept in the
 * grid of `size`.
 * @param {{row: number, column: number}} cell
 * @param {"down" | "up" | "right" | "left"} move
 * @param {{rows: number, columns: number}} size
 */
export function moved(cell, move, size) {
  const by = MOVES[move];
  return {
    row: Math.min(Math.max(cell.row + by.row, 0), Math.max(size.rows - 1, 0)),
    column: Math.min(Math.max(cell.column + by.column, 0), Math.max(size.columns - 1, 0)),
  };
}

/**
 * The options of a column with fixed options that hold `wanted`, ignoring
 * case and accents, as the cell is typed in; none for a column without
 * them, or when the one left is `typed` in full. Any text can still be
 * written (FR-33).
 * @param {string[] | null} options
 * @param {string} wanted
 * @param {string} typed what the cell holds now
 */
export function suggestions(options, wanted, typed) {
  if (!options) {
    return [];
  }
  const folding = folded(wanted.trim());
  const found = options.filter((option) => folded(option).includes(folding));
  return found.length === 1 && found[0] === typed ? [] : found;
}

/**
 * The option highlighted after `step` ("next" or "previous") from
 * `current` (-1 for none), among `count`, going round.
 * @param {number} current
 * @param {"next" | "previous"} step
 * @param {number} count
 */
export function stepped(current, step, count) {
  if (count === 0) {
    return -1;
  }
  if (step === "next") {
    return (current + 1) % count;
  }
  return current <= 0 ? count - 1 : current - 1;
}

/**
 * Where the field over a cell goes: on the cell at `top`, or as low as it
 * fits when it would reach past the bottom of the `room` shown, so that
 * what is typed in the last rows stays on screen. In pixels.
 * @param {number} top the cell's top
 * @param {number} height the field's height
 * @param {number} room the height of the rows shown
 */
export function fieldTop(top, height, room) {
  return Math.max(0, Math.min(top, room - height));
}

/**
 * Whether the options go above the field: only when they fit there and not
 * under it. In pixels, from the top of the space they are drawn in.
 * @param {{top: number, bottom: number}} field
 * @param {number} height the options' height
 * @param {number} room the height of the space
 */
export function optionsAbove(field, height, room) {
  return field.bottom + height > room && field.top - height >= 0;
}

/**
 * Whether an input is a line break the browser makes by itself: only
 * Alt+Enter and Ctrl+Enter break a cell's line (see editorKey), never
 * Enter, whatever reaches the field.
 * @param {string} inputType of a beforeinput event
 */
export function nativeBreak(inputType) {
  return inputType === "insertLineBreak" || inputType === "insertParagraph";
}

/**
 * What the question about characters the file's encoding cannot hold says.
 * @param {(key: string, values?: object) => string} t
 * @param {{missing: string, encoding: string}} asked
 */
export function unheldText(t, asked) {
  return t("unheld.text", {
    characters: [...asked.missing].join(" "),
    encoding: t(`encoding.${asked.encoding}`),
  });
}
