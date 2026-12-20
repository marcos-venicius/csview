// The settings screen's DOM (FR-60): the language, the theme and how to read
// files. Every choice goes to Rust at once, which keeps it and applies it
// (presentation/window.rs); there is nothing to save here.

import { OptionsForm } from "./fileoptions.js";
import { Modal } from "./modal.js";

export class SettingsScreen extends Modal {
  /** @param {(message: object) => void} send message to Rust */
  constructor(send) {
    super("settings");
    this.element.addEventListener("change", (event) => {
      const { name, value } = event.target;
      if (name === "language" || name === "theme") {
        send({ type: "settings", [name]: value });
      }
    });
    const files = document.getElementById("settings-files");
    this.files = new OptionsForm(files, (options) => {
      if (options) {
        send({ type: "settings", files: options });
      }
    });
    // The note goes under the choices it is about.
    files.append(document.getElementById("settings-files-note"));
  }

  /** The chosen language, rather than the close button above it. */
  initial() {
    return this.element.querySelector("input:checked");
  }

  /** The chosen language and theme, how to read files, and the buttons, in page order. */
  stops() {
    const controls = this.element.querySelectorAll(
      "input:checked, select, input[type=text], button",
    );
    return [...controls].filter((control) => control.offsetParent !== null);
  }

  /** What the settings are (presentation/view.rs, `settings`). */
  draw(settings) {
    for (const input of this.element.querySelectorAll("input[name=language]")) {
      input.checked = input.value === settings.language;
    }
    for (const input of this.element.querySelectorAll("input[name=theme]")) {
      input.checked = input.value === settings.theme;
    }
    document.getElementById("settings-language-note").hidden = settings.chosen;
    this.files.draw(settings.files);
  }
}
