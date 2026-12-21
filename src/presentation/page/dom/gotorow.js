// The go-to-row box's DOM (FR-32): a row number of the file, from 1, and
// Enter to go there. The decisions are in ../lib/find.js; where the row is
// shown is worked out in Rust.

import { rowAsked, wentToNotice } from "../lib/find.js";
import { Modal } from "./modal.js";

const $ = (id) => document.getElementById(id);

/** Space between the grid's top edge and the box, in pixels. */
const GAP = 8;

export class GoToRow extends Modal {
  /**
   * @param {(key: string, values?: object) => string} t
   * @param {import("./grid.js").Grid} grid
   * @param {(message: object) => void} send message to Rust
   */
  constructor(t, grid, send) {
    super("goto");
    this.t = t;
    this.grid = grid;
    this.send = send;
    this.tab = 0;
    this.rows = 0;
    this.asked = null;
    $("goto-form").addEventListener("submit", (event) => {
      event.preventDefault();
      this.go();
    });
    $("goto-row").addEventListener("input", () => {
      $("goto-error").textContent = "";
    });
  }

  stops() {
    return [$("goto-row")];
  }

  /** Opens the box for tab `tab`, whose description is `doc`. */
  openFor(tab, doc) {
    this.tab = tab;
    this.rows = doc.rows;
    this.asked = null;
    $("goto-row").value = "";
    $("goto-error").textContent = "";
    $("goto-hint").textContent = this.t("goto.hint", { rows: this.grid.count(doc.rows) });
    this.show();
    const grid = $("grid").getBoundingClientRect();
    const dialog = this.element.querySelector(".dialog");
    dialog.style.left = `${grid.left + (grid.width - dialog.offsetWidth) / 2}px`;
    dialog.style.top = `${grid.top + GAP}px`;
  }

  go() {
    const row = rowAsked($("goto-row").value, this.rows);
    if (row === null) {
      $("goto-error").textContent = this.t("goto.invalid", { rows: this.grid.count(this.rows) });
      return;
    }
    this.asked = row;
    this.send({ type: "go-to-row", tab: this.tab, row });
  }

  /** Where Rust says row `row` is shown: `{ position, row }`, or null. */
  wentTo(tab, row, shown) {
    if (tab !== this.tab || row !== this.asked || !this.open) {
      return;
    }
    const notice = wentToNotice(this.t, this.grid.count, row, shown);
    if (!shown) {
      $("goto-error").textContent = notice;
      return;
    }
    this.hide();
    this.grid.activate({ row: shown.position, column: this.grid.active.column });
    $("status-notice").textContent = notice;
  }
}
