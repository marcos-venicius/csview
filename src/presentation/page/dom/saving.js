// Saving's questions, in the DOM: how to save a file elsewhere ("Save
// as", FR-19), asked before the system's file chooser opens, and what to
// do with unsaved changes when files close (FR-12). What they say is decided in ../lib/saving.js and
// ../lib/fileoptions.js.

import { formOf, optionsOf } from "../lib/fileoptions.js";
import { closeQuestion } from "../lib/saving.js";
import { Modal } from "./modal.js";

const $ = (id) => document.getElementById(id);

/** Asks which delimiter and encoding a file is saved with. */
export class SaveAsQuestion extends Modal {
  /** @param {(message: object) => void} send message to Rust */
  constructor(send) {
    super("save-as");
    this.send = send;
    this.tab = null;
    $("save-as-delimiter").addEventListener("change", () => this.showOther());
    $("save-as-other").addEventListener("input", () => this.showOther());
    $("save-as-save").addEventListener("click", () => this.save());
    this.element.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && event.target.tagName !== "BUTTON") {
        event.preventDefault();
        this.save();
      }
    });
  }

  /** Asks about tab `tab`'s file, read with `doc.delimiter` and `doc.encoding`. */
  ask(tab, doc) {
    this.tab = tab;
    const form = formOf({ delimiter: doc.delimiter });
    $("save-as-delimiter").value = form.delimiter;
    $("save-as-other").value = form.other;
    $("save-as-encoding").value = doc.encoding;
    this.showOther();
    this.show();
  }

  /** The delimiter and the encoding chosen, or null while there is none. */
  chosen() {
    return optionsOf({
      header: "auto",
      delimiter: $("save-as-delimiter").value,
      other: $("save-as-other").value,
      encoding: $("save-as-encoding").value,
    });
  }

  showOther() {
    $("save-as-other").hidden = $("save-as-delimiter").value !== "other";
    $("save-as-save").disabled = this.chosen() === null;
  }

  save() {
    const chosen = this.chosen();
    if (chosen === null) {
      return;
    }
    const tab = this.tab;
    this.hide();
    // Rust asks where, with the system's file chooser, then saves.
    this.send({ type: "save-as", tab, delimiter: chosen.delimiter, encoding: chosen.encoding });
  }

  initial() {
    return $("save-as-delimiter");
  }

  stops() {
    const controls = this.element.querySelectorAll("button, select, input");
    return [...controls].filter((control) => !control.disabled && control.offsetParent !== null);
  }
}

/** Asks whether to save the files being closed, drop their changes, or not close. */
export class CloseQuestion extends Modal {
  /**
   * @param {(key: string, values?: object) => string} t
   * @param {(message: object) => void} send message to Rust
   */
  constructor(t, send) {
    super("closing");
    this.t = t;
    this.send = send;
    this.answered = false;
    for (const choice of ["save", "discard"]) {
      $(`closing-${choice}`).addEventListener("click", () => this.answer(choice));
    }
  }

  /** Asks about `files`, the names of those with unsaved changes. */
  ask(files) {
    const question = closeQuestion(this.t, files);
    $("closing-text").textContent = question.text;
    $("closing-files").replaceChildren(
      ...question.list.map((name) => {
        const item = document.createElement("li");
        item.textContent = name;
        return item;
      }),
    );
    $("closing-save").textContent = question.save;
    $("closing-discard").textContent = question.discard;
    this.answered = false;
    this.show();
  }

  answer(choice) {
    this.answered = true;
    this.hide();
    this.send({ type: "close-answer", choice });
  }

  /** Closed any other way, nothing closes. */
  hide() {
    const asked = this.open && !this.answered;
    super.hide();
    if (asked) {
      this.answered = true;
      this.send({ type: "close-answer", choice: "cancel" });
    }
  }

  /** Saving is what loses nothing. */
  initial() {
    return $("closing-save");
  }
}
