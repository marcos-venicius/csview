// The grid's DOM: draws the rows on screen and turns the mouse, the wheel
// and the keyboard into moves. Every decision is in ../lib/ (viewport,
// rowcache, navigation, format), where it is tested; this file only applies
// them to elements.

import { ruleFor } from "../lib/filtermenu.js";
import {
  cellReference,
  cellText,
  columnWidth,
  editbarRows,
  numbersWidth,
  optionsLabel,
  shownRows,
  statusTexts,
} from "../lib/format.js";
import { navigate } from "../lib/navigation.js";
import { BLOCK, RowCache } from "../lib/rowcache.js";
import { markOf } from "../lib/sortlist.js";
import {
  clampTop,
  columnOffsets,
  ensureColumnVisible,
  ensureVisible,
  ROW_HEIGHT,
  thumb,
  topFromThumb,
  visibleColumns,
  visibleRows,
  wheelRows,
} from "../lib/viewport.js";

const $ = (id) => document.getElementById(id);

/** How long the view settles before Rust hears of it, in milliseconds. */
const REPORT_AFTER = 250;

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
   * @param {(message: object) => void} send message to Rust
   */
  constructor(t, count, send) {
    this.t = t;
    this.count = count;
    this.send = send;
    this.frame = 0;
    this.report = 0;
    /** Opens the menu of a column, under its header: set by app.js. */
    this.openMenu = (_column, _header) => {};
    this.reported = "";
    this.reset(0, null);
    this.listen();
  }

  /**
   * Forgets the file on screen, to show the one of tab `tab`, where `view`
   * (presentation/ipc.rs) says the user left it, or from the top.
   */
  reset(tab, view) {
    this.flush();
    this.tab = tab;
    this.cache = new RowCache();
    this.doc = null;
    this.generation = null;
    this.total = 0;
    this.top = view?.top ?? 0;
    this.active = { row: view?.row ?? 0, column: view?.column ?? 0 };
    this.pendingLeft = view?.left ?? 0;
    this.widths = [];
    this.offsets = [0];
    this.measured = false;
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
    // Another filter: other rows, from the top.
    if (this.generation !== null && doc.generation !== this.generation) {
      this.cache = new RowCache();
      this.top = 0;
      this.active = { row: 0, column: this.active.column };
    }
    this.generation = doc.generation;
    this.doc = doc;
    this.total = shownRows(doc);
    for (const column of doc.columns.slice(this.widths.length)) {
      this.widths.push(columnWidth(column.title, []));
    }
    this.offsets = columnOffsets(this.widths);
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
      this.widths = this.doc.columns.map((column, index) =>
        columnWidth(
          column.title,
          rows.map((row) => row[index] ?? ""),
        ),
      );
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
    const header = $("header-inner");
    header.style.width = `${width}px`;
    header.style.transform = `translateX(${-left}px)`;
    header.replaceChildren(...this.columnsShown(shown, (index) => this.title(index)));

    const lines = [];
    const numbers = [];
    for (let i = 0; i < rows.count; i += 1) {
      const index = rows.first + i;
      const values = this.cache.row(index);
      const line = element("row");
      line.style.top = `${i * ROW_HEIGHT}px`;
      line.style.width = `${width}px`;
      line.append(
        ...this.columnsShown(shown, (column) => {
          const cell = element("cell", values ? cellText(values[column] ?? "") : "");
          cell.dataset.row = index;
          cell.dataset.column = column;
          if (this.doc.columns[column].type === "number") {
            cell.classList.add("numeric");
          }
          if (index === this.active.row && column === this.active.column) {
            cell.classList.add("active");
          }
          if (this.cache.found(index, column)) {
            cell.classList.add("found");
          }
          return cell;
        }),
      );
      lines.push(line);
      const number = element("number", this.count(this.cache.number(index) + 1));
      number.classList.toggle("active", index === this.active.row);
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

    this.updateBars();
    this.reportView();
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
    const mark = markOf(this.doc.sort, index);
    if (mark) {
      node.append(element("sort-mark", `${mark.arrow}${mark.priority}`));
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
    node.append(button);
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

  columnsShown(shown, make) {
    const nodes = [];
    for (let column = shown.first; column < shown.end; column += 1) {
      const node = make(column);
      node.style.left = `${this.offsets[column]}px`;
      node.style.width = `${this.widths[column]}px`;
      nodes.push(node);
    }
    return nodes;
  }

  updateBars() {
    const value = this.cache.row(this.active.row)?.[this.active.column] ?? "";
    const content = $("cell-content");
    content.value = value;
    content.rows = editbarRows(value);
    // The user sees the row's number in the file, filtered or not.
    const active = { row: this.cache.number(this.active.row), column: this.active.column };
    $("cell-ref").textContent = cellReference(this.count, this.doc, active);
    const texts = statusTexts(this.t, this.count, this.doc, active);
    $("status-text").textContent = texts.busy;
    $("status").classList.toggle("working", texts.working);
    $("status-rows").textContent = texts.rows;
    $("status-cell").textContent = texts.cell;
    $("status-ragged").textContent = texts.ragged;
    $("status-delimiter").textContent = texts.delimiter;
    $("status-encoding").textContent = texts.encoding;
  }

  /** Asks for the rows on screen again, such as for a new search's matches. */
  refresh() {
    this.cache = new RowCache();
    this.schedule();
  }

  /** Gives the grid the keyboard. */
  focus() {
    $("body").focus();
  }

  /** Moves the active cell and scrolls it on screen. */
  activate(cell) {
    this.active = cell;
    this.top = ensureVisible(this.top, cell.row, this.visible());
    const body = $("body");
    body.scrollLeft = ensureColumnVisible(
      this.offsets,
      cell.column,
      body.scrollLeft,
      body.clientWidth,
    );
    this.schedule();
  }

  listen() {
    const body = $("body");
    $("grid").addEventListener(
      "wheel",
      (event) => {
        if (!this.doc || event.shiftKey || Math.abs(event.deltaY) < Math.abs(event.deltaX)) {
          return;
        }
        event.preventDefault();
        this.top += wheelRows(event.deltaY, event.deltaMode, Math.floor(this.visible()));
        this.schedule();
      },
      { passive: false },
    );
    body.addEventListener("scroll", () => this.schedule());
    body.addEventListener("mousedown", (event) => {
      const cell = event.target.closest(".cell");
      if (cell) {
        this.activate({ row: Number(cell.dataset.row), column: Number(cell.dataset.column) });
      }
    });
    body.addEventListener("keydown", (event) => {
      if (!this.doc) {
        return;
      }
      const next = navigate(this.active, event, {
        rows: this.total,
        columns: this.doc.columns.length,
        pageRows: Math.max(1, Math.floor(this.visible())),
      });
      if (next) {
        event.preventDefault();
        this.activate(next);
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
    $("vscroll").addEventListener("pointerdown", (event) => {
      const page = Math.max(1, Math.floor(this.visible()));
      this.top += event.offsetY < handle.offsetTop ? -page : page;
      this.schedule();
    });

    new ResizeObserver(() => this.schedule()).observe(body);
  }
}
