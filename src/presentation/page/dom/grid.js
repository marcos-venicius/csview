// The grid's DOM: draws the rows on screen and turns the mouse, the wheel
// and the keyboard into moves. Every decision is in ../lib/ (viewport,
// rowcache, navigation, format), where it is tested; this file only applies
// them to elements.

import {
  columnsAt,
  wholeColumns as columnsTaken,
  dropAt,
  frozenColumn,
  hiddenColumns,
  hiddenRuns,
  MAX_WIDTH,
  moves,
  resized,
  resizedColumns,
  shownNear,
  widthsOf,
} from "../lib/columns.js";
import { typedStart } from "../lib/editing.js";
import { ruleFor } from "../lib/filtermenu.js";
import {
  cellReference,
  cellText,
  columnWidth,
  numbersWidth,
  optionsLabel,
  shownRows,
  statusTexts,
} from "../lib/format.js";
import { navigate } from "../lib/navigation.js";
import { BLOCK, RowCache } from "../lib/rowcache.js";
import {
  block,
  extend,
  holds,
  isRange,
  rangeOf,
  selectionText,
  single,
  wholeColumns,
  wholeRows,
} from "../lib/selection.js";
import { markText } from "../lib/sortlist.js";
import {
  clampTop,
  columnOffsets,
  columnOnScreen,
  ensureColumnVisible,
  ensureVisible,
  ROW_HEIGHT,
  rowAt,
  thumb,
  topFromThumb,
  visibleColumns,
  visibleRows,
  wheelPixels,
  wheelRows,
} from "../lib/viewport.js";
import { wheelZoom, zoomText } from "../lib/zoom.js";

const $ = (id) => document.getElementById(id);

/** How far, in pixels, a title must be dragged before its columns move. */
const DRAG_START = 5;

/** How long the view settles before Rust hears of it, in milliseconds. */
const REPORT_AFTER = 250;

/** How long a selection settles before it is counted, in milliseconds. */
const MEASURE_AFTER = 150;

/** How often a drag past the grid's edge scrolls it, in milliseconds. */
const DRAG_SCROLL = 50;

function element(className, text) {
  const node = document.createElement("div");
  node.className = className;
  if (text !== undefined) {
    node.textContent = text;
  }
  return node;
}

export class Grid {
  /**
   * @param {(key: string, values?: object) => string} t
   * @param {(value: number) => string} count number formatter
   * @param {(plain: string) => string} sum formatter of a sum Rust wrote
   * @param {(message: object) => void} send message to Rust
   */
  constructor(t, count, sum, send) {
    this.t = t;
    this.count = count;
    this.sum = sum;
    this.send = send;
    this.frame = 0;
    this.report = 0;
    /** The grid's zoom (1 for 100%), and the Ctrl + wheel left over. */
    this.zoom = 1;
    this.wheelRest = 0;
    this.measureTimer = 0;
    /** The number of the last selection Rust was asked to count. */
    this.selectionId = 0;
    /** A drag selecting cells, rows or columns, while the button is held. */
    this.drag = null;
    /** Opens the menu of a column, under its header: set by app.js. */
    this.openMenu = (_column, _header) => {};
    /** Edits the cells (dom/celleditor.js): set by app.js. */
    this.editor = null;
    this.reported = "";
    this.reset(0, null);
    this.listen();
  }

  /**
   * Forgets the file on screen, to show the one of tab `tab`, where `view`
   * (presentation/ipc.rs) says the user left it, or from the top.
   */
  reset(tab, view) {
    // A cell being edited is written before another file is shown.
    this.editor?.commit(null, false);
    this.flush();
    this.tab = tab;
    this.cache = new RowCache();
    /** The rows before the cells last changed, shown until they come again. */
    this.stale = null;
    /** Which change of the cells the rows are of (presentation/view.rs). */
    this.editRevision = null;
    this.doc = null;
    this.generation = null;
    this.total = 0;
    this.top = view?.top ?? 0;
    this.active = { row: view?.row ?? 0, column: view?.column ?? 0 };
    this.selection = single(this.active);
    clearTimeout(this.measureTimer);
    /** What Rust said of the selection: how the count goes, or its result. */
    this.counted = null;
    /** Whether Rust is counting a selection, to tell it when there is none. */
    this.measuring = false;
    this.pendingLeft = view?.left ?? 0;
    this.widths = [];
    /** Each column's width, by its key: it follows the column as columns move. */
    this.widthOf = new Map();
    this.offsets = [0];
    this.measured = false;
    // The column frozen (FR-41), -1 for none, and the columns hidden (FR-42).
    this.frozen = -1;
    this.hidden = [];
    this.focusPending = true;
    this.reported = JSON.stringify(view ?? this.view());
  }

  /** Where the user is: what Rust keeps for when they come back. */
  view() {
    return {
      top: this.top,
      left: this.pendingLeft ?? $("body").scrollLeft,
      row: this.active.row,
      column: this.active.column,
    };
  }

  /** Tells Rust where the user is, once that has settled for a moment. */
  reportView() {
    clearTimeout(this.report);
    this.report = setTimeout(() => this.flush(), REPORT_AFTER);
  }

  /** Tells Rust where the user is now, if that changed. */
  flush() {
    clearTimeout(this.report);
    this.report = 0;
    if (!this.doc) {
      return;
    }
    const view = this.view();
    const text = JSON.stringify(view);
    if (text !== this.reported) {
      this.reported = text;
      this.send({ type: "view", tab: this.tab, view });
    }
  }

  /** The file's description changed (presentation/view.rs). */
  setDocument(doc) {
    // Another filter: other rows, from the top. Rows added or deleted
    // number them again too, with the edit that did it: the view and the
    // selection stay where they are, as rows are read again below.
    const edited = this.editRevision !== null && doc.edits.revision !== this.editRevision;
    if (this.generation !== null && doc.generation !== this.generation && !edited) {
      this.cache = new RowCache();
      this.stale = null;
      this.top = 0;
      this.active = { row: 0, column: this.active.column };
      // The rows selected are gone; Rust forgets them on its own.
      this.selection = single(this.active);
      this.counted = null;
      this.measuring = false;
    }
    this.generation = doc.generation;
    // The cells changed: they are read again, and shown as they were until
    // they come.
    if (edited) {
      this.stale = this.cache;
      this.cache = new RowCache();
    }
    this.editRevision = doc.edits.revision;
    this.doc = doc;
    this.total = shownRows(doc);
    // Rows deleted under the selection: it moves up to the last row left.
    const last = Math.max(this.total - 1, 0);
    if (this.active.row > last || this.selection.end.row > last) {
      this.active = { row: Math.min(this.active.row, last), column: this.active.column };
      this.selection = single(this.active);
    }
    this.widths = widthsOf(
      doc.columns,
      (column) => this.widthOf.get(column.key) ?? columnWidth(column, []),
    );
    this.offsets = columnOffsets(this.widths);
    this.frozen = frozenColumn(doc.columns, doc.frozen);
    this.hidden = hiddenColumns(doc.columns);
    // The active cell leaves a column hidden for the nearest shown.
    if (doc.columns[this.active.column]?.hidden) {
      const column = shownNear(doc.columns, this.active.column);
      if (column >= 0) {
        this.active = { row: this.active.row, column };
        this.selection = single(this.active);
      }
    }
    $("start").hidden = true;
    $("editbar").hidden = false;
    $("grid").hidden = false;
    // A newly opened file gets the keyboard. Only now can the grid take it:
    // it was hidden until its first description arrived.
    if (this.focusPending) {
      this.focusPending = false;
      $("body").focus();
    }
    this.schedule();
  }

  /**
   * Rows arrived from Rust, with their numbers in the file when a filter
   * leaves rows out, for the filter `generation` names, and the columns of
   * each that match a search. The first block also sets column widths.
   */
  setRows(first, rows, numbers, generation, found = null) {
    if (generation !== this.generation) {
      return;
    }
    this.cache.store(first, rows, numbers, found);
    if (first === 0 && !this.measured && this.doc) {
      this.measured = true;
      this.doc.columns.forEach((column, index) => {
        this.widthOf.set(
          column.key,
          columnWidth(
            column,
            rows.map((row) => row[index] ?? ""),
          ),
        );
      });
      this.widths = widthsOf(this.doc.columns, (column) => this.widthOf.get(column.key));
      this.offsets = columnOffsets(this.widths);
    }
    this.schedule();
  }

  schedule() {
    if (!this.frame) {
      this.frame = requestAnimationFrame(() => {
        this.frame = 0;
        this.render();
      });
    }
  }

  /**
   * Draws the grid at `percent` (FR-57). Its parts are scaled whole by CSS
   * `zoom`, so their own sizes, in pixels before the zoom, stay as they are;
   * only what the pointer gives, in pixels on screen, is divided by it.
   */
  setZoom(percent) {
    this.zoom = percent / 100;
    this.wheelRest = 0;
    $("grid").style.setProperty("--zoom", String(this.zoom));
    $("status-zoom").textContent = zoomText(this.t, percent);
    this.schedule();
  }

  /** Rows that fit in the body, with a fraction for one cut in half. */
  visible() {
    return $("body").clientHeight / ROW_HEIGHT;
  }

  render() {
    if (!this.doc) {
      return;
    }
    const body = $("body");
    const visible = this.visible();
    this.top = clampTop(this.top, this.total, visible);
    const rows = visibleRows(this.top, visible, this.total);
    const ahead = Math.min(rows.count + BLOCK, this.total - rows.first);
    for (const first of this.cache.missing(rows.first, ahead)) {
      this.send({ type: "rows", tab: this.tab, first, count: BLOCK });
    }

    const width = this.offsets.at(-1);
    $("sizer").style.width = `${width}px`;
    // Where the user had scrolled to, once the columns have their widths:
    // before that the grid may be too narrow to scroll that far.
    if (this.pendingLeft !== null && (this.measured || this.total === 0)) {
      body.scrollLeft = this.pendingLeft;
      this.pendingLeft = null;
    }
    const left = this.pendingLeft === null ? body.scrollLeft : 0;
    const shown = visibleColumns(this.offsets, left, body.clientWidth);
    const shift = `translateY(${-rows.offset * ROW_HEIGHT}px)`;

    $("grid").style.setProperty(
      "--numbers-width",
      `${numbersWidth(this.count(Math.max(this.doc.complete ? this.doc.rows : this.doc.estimatedRows, 1)))}px`,
    );
    const selected = this.selected();
    const range = isRange(selected);
    const header = $("header-inner");
    header.style.width = `${width}px`;
    header.style.transform = `translateX(${-left}px)`;
    header.replaceChildren(
      ...this.columnsShown(shown, left, (index) => {
        const title = this.title(index);
        title.classList.toggle(
          "selected",
          range && index >= selected.left && index <= selected.right,
        );
        return title;
      }),
      ...this.unhideArrows(),
    );

    const lines = [];
    const numbers = [];
    for (let i = 0; i < rows.count; i += 1) {
      const index = rows.first + i;
      const values = this.values(index);
      const line = element("row");
      line.style.top = `${i * ROW_HEIGHT}px`;
      line.style.width = `${width}px`;
      line.append(
        ...this.columnsShown(shown, left, (column) => {
          const cell = element("cell", values ? cellText(values[column] ?? "") : "");
          cell.dataset.row = index;
          cell.dataset.column = column;
          if (this.doc.columns[column].type === "number") {
            cell.classList.add("numeric");
          }
          if (index === this.active.row && column === this.active.column) {
            cell.classList.add("active");
          }
          if (range && holds(selected, index, column)) {
            cell.classList.add("selected");
          }
          if (this.cache.found(index, column)) {
            cell.classList.add("found");
          }
          return cell;
        }),
      );
      lines.push(line);
      const number = element("number", this.count(this.number(index) + 1));
      number.dataset.row = index;
      number.classList.toggle("active", index === this.active.row);
      number.classList.toggle(
        "selected",
        range && index >= selected.top && index <= selected.bottom,
      );
      numbers.push(number);
    }
    const area = $("rows");
    area.style.transform = shift;
    area.replaceChildren(...lines);
    const numbersInner = $("numbers-inner");
    numbersInner.style.transform = shift;
    numbersInner.replaceChildren(...numbers);

    const track = $("vscroll").clientHeight;
    const bar = thumb(this.top, this.total, visible, track);
    const handle = $("thumb");
    handle.style.height = `${bar.size}px`;
    handle.style.top = `${bar.position}px`;
    this.drawSideways(width, left);

    this.updateBars();
    this.editor?.place();
    this.reportView();
  }

  /**
   * The horizontal bar, shown while the columns, `width` pixels at 100%,
   * are wider than the body, scrolled `left` pixels.
   */
  drawSideways(width, left) {
    const shown = $("body").clientWidth;
    const bar = $("hscroll");
    bar.hidden = width <= shown;
    if (!bar.hidden) {
      const sideways = thumb(left, width, shown, bar.clientWidth);
      const handle = $("hthumb");
      handle.style.width = `${sideways.size}px`;
      handle.style.left = `${sideways.position}px`;
    }
  }

  /** Scrolls the columns to `left` pixels, at 100%. */
  scrollSideways(left) {
    $("body").scrollLeft = left;
    this.schedule();
  }

  /**
   * A column's header: its title, after an icon when it has fixed options,
   * and the button of its menu, which stands out while it is filtered.
   */
  title(index) {
    const column = this.doc.columns[index];
    const node = element("title");
    node.dataset.column = index;
    const label = optionsLabel(this.t, this.count, column);
    if (label) {
      const icon = element("options-icon");
      icon.title = label;
      icon.setAttribute("aria-label", label);
      icon.append($("options-icon").content.firstElementChild.cloneNode(true));
      node.append(icon);
    }
    node.append(element("title-text", column.title));
    const mark = markText(this.doc.sort, index);
    if (mark) {
      node.append(element("sort-mark", mark));
    }
    const filtered = ruleFor(this.doc.filters, index) !== undefined;
    const button = document.createElement("button");
    button.type = "button";
    button.className = "menu-button";
    button.classList.toggle("filtered", filtered);
    const action = this.t(filtered ? "column.filtered" : "column.menu", { column: column.title });
    button.title = action;
    button.setAttribute("aria-label", action);
    button.append($("filter-icon").content.firstElementChild.cloneNode(true));
    button.addEventListener("click", () => this.openMenu(index, node));
    node.append(button, element("resize"));
    return node;
  }

  /** Opens the menu of the active column (Alt+↓), under its header. */
  openActiveMenu() {
    if (!this.doc) {
      return;
    }
    const column = this.active.column;
    const header = $("header-inner").querySelector(`[data-column="${column}"]`) ?? $("header");
    this.openMenu(column, header);
  }

  /**
   * The nodes `make` makes for the columns `shown`, those hidden left out,
   * with the column frozen last, over the others at the grid's left edge
   * scrolled `left` pixels (FR-41).
   */
  columnsShown(shown, left, make) {
    const nodes = [];
    for (let column = shown.first; column < shown.end; column += 1) {
      if (column !== this.frozen && this.widths[column] > 0) {
        const node = make(column);
        node.style.left = `${this.offsets[column]}px`;
        node.style.width = `${this.widths[column]}px`;
        nodes.push(node);
      }
    }
    if (this.frozen >= 0) {
      const node = make(this.frozen);
      node.classList.add("frozen");
      node.style.left = `${Math.max(this.offsets[this.frozen], left)}px`;
      node.style.width = `${this.widths[this.frozen]}px`;
      nodes.push(node);
    }
    return nodes;
  }

  /**
   * The arrows on the border next to each run of columns hidden, which show
   * them again (FR-42).
   */
  unhideArrows() {
    return hiddenRuns(this.doc.columns).map((run) => {
      const arrow = document.createElement("button");
      arrow.type = "button";
      // Both ways on a border between two columns shown; at the grid's
      // start or end, one arrow, toward the columns hidden.
      const place = run.before === null ? "end" : run.first === 0 ? "start" : "between";
      arrow.className = `unhide ${place}`;
      const border = run.before === null ? this.offsets[run.after + 1] : this.offsets[run.before];
      arrow.style.left = `${border}px`;
      const label = this.t("columns.show_hidden");
      arrow.title = label;
      arrow.setAttribute("aria-label", label);
      arrow.addEventListener("mousedown", (event) => {
        event.preventDefault();
        event.stopPropagation();
        if (event.button === 0) {
          this.send({ type: "show-columns", tab: this.tab, first: run.first, count: run.count });
        }
      });
      return arrow;
    });
  }

  /**
   * Sets the widths of columns (FR-40), each `[column, width]`: shown at
   * once, and kept by Rust, which tells them back.
   */
  setWidths(widths) {
    for (const [column, width] of widths) {
      this.doc.columns[column].width = width;
      this.widths[column] = width;
    }
    this.offsets = columnOffsets(this.widths);
    this.send({ type: "widths", tab: this.tab, widths });
    this.schedule();
  }

  /** Fits each of `columns` to its title and the values on screen (FR-40). */
  fit(columns) {
    const first = Math.max(Math.floor(this.top), 0);
    const end = Math.min(first + Math.ceil(this.visible()) + 1, this.total);
    this.setWidths(
      columns.map((column) => {
        const values = [];
        for (let row = first; row < end; row += 1) {
          values.push(this.values(row)?.[column] ?? "");
        }
        const mark = markText(this.doc.sort, column);
        return [column, columnWidth(this.doc.columns[column], values, MAX_WIDTH, mark)];
      }),
    );
  }

  /** The columns a border of `column` pressed resizes (FR-40). */
  resizing(column) {
    return resizedColumns(this.doc.columns, this.selected(), this.selection.whole, column);
  }

  /** The cells of the row at `index` among those shown, once they came. */
  values(index) {
    return this.cache.row(index) ?? this.stale?.row(index);
  }

  /** The number in the file of the row at `index` among those shown. */
  number(index) {
    return this.cache.row(index) || !this.stale
      ? this.cache.number(index)
      : this.stale.number(index);
  }

  updateBars() {
    const value = this.values(this.active.row)?.[this.active.column] ?? "";
    const content = $("cell-content");
    // What is being typed stays.
    if (!this.editor?.open && !this.editor?.barOpen && content.value !== value) {
      content.value = value;
      content.scrollTop = 0;
    }
    // The user sees the row's number in the file, filtered or not.
    const active = { row: this.number(this.active.row), column: this.active.column };
    $("cell-ref").textContent = cellReference(this.count, this.doc, active);
    const texts = statusTexts(this.t, this.count, this.doc, active);
    $("status-text").textContent = texts.busy;
    $("status").classList.toggle("working", texts.working);
    $("status-rows").textContent = texts.rows;
    $("status-cell").textContent = texts.cell;
    $("status-ragged").textContent = texts.ragged;
    $("status-delimiter").textContent = texts.delimiter;
    $("status-encoding").textContent = texts.encoding;
    $("status-selection").textContent = selectionText(this.t, this.count, this.sum, this.counted);
  }

  /** Asks for the rows on screen again, such as for a new search's matches. */
  refresh() {
    this.stale = this.cache;
    this.cache = new RowCache();
    this.schedule();
  }

  /** Gives the grid the keyboard. */
  focus() {
    $("body").focus();
  }

  /** Moves the active cell, alone in the selection, and scrolls it on screen. */
  activate(cell) {
    this.active = cell;
    this.select(single(cell));
    this.reveal(cell);
  }

  /** Scrolls `cell` on screen. */
  reveal(cell) {
    this.top = ensureVisible(this.top, cell.row, this.visible());
    const body = $("body");
    // As wide as the columns are now, which may be more than when last
    // drawn (columns just inserted): it could not scroll that far.
    $("sizer").style.width = `${this.offsets.at(-1)}px`;
    body.scrollLeft = ensureColumnVisible(
      this.offsets,
      cell.column,
      body.scrollLeft,
      body.clientWidth,
      this.frozen,
    );
    this.schedule();
  }

  /** The size of what can be selected. */
  size() {
    return {
      rows: this.total,
      columns: this.doc?.columns.length ?? 0,
      pageRows: Math.max(1, Math.floor(this.visible())),
      hidden: this.hidden,
    };
  }

  /** The block of cells selected (see ../lib/selection.js). */
  selected() {
    return block(this.active, this.selection, this.size());
  }

  /**
   * Selects from the active cell to `selection`'s other corner, and has
   * Rust count it once it settles, if it is more than the active cell.
   */
  select(selection) {
    this.selection = selection;
    this.counted = null;
    clearTimeout(this.measureTimer);
    if (isRange(this.selected())) {
      this.measureTimer = setTimeout(() => this.measure(), MEASURE_AFTER);
    } else if (this.measuring) {
      this.measuring = false;
      this.send({ type: "select", tab: this.tab, id: this.selectionId, range: null });
    }
    this.schedule();
  }

  measure() {
    this.selectionId += 1;
    this.measuring = true;
    const range = rangeOf(this.selected());
    this.send({ type: "select", tab: this.tab, id: this.selectionId, range });
  }

  /** What Rust says of the selection it was asked to count last. */
  setMeasured(measured) {
    if (measured.id === this.selectionId && this.measuring) {
      this.counted = measured;
      this.schedule();
    }
  }

  /** Selects the rows of the selection whole (Shift+Space). */
  selectRows() {
    this.select(wholeRows(this.selection));
  }

  /** Selects the columns of the selection whole (Ctrl+Space). */
  selectColumns() {
    this.select(wholeColumns(this.selection));
  }

  /** Leaves the active cell alone selected (Esc). */
  collapse() {
    if (isRange(this.selected())) {
      this.select(single(this.active));
    }
  }

  /** Selects every cell (Ctrl+A). */
  selectAll() {
    this.select({ end: this.selection.end, whole: "all" });
  }

  /**
   * Starts a click or a drag in the grid: on cells (`kind` "cells"), row
   * numbers ("rows") or column titles ("columns"), at `cell`. Shift moves
   * the other corner; otherwise `cell` becomes the active cell.
   */
  press(kind, cell, shift) {
    const whole = kind === "cells" ? null : kind;
    if (shift) {
      this.select({ end: cell, whole });
    } else {
      this.active = cell;
      this.select({ end: cell, whole });
    }
    // Where the pointer is comes with its first move: a click alone is no drag.
    this.drag = {
      kind,
      x: null,
      y: null,
      timer: setInterval(() => this.dragScroll(), DRAG_SCROLL),
    };
  }

  /**
   * Starts dragging the `count` columns from `first` by a title (FR-39):
   * they go where the button is let go, if the pointer moved.
   */
  pressMove(first, count) {
    this.drag = {
      kind: "move",
      first,
      count,
      to: null,
      x: null,
      y: null,
      timer: setInterval(() => this.dragScroll(), DRAG_SCROLL),
    };
  }

  /** The pointer moved during a drag: the other corner goes under it. */
  dragTo(x, y) {
    if (!this.drag || !this.doc) {
      return;
    }
    this.drag.x = x;
    this.drag.y = y;
    if (this.drag.kind === "move") {
      this.dragMove(x);
      return;
    }
    if (this.drag.kind === "resize") {
      this.drag.width = resized(this.drag.start, x - this.drag.from, this.zoom);
      for (const column of this.drag.columns) {
        this.widths[column] = this.drag.width;
      }
      this.offsets = columnOffsets(this.widths);
      this.schedule();
      return;
    }
    const body = $("body").getBoundingClientRect();
    const row = rowAt(this.top, (y - body.top) / this.zoom, this.total);
    const column = columnOnScreen(
      this.offsets,
      (x - body.left) / this.zoom,
      $("body").scrollLeft,
      this.frozen,
    );
    const end = {
      row: this.drag.kind === "columns" ? this.selection.end.row : row,
      column: this.drag.kind === "rows" ? this.selection.end.column : column,
    };
    if (end.row !== this.selection.end.row || end.column !== this.selection.end.column) {
      this.select({ end, whole: this.selection.whole });
    }
  }

  /** Columns dragged by a title: a line shows where they would go. */
  dragMove(x) {
    // A hand that shakes a little while clicking is no drag.
    if (this.drag.to === null && Math.abs(x - this.drag.from) < DRAG_START) {
      return;
    }
    const body = $("body");
    const edges = body.getBoundingClientRect();
    const to = dropAt(this.offsets, (x - edges.left) / this.zoom + body.scrollLeft);
    this.drag.to = to;
    const line = $("column-drop");
    line.hidden = !moves(this.drag.first, this.drag.count, to);
    const header = $("header").getBoundingClientRect();
    const left = edges.left + (this.offsets[to] - body.scrollLeft) * this.zoom;
    line.style.left = `${Math.min(Math.max(left, edges.left), edges.right) - 1}px`;
    line.style.top = `${header.top}px`;
    line.style.height = `${edges.bottom - header.top}px`;
  }

  /** A drag held past the grid's edge scrolls it that way. */
  dragScroll() {
    const { x, y } = this.drag;
    if (x === null) {
      return;
    }
    const body = $("body");
    const edges = body.getBoundingClientRect();
    if (this.drag.kind === "resize") {
      return;
    }
    const sideways = this.drag.kind === "columns" || this.drag.kind === "move";
    if (!sideways && (y < edges.top || y > edges.bottom)) {
      this.top += y < edges.top ? -1 : 1;
    }
    if (this.drag.kind !== "rows" && (x < edges.left || x > edges.right)) {
      body.scrollLeft += x < edges.left ? -ROW_HEIGHT : ROW_HEIGHT;
    }
    this.top = clampTop(this.top, this.total, this.visible());
    this.dragTo(x, y);
    this.schedule();
  }

  /** The button was let go: the drag ends. */
  release() {
    if (!this.drag) {
      return;
    }
    clearInterval(this.drag.timer);
    const drag = this.drag;
    this.drag = null;
    if (drag.kind === "resize" && drag.width !== null) {
      this.setWidths(drag.columns.map((column) => [column, drag.width]));
    }
    if (drag.kind !== "move") {
      return;
    }
    $("column-drop").hidden = true;
    const { first, count, to } = drag;
    if (to === null) {
      // No move: a click, which selects the column clicked.
      this.press("columns", { row: this.selection.end.row, column: drag.clicked }, false);
      this.release();
    } else if (moves(first, count, to)) {
      // The columns stay selected where they went.
      const start = to < first ? to : to - count;
      this.active = { row: this.active.row, column: start };
      this.select({ end: { row: this.active.row, column: start + count - 1 }, whole: "columns" });
      this.moveColumns?.(first, count, to);
    }
  }

  listen() {
    const body = $("body");
    $("grid").addEventListener(
      "wheel",
      (event) => {
        if (this.doc && event.ctrlKey) {
          event.preventDefault();
          const { change, rest } = wheelZoom(this.wheelRest, event.deltaY, event.deltaMode);
          this.wheelRest = rest;
          if (change) {
            this.send({ type: "zoom", tab: this.tab, change });
          }
          return;
        }
        if (!this.doc) {
          return;
        }
        event.preventDefault();
        // Shift turns the wheel sideways, as it does in a browser.
        if (event.shiftKey || Math.abs(event.deltaY) < Math.abs(event.deltaX)) {
          const delta = event.shiftKey && event.deltaX === 0 ? event.deltaY : event.deltaX;
          this.scrollSideways(
            body.scrollLeft + wheelPixels(delta, event.deltaMode, body.clientWidth, this.zoom),
          );
          return;
        }
        this.top += wheelRows(event.deltaY, event.deltaMode, Math.floor(this.visible()), this.zoom);
        this.schedule();
      },
      { passive: false },
    );
    body.addEventListener("scroll", () => this.schedule());
    body.addEventListener("mousedown", (event) => {
      const cell = event.target.closest(".cell");
      if (cell && event.button === 0) {
        const at = { row: Number(cell.dataset.row), column: Number(cell.dataset.column) };
        this.press("cells", at, event.shiftKey);
        // A double click edits the cell (FR-33). Its second press is
        // caught here, not by "dblclick": the first one draws the cells
        // again, and WebKit sends no click between nodes it replaced. The
        // field keeps the keyboard the press would give the grid.
        if (event.detail === 2 && !event.shiftKey) {
          event.preventDefault();
          this.release();
          this.editor?.start();
        }
      }
    });
    $("numbers").addEventListener("mousedown", (event) => {
      const number = event.target.closest(".number");
      if (number && event.button === 0 && this.doc) {
        event.preventDefault();
        const first = visibleColumns(this.offsets, body.scrollLeft, body.clientWidth).first;
        const column = event.shiftKey ? this.selection.end.column : first;
        this.press("rows", { row: Number(number.dataset.row), column }, event.shiftKey);
        body.focus();
      }
    });
    $("header-inner").addEventListener("mousedown", (event) => {
      const title = event.target.closest(".title");
      // A title's right border resizes its column, or the whole columns
      // selected with it; a double click fits them (FR-40).
      if (title && event.target.closest(".resize") && event.button === 0 && this.doc) {
        event.preventDefault();
        const column = Number(title.dataset.column);
        const columns = this.resizing(column);
        if (event.detail === 2) {
          this.release();
          this.fit(columns);
        } else {
          this.drag = {
            kind: "resize",
            columns,
            start: this.widths[column],
            from: event.clientX,
            width: null,
            timer: null,
          };
        }
        return;
      }
      if (title && !event.target.closest(".menu-button") && event.button === 0 && this.doc) {
        event.preventDefault();
        // A title of the whole columns selected drags them (FR-39).
        const column = Number(title.dataset.column);
        const selected = columnsTaken(this.selected(), this.selection.whole);
        const inside =
          selected && column >= selected.first && column < selected.first + selected.count;
        if (inside && !event.shiftKey && event.detail === 1 && this.doc.edits.lock === "open") {
          this.pressMove(selected.first, selected.count);
          this.drag.clicked = column;
          this.drag.from = event.clientX;
          body.focus();
          return;
        }
        const row = event.shiftKey ? this.selection.end.row : Math.ceil(this.top);
        const at = {
          row: Math.min(row, Math.max(this.total - 1, 0)),
          column: Number(title.dataset.column),
        };
        this.press("columns", at, event.shiftKey);
        body.focus();
        // A double click renames the title (FR-35), its second press
        // caught as the cells' is.
        if (event.detail === 2 && !event.shiftKey) {
          this.release();
          this.renameTitle?.(at.column);
        }
      }
    });
    // A right click opens the menu of the cells (FR-36, FR-44), on what is
    // selected, or on the cell or row clicked when it is not.
    $("grid").addEventListener("contextmenu", (event) => {
      event.preventDefault();
      const cell = event.target.closest(".cell");
      const number = event.target.closest(".number");
      const title = event.target.closest(".title");
      if (!this.doc) {
        return;
      }
      // On a title, the menu of its columns (FR-38): those selected whole
      // when it is one of them, otherwise it alone, which it selects.
      if (title) {
        const column = Number(title.dataset.column);
        const columns = columnsAt(this.selected(), this.selection.whole, column);
        if (columns.count === 1 && columns.first === column) {
          const row = Math.min(Math.ceil(this.top), Math.max(this.total - 1, 0));
          this.active = { row, column };
          this.select({ end: this.active, whole: "columns" });
        }
        body.focus();
        this.titleMenu?.(event.clientX, event.clientY, columns);
        return;
      }
      // With no row shown, the menu adds the first one.
      if (this.total === 0 && event.target.closest("#body, #numbers")) {
        body.focus();
        this.contextMenu?.(event.clientX, event.clientY);
        return;
      }
      if (!(cell || number)) {
        return;
      }
      const at = cell
        ? { row: Number(cell.dataset.row), column: Number(cell.dataset.column) }
        : { row: Number(number.dataset.row), column: this.active.column };
      const selected = this.selected();
      const inside = cell
        ? holds(selected, at.row, at.column)
        : at.row >= selected.top && at.row <= selected.bottom;
      if (!inside) {
        this.active = at;
        this.select({ end: at, whole: cell ? null : "rows" });
      }
      body.focus();
      this.contextMenu?.(event.clientX, event.clientY);
    });
    $("corner").addEventListener("mousedown", (event) => {
      if (event.button === 0 && this.doc) {
        event.preventDefault();
        this.selectAll();
        body.focus();
      }
    });
    window.addEventListener("mousemove", (event) => {
      // The button let go outside the window sends no mouseup here.
      if (event.buttons === 0) {
        this.release();
      } else {
        this.dragTo(event.clientX, event.clientY);
      }
    });
    window.addEventListener("mouseup", () => this.release());
    body.addEventListener("keydown", (event) => {
      // The keys of the cell being edited are its own.
      if (!this.doc || event.target !== body) {
        return;
      }
      const size = this.size();
      const extended = extend(this.selection, event, size);
      if (extended) {
        event.preventDefault();
        this.select(extended);
        this.reveal(extended.end);
        return;
      }
      const next = navigate(this.active, event, size);
      if (next) {
        event.preventDefault();
        this.activate(next);
        return;
      }
      // A character typed starts editing the active cell with it (FR-33).
      const typed = typedStart(event);
      if (typed !== null) {
        event.preventDefault();
        this.editor?.start(typed);
      }
    });

    const handle = $("thumb");
    handle.addEventListener("pointerdown", (event) => {
      event.preventDefault();
      event.stopPropagation();
      handle.setPointerCapture(event.pointerId);
      handle.classList.add("dragging");
      const start = { y: event.clientY, position: handle.offsetTop };
      const move = (moved) => {
        const position = start.position + moved.clientY - start.y;
        this.top = topFromThumb(position, this.total, this.visible(), $("vscroll").clientHeight);
        this.schedule();
      };
      const stop = () => {
        handle.classList.remove("dragging");
        handle.removeEventListener("pointermove", move);
        handle.removeEventListener("pointerup", stop);
      };
      handle.addEventListener("pointermove", move);
      handle.addEventListener("pointerup", stop);
    });
    const sideways = $("hthumb");
    sideways.addEventListener("pointerdown", (event) => {
      event.preventDefault();
      event.stopPropagation();
      sideways.setPointerCapture(event.pointerId);
      sideways.classList.add("dragging");
      const start = { x: event.clientX, position: sideways.offsetLeft };
      const move = (moved) => {
        const position = start.position + moved.clientX - start.x;
        this.scrollSideways(
          topFromThumb(position, this.offsets.at(-1), body.clientWidth, $("hscroll").clientWidth),
        );
      };
      const stop = () => {
        sideways.classList.remove("dragging");
        sideways.removeEventListener("pointermove", move);
        sideways.removeEventListener("pointerup", stop);
      };
      sideways.addEventListener("pointermove", move);
      sideways.addEventListener("pointerup", stop);
    });
    $("hscroll").addEventListener("pointerdown", (event) => {
      const page = body.clientWidth;
      this.scrollSideways(body.scrollLeft + (event.offsetX < sideways.offsetLeft ? -page : page));
    });
    $("vscroll").addEventListener("pointerdown", (event) => {
      const page = Math.max(1, Math.floor(this.visible()));
      this.top += event.offsetY < handle.offsetTop ? -page : page;
      this.schedule();
    });

    new ResizeObserver(() => this.schedule()).observe(body);
  }
}
