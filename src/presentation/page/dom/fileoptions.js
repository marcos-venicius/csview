// How to read a file (FR-13 to FR-15), in the DOM: the form the settings
// screen and the file options panel share, and the panel itself, which
// reads the file on screen again. The form's decisions are in
// ../lib/fileoptions.js.

import { formOf, optionsOf } from "../lib/fileoptions.js";
import { dropdowns } from "./dropdown.js";
import { Modal } from "./modal.js";

const $ = (id) => document.getElementById(id);

/** The header, delimiter and encoding choices, put inside `container`. */
export class OptionsForm {
  /**
   * @param {HTMLElement} container
   * @param {(options: object | null) => void} changed told the options the
   *   form makes after every change, null while they are none
   */
  constructor(container, changed) {
    this.element = $("file-options-form").content.firstElementChild.cloneNode(true);
    container.append(this.element);
    dropdowns(this.element);
    this.element.addEventListener("change", () => {
      this.showOther();
      changed(this.options());
    });
    this.field("other").addEventListener("input", () => changed(this.options()));
  }

  field(name) {
    return this.element.querySelector(`[name=${name}]`);
  }

  /** Shows `options` (application/options.rs). */
  draw(options) {
    const form = formOf(options);
    for (const [name, value] of Object.entries(form)) {
      this.field(name).value = value;
    }
    this.showOther();
  }

  /** The options the form makes, or null while the other delimiter is none. */
  options() {
    return optionsOf({
      header: this.field("header").value,
      delimiter: this.field("delimiter").value,
      other: this.field("other").value,
      encoding: this.field("encoding").value,
    });
  }

  showOther() {
    this.field("other").hidden = this.field("delimiter").value !== "other";
  }
}

/** The panel that reads the file on screen again, another way. */
export class FileOptionsPanel extends Modal {
  /** @param {(message: object) => void} send message to Rust */
  constructor(send) {
    super("file-options");
    this.send = send;
    this.tab = 0;
    this.form = new OptionsForm($("file-options-body"), (options) => {
      $("file-options-reopen").disabled = options === null;
    });
    $("file-options-reopen").addEventListener("click", () => this.reopen());
    this.element.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && !event.target.closest("button")) {
        event.preventDefault();
        this.reopen();
      }
    });
  }

  /** Opens the panel for tab `tab`'s file, `name`, as the user chose to read it. */
  openFor(tab, name, options) {
    this.tab = tab;
    $("file-options-file").textContent = name;
    this.form.draw(options);
    $("file-options-reopen").disabled = false;
    this.show();
  }

  initial() {
    return this.form.field("header");
  }

  stops() {
    const controls = this.element.querySelectorAll("button, select, input");
    return [...controls].filter((control) => !control.disabled && control.offsetParent !== null);
  }

  reopen() {
    const options = this.form.options();
    if (options === null) {
      return;
    }
    this.hide();
    this.asked = options;
    this.send({ type: "reopen", tab: this.tab, options });
  }

  /** Reads the file again as last asked, dropping its unsaved changes. */
  reopenAnyway() {
    this.send({ type: "reopen", tab: this.tab, options: this.asked, discard: true });
  }
}
