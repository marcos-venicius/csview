// The find bar's DOM (FR-31): a field over the grid's top-right corner.
// Typing looks for the text in the rows shown once it settles; Enter and
// Shift+Enter go to the next and the previous match. The decisions are in
// ../lib/find.js; the search itself runs in Rust.

import { findLabel, queryOf } from "../lib/find.js";
import { keyOf } from "../lib/keys.js";

const $ = (id) => document.getElementById(id);

/** How long typing must settle before the text is looked for, in ms. */
const SETTLE = 250;

export class FindBar {
  /**
   * @param {(key: string, values?: object) => string} t
   * @param {import("./grid.js").Grid} grid
   * @param {(message: object) => void} send message to Rust
   */
  constructor(t, grid, send) {
    this.t = t;
    this.grid = grid;
    this.send = send;
    this.tab = 0;
    this.doc = null;
    this.options = { regex: false, sensitive: false };
    /** What Rust was last asked to look for, as JSON. */
    this.sent = "null";
    this.index = null;
    this.error = "";
    /** Whether to go to the first match once the search is done. */
    this.pendingHere = false;
    /** Whether a step was sent and not answered yet. */
    this.stepping = false;
    /** A step asked for meanwhile: it goes from where the first one lands. */
    this.queued = null;
    this.timer = 0;
    this.listen();
  }

  get open() {
    return !$("findbar").hidden;
  }

  /** Opens the bar over tab `tab`, or selects its text when open. */
  show(tab) {
    this.tab = tab;
    $("findbar").hidden = false;
    $("find-text").focus();
    $("find-text").select();
    this.render();
  }

  /** Closes the bar and stops the search. */
  hide() {
    if (!this.open) {
      return;
    }
    $("findbar").hidden = true;
    clearTimeout(this.timer);
    this.search(null);
    this.grid.focus();
  }

  /** Tab `tab`'s description arrived (presentation/view.rs). */
  update(tab, doc) {
    if (tab !== this.tab) {
      return;
    }
    if (this.doc && doc.generation !== this.doc.generation) {
      // Other rows shown: the match moved to is no longer known.
      this.index = null;
    }
    this.doc = doc;
    if (this.pendingHere && doc.find?.complete) {
      this.pendingHere = false;
      if (doc.find.total > 0) {
        this.step("here");
      }
    }
    this.render();
  }

  /** Where Rust says a step went: `{ position, column, index }` or null. */
  found(tab, found) {
    if (tab !== this.tab) {
      return;
    }
    this.stepping = false;
    if (!found) {
      this.queued = null;
      // Asked before the search in place was done: go once it is.
      this.pendingHere = Boolean(this.doc?.find && !this.doc.find.complete);
      return;
    }
    this.index = found.index;
    this.grid.activate({ row: found.position, column: found.column });
    this.render();
    if (this.queued) {
      const step = this.queued;
      this.queued = null;
      this.step(step);
    }
  }

  /** The text cannot be looked for: what is wrong with it. */
  failed(reason) {
    this.error = reason;
    this.sent = "null";
    this.pendingHere = false;
    this.render();
  }

  /** Looks for what the field holds, unless it is already looked for. */
  settle() {
    clearTimeout(this.timer);
    this.timer = 0;
    this.search(queryOf($("find-text").value, this.options));
  }

  search(query) {
    const text = JSON.stringify(query);
    if (text === this.sent) {
      return;
    }
    this.sent = text;
    this.index = null;
    this.stepping = false;
    this.queued = null;
    this.error = "";
    this.pendingHere = query !== null;
    this.send({ type: "find", tab: this.tab, query });
    // The rows on screen come again, with the new matches marked.
    this.grid.refresh();
    this.render();
  }

  /** Goes to a match from the active cell: "here", "next" or "previous". */
  step(step) {
    if (!this.doc?.find?.complete || this.doc.find.total === 0) {
      return;
    }
    if (this.stepping) {
      this.queued = step;
      return;
    }
    this.stepping = true;
    const { row, column } = this.grid.active;
    this.send({ type: "find-step", tab: this.tab, position: row, column, step });
  }

  render() {
    const count = $("find-count");
    count.textContent =
      this.error || findLabel(this.t, this.grid.count, this.doc?.find ?? null, this.index);
    count.classList.toggle("error", this.error !== "");
    for (const [id, option] of [
      ["find-sensitive", "sensitive"],
      ["find-regex", "regex"],
    ]) {
      const button = $(id);
      button.setAttribute("aria-pressed", String(this.options[option]));
      button.title = this.t(`find.${option}`);
      button.setAttribute("aria-label", button.title);
    }
    for (const [id, key] of [
      ["find-previous", "find.previous"],
      ["find-next", "find.next"],
      ["find-close", "find.close"],
    ]) {
      $(id).title = this.t(key);
      $(id).setAttribute("aria-label", this.t(key));
    }
  }

  listen() {
    $("find-text").addEventListener("input", () => {
      clearTimeout(this.timer);
      this.timer = setTimeout(() => this.settle(), SETTLE);
    });
    $("find-text").addEventListener("keydown", (event) => {
      const key = keyOf(event);
      if (key === "Enter") {
        event.preventDefault();
        if (this.timer) {
          this.settle();
          return;
        }
        if (event.shiftKey) {
          this.step("previous");
        } else {
          this.step(this.index === null ? "here" : "next");
        }
      } else if (key === "Escape") {
        event.preventDefault();
        // It closes the bar only: the selection, which has the focus
        // again by the time the document hears it, stays.
        event.stopPropagation();
        this.hide();
      }
    });
    for (const [id, option] of [
      ["find-sensitive", "sensitive"],
      ["find-regex", "regex"],
    ]) {
      $(id).addEventListener("click", () => {
        this.options[option] = !this.options[option];
        this.settle();
        this.render();
      });
    }
    $("find-previous").addEventListener("click", () => this.step("previous"));
    $("find-next").addEventListener("click", () =>
      this.step(this.index === null ? "here" : "next"),
    );
    $("find-close").addEventListener("click", () => this.hide());
  }
}
