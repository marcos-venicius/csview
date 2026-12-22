// Asks before something that drops the unsaved changes of a file: reading
// it again with other options (FR-12), or from disk (FR-53).

import { Modal } from "./modal.js";

const $ = (id) => document.getElementById(id);

export class DiscardQuestion extends Modal {
  /** @param {(key: string) => string} t */
  constructor(t) {
    super("discard");
    this.t = t;
    this.agreed = null;
    $("discard-confirm").addEventListener("click", () => {
      const agreed = this.agreed;
      this.hide();
      agreed?.();
    });
  }

  /**
   * Asks, saying why with the text `why` and naming the button `confirm`
   * (translation keys), and calls `agreed` if the changes may go.
   */
  ask(agreed, why = "discard.reopen_text", confirm = "discard.reopen") {
    this.agreed = agreed;
    $("discard-text").textContent = this.t(why);
    $("discard-confirm").textContent = this.t(confirm);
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
