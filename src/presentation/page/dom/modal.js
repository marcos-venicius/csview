// What every modal screen does (settings, shortcut help): it opens over the
// dimmed app, closes with Esc, its close buttons or a click outside, keeps
// Tab inside while open, and gives the focus back when it closes.
//
// Esc and Tab are heard on the whole document, not on the screen alone: a
// click on something in it that takes no focus (a line of text) leaves the
// focus outside it, where its own listener would never hear them.

import { keyOf } from "../lib/keys.js";

export class Modal {
  /** @param {string} id the screen's element: a `.modal` around a `.dialog` */
  constructor(id) {
    this.element = document.getElementById(id);
    this.returnTo = null;
    this.element.addEventListener("click", (event) => {
      if (event.target === this.element || event.target.closest("[data-close]")) {
        this.hide();
      }
    });
    // Captured, so that nothing under the screen sees them first.
    document.addEventListener(
      "keydown",
      (event) => {
        if (!this.open) {
          return;
        }
        const key = keyOf(event);
        if (key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          this.hide();
        } else if (key === "Tab") {
          this.trap(event);
        }
      },
      true,
    );
  }

  get open() {
    return !this.element.hidden;
  }

  show() {
    if (this.open) {
      return;
    }
    this.returnTo = document.activeElement;
    this.element.hidden = false;
    this.initial()?.focus();
  }

  /** What has the focus when the screen opens. */
  initial() {
    return this.stops()[0];
  }

  hide() {
    if (!this.open) {
      return;
    }
    this.element.hidden = true;
    this.returnTo?.focus();
    this.returnTo = null;
  }

  toggle() {
    if (this.open) {
      this.hide();
    } else {
      this.show();
    }
  }

  /** Where Tab stops, in order; the first gets the focus on opening. */
  stops() {
    return [...this.element.querySelectorAll("button")];
  }

  /** Keeps Tab inside the dialog: past either end it comes round. */
  trap(event) {
    event.stopPropagation();
    const stops = this.stops();
    const first = stops[0];
    const last = stops.at(-1);
    const inside = stops.includes(document.activeElement);
    if (event.shiftKey && (!inside || document.activeElement === first)) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && (!inside || document.activeElement === last)) {
      event.preventDefault();
      first.focus();
    }
  }
}
