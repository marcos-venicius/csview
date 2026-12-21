// Asks before something that drops the unsaved changes of a file, such as
// reading it again with other options (FR-12).

import { Modal } from "./modal.js";

const $ = (id) => document.getElementById(id);

export class DiscardQuestion extends Modal {
  constructor() {
    super("discard");
    this.agreed = null;
    $("discard-confirm").addEventListener("click", () => {
      const agreed = this.agreed;
      this.hide();
      agreed?.();
    });
  }

  /** Asks, and calls `agreed` if the changes may go. */
  ask(agreed) {
    this.agreed = agreed;
    this.show();
  }

  hide() {
    super.hide();
    this.agreed = null;
  }

  /** Keeping the changes is the safe answer. */
  initial() {
    return $("discard-cancel");
  }
}
