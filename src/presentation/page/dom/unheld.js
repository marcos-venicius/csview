// Asks what to do when a cell is given characters the file's encoding
// cannot hold: not write it, write them as "?", or write the file as UTF-8
// from then on (FR-33).

import { unheldText } from "../lib/editing.js";
import { Modal } from "./modal.js";

const $ = (id) => document.getElementById(id);

export class UnheldQuestion extends Modal {
  /**
   * @param {(key: string, values?: object) => string} t
   * @param {(message: object) => void} send message to Rust
   * @param {() => void} refused called when the cell is left as it was
   */
  constructor(t, send, refused) {
    super("unheld");
    this.t = t;
    this.send = send;
    this.refused = refused;
    this.asked = null;
    for (const choice of ["keep", "switch"]) {
      $(`unheld-${choice}`).addEventListener("click", () => this.answer(choice));
    }
  }

  /** Asks about the cell `asked` of tab `tab` (presentation/window.rs, `edit`). */
  ask(tab, asked) {
    this.asked = { tab, ...asked };
    $("unheld-text").textContent = unheldText(this.t, asked);
    this.show();
  }

  /** Writes the cell as `choice` says. */
  answer(choice) {
    const asked = this.asked;
    this.asked = null;
    this.hide();
    this.send({
      type: "edit",
      tab: asked.tab,
      row: asked.row,
      column: asked.column,
      text: asked.text,
      unheld: choice,
    });
  }

  /** Closed without an answer: the cell stays as it was. */
  hide() {
    super.hide();
    if (this.asked) {
      this.asked = null;
      this.refused();
    }
  }

  /** Keeping the file's encoding changes the least. */
  initial() {
    return $("unheld-keep");
  }
}
