// Editing a cell (FR-33, FR-34): a text field over the active cell, the
// options of a column with fixed options under it, and the edit bar, which
// edits the active cell too. What each key does is decided in
// ../lib/editing.js; Rust writes the cell and the grid reads it again.

import {
  barKey,
  editorKey,
  fieldTop,
  moved,
  nativeBreak,
  optionsAbove,
  stepped,
  suggestions,
} from "../lib/editing.js";
import { scrollToShow } from "../lib/scrolling.js";
import { ROW_HEIGHT, wheelPixels } from "../lib/viewport.js";

const $ = (id) => document.getElementById(id);

/** A copy of the edit bar's text, laid out alike, to find where its caret is. */
let mirror = null;

/**
 * Scrolls `text`, a field WebKit does not scroll, to its caret: measured on
 * a hidden copy laid out as the field is, up to the caret.
 * @param {HTMLTextAreaElement} text
 */
function revealCaret(text) {
  const style = getComputedStyle(text);
  if (!mirror) {
    mirror = document.createElement("div");
    mirror.setAttribute("aria-hidden", "true");
    mirror.style.position = "absolute";
    mirror.style.top = "-10000px";
    mirror.style.visibility = "hidden";
    document.body.append(mirror);
  }
  for (const property of [
    "fontFamily",
    "fontSize",
    "fontWeight",
    "letterSpacing",
    "lineHeight",
    "padding",
    "border",
    "boxSizing",
    "whiteSpace",
    "overflowWrap",
    "tabSize",
  ]) {
    mirror.style[property] = style[property];
  }
  mirror.style.width = `${text.offsetWidth}px`;
  const marker = document.createElement("span");
  marker.textContent = "\u200b";
  mirror.replaceChildren(text.value.slice(0, text.selectionEnd), marker);
  const padding = Number.parseFloat(style.paddingTop);
  text.scrollTop = scrollToShow(
    text.scrollTop,
    marker.offsetTop,
    Number.parseFloat(style.lineHeight),
    text.clientHeight,
    padding,
  );
}

/** Whether a line break being inserted is one breakLine asked for. */
let breaking = false;

/**
 * Breaks the line at the caret of `text`, the focused field, as typing
 * would: WebKit then keeps the caret in sight, which it does not for text
 * set by code in a field it does not scroll, and the field's input event
 * follows. WebKit may make it an insertParagraph: the refusal of the
 * browser's own line breaks lets this one through.
 */
function breakLine(text) {
  breaking = true;
  const done = document.execCommand("insertText", false, "\n");
  breaking = false;
  if (!done) {
    text.setRangeText("\n", text.selectionStart, text.selectionEnd, "end");
    text.dispatchEvent(new Event("input"));
  }
}

export class CellEditor {
  /**
   * @param {import("./grid.js").Grid} grid
   * @param {(message: object) => void} send message to Rust
   */
  constructor(grid, send) {
    this.grid = grid;
    this.send = send;
    /** The cell edited in the grid, while one is: where and as it was. */
    this.editing = null;
    /** The options offered, and the one highlighted (-1 for none). */
    this.options = [];
    this.highlighted = -1;
    /** The cell the edit bar edits, while it has the keyboard. */
    this.barCell = null;
    this.listen();
  }

  /** Whether a cell is being edited in the grid. */
  get open() {
    return this.editing !== null;
  }

  /**
   * Edits the active cell. With `typed`, its text starts as that character
   * and the arrows move on; otherwise it starts as the cell holds it.
   * @param {string | null} typed
   */
  start(typed = null) {
    const grid = this.grid;
    const cell = grid.active;
    const values = grid.values(cell.row);
    // Not in a read-only file, nor while the file is being saved.
    if (!grid.doc || !values || grid.doc.edits.lock !== "open") {
      return;
    }
    const before = values[cell.column] ?? "";
    this.editing = { tab: grid.tab, cell: { ...cell }, before, typed: typed !== null };
    const field = $("cell-editor");
    field.value = typed ?? before;
    field.hidden = false;
    grid.reveal(cell);
    this.place();
    // The grid scrolls by itself: WebKit must not scroll its body to the field.
    field.focus({ preventScroll: true });
    field.setSelectionRange(field.value.length, field.value.length);
    // Opened on what the cell holds, every option is offered; typing narrows them.
    this.offer(!typed);
    this.mirror();
  }

  /** Puts the field over its cell, as tall as its lines; called on each render. */
  place() {
    if (!this.editing) {
      return;
    }
    const grid = this.grid;
    const { row, column } = this.editing.cell;
    const field = $("cell-editor");
    field.style.left = `${grid.offsets[column]}px`;
    field.style.minWidth = `${grid.offsets[column + 1] - grid.offsets[column]}px`;
    field.style.height = "0";
    const height = Math.max(ROW_HEIGHT, field.scrollHeight);
    field.style.height = `${height}px`;
    const room = $("body").clientHeight;
    field.style.top = `${fieldTop((row - grid.top) * ROW_HEIGHT, height, room)}px`;
    this.placeOptions();
  }

  /**
   * Writes the cell being edited if it changed, closes the field and moves
   * by `move`. The grid takes the keyboard back unless it went elsewhere.
   */
  commit(move = null, refocus = true) {
    const editing = this.editing;
    if (!editing) {
      return;
    }
    const text = $("cell-editor").value;
    this.close();
    this.write(editing.tab, editing.cell, editing.before, text);
    const grid = this.grid;
    if (move) {
      grid.activate(moved(editing.cell, move, grid.size()));
    }
    if (refocus) {
      grid.focus();
    }
  }

  /** Closes the field, leaving the cell as it was. */
  cancel() {
    if (!this.editing) {
      return;
    }
    this.close();
    this.grid.updateBars();
    this.grid.focus();
  }

  /** Puts the field away. */
  close() {
    this.editing = null;
    $("cell-editor").hidden = true;
    this.options = [];
    $("cell-options").hidden = true;
  }

  /**
   * Asks Rust to write `text` into `cell` of tab `tab`, unless it is what
   * the cell held. The grid shows it at once; the rows come again once
   * Rust wrote it.
   */
  write(tab, cell, before, text) {
    if (text === before) {
      return;
    }
    this.send({ type: "edit", tab, row: cell.row, column: cell.column, text });
    const values = this.grid.values(cell.row);
    if (tab === this.grid.tab && values) {
      values[cell.column] = text;
      this.grid.schedule();
    }
  }

  /** Shows the options of the cell's column: `all`, or those that hold what is typed. */
  offer(all = false) {
    const column = this.grid.doc?.columns[this.editing.cell.column];
    const text = $("cell-editor").value;
    this.options = suggestions(column?.options ?? null, all ? "" : text, text);
    this.highlighted = -1;
    const list = $("cell-options");
    list.replaceChildren(
      ...this.options.map((option, index) => {
        const item = document.createElement("div");
        item.setAttribute("role", "option");
        item.setAttribute("aria-selected", "false");
        item.dataset.index = index;
        item.textContent = option;
        return item;
      }),
    );
    list.hidden = this.options.length === 0;
    this.placeOptions();
  }

  /** Puts the options under the field, on screen at the grid's own size. */
  placeOptions() {
    const list = $("cell-options");
    if (list.hidden) {
      return;
    }
    const field = $("cell-editor").getBoundingClientRect();
    const grid = $("grid").getBoundingClientRect();
    const box = { top: field.top - grid.top, bottom: field.bottom - grid.top };
    const above = optionsAbove(box, list.offsetHeight, grid.height);
    list.style.top = `${above ? box.top - list.offsetHeight : box.bottom}px`;
    list.style.left = `${field.left - grid.left}px`;
    list.style.minWidth = `${field.width}px`;
  }

  /** Highlights the option `step` goes to. */
  step(step) {
    this.highlighted = stepped(this.highlighted, step, this.options.length);
    const items = $("cell-options").children;
    for (const [index, item] of [...items].entries()) {
      item.setAttribute("aria-selected", String(index === this.highlighted));
    }
    items[this.highlighted]?.scrollIntoView({ block: "nearest" });
  }

  /** The edit bar shows what is typed in the cell (FR-34). */
  mirror() {
    const bar = $("cell-content");
    bar.value = $("cell-editor").value;
  }

  listen() {
    const field = $("cell-editor");
    field.addEventListener("keydown", (event) => {
      const listing = this.options.length > 0;
      const action = editorKey(event, { typed: this.editing?.typed ?? false, listing });
      if (!action) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      if (action === "cancel") {
        this.cancel();
      } else if (action === "break") {
        breakLine(field);
      } else if (action === "next" || action === "previous") {
        this.step(action);
      } else {
        if (action === "down" && this.highlighted >= 0) {
          field.value = this.options[this.highlighted];
        }
        this.commit(action);
      }
    });
    field.addEventListener("input", () => this.changed());
    for (const text of [field, $("cell-content")]) {
      text.addEventListener("beforeinput", (event) => {
        if (!breaking && nativeBreak(event.inputType)) {
          event.preventDefault();
        }
      });
    }
    // Leaving the field writes the cell, as a click elsewhere does.
    field.addEventListener("blur", () => this.commit(null, false));
    const list = $("cell-options");
    // The field keeps the keyboard while an option is picked.
    list.addEventListener("mousedown", (event) => event.preventDefault());
    list.addEventListener("click", (event) => {
      const item = event.target.closest("[role=option]");
      if (item) {
        field.value = this.options[Number(item.dataset.index)];
        this.commit("down");
      }
    });
    this.listenBar();
  }

  /** The text changed: the field grows, the options and the edit bar follow. */
  changed() {
    this.place();
    this.offer();
    this.mirror();
  }

  /** The edit bar edits the active cell while it has the keyboard (FR-34). */
  listenBar() {
    const bar = $("cell-content");
    bar.addEventListener("focus", () => {
      const grid = this.grid;
      if (!grid.doc || !grid.cache.row(grid.active.row)) {
        return;
      }
      this.barCell = { tab: grid.tab, cell: { ...grid.active }, before: bar.value };
    });
    bar.addEventListener("keydown", (event) => {
      const action = barKey(event);
      if (!action || !this.barCell) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      if (action === "break") {
        breakLine(bar);
      } else if (action === "cancel") {
        bar.value = this.barCell.before;
        this.barCell = null;
        this.grid.focus();
      } else {
        const { cell } = this.barCell;
        this.leaveBar();
        if (action !== "commit") {
          this.grid.activate(moved(cell, action, this.grid.size()));
        }
        this.grid.focus();
      }
    });
    // A field the user can scroll is drawn with heavier text (see #body in
    // style.css): the bar scrolls by the wheel here, by the caret on its own.
    bar.addEventListener(
      "wheel",
      (event) => {
        event.preventDefault();
        bar.scrollTop += wheelPixels(event.deltaY, event.deltaMode, bar.clientHeight, 1);
      },
      { passive: false },
    );
    // Wherever the caret goes, by typing, the keys or the pointer, it stays in sight.
    for (const type of ["input", "keyup", "mouseup", "focus"]) {
      bar.addEventListener(type, () => revealCaret(bar));
    }
    bar.addEventListener("blur", () => this.leaveBar());
  }

  /** Writes what the edit bar holds into its cell, if it changed. */
  leaveBar() {
    const editing = this.barCell;
    if (!editing) {
      return;
    }
    this.barCell = null;
    this.write(editing.tab, editing.cell, editing.before, $("cell-content").value);
  }

  /** Whether the edit bar is editing its cell, which the grid then leaves alone. */
  get barOpen() {
    return this.barCell !== null;
  }
}
