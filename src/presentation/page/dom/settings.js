// The settings screen's DOM (FR-60): the language and the theme. Every choice
// goes to Rust at once, which keeps it and applies it
// (presentation/window.rs); there is nothing to save here.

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
  }

  /** The chosen language, rather than the close button above it. */
  initial() {
    return this.element.querySelector("input:checked");
  }

  /** The chosen language and theme, and the buttons, in page order. */
  stops() {
    return [...this.element.querySelectorAll("input:checked, button")];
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
  }
}
