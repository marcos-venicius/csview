// Asks before copying a selection too large to copy without a thought
// (FR-44): how many cells, and roughly how much text they make.

import { Modal } from "./modal.js";

const $ = (id) => document.getElementById(id);

export class CopyConfirm extends Modal {
  constructor() {
    super("copy-confirm");
    this.go = null;
    $("copy-confirm-go").addEventListener("click", () => {
      const go = this.go;
      this.hide();
      go?.();
    });
  }

  /** Asks with `title` and `text`; `go` copies if the user says so. */
  ask(title, text, go) {
    $("copy-confirm-title").textContent = title;
    $("copy-confirm-text").textContent = text;
    this.go = go;
    this.show();
  }

  hide() {
    super.hide();
    this.go = null;
  }

  /** Copying is what the user most likely came for. */
  initial() {
    return $("copy-confirm-go");
  }
}
