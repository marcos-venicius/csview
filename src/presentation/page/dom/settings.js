// The settings screen's DOM (FR-60): a modal with the language and the theme.
// Every choice goes to Rust at once, which keeps it and applies it
// (presentation/window.rs); there is nothing to save here.

const $ = (id) => document.getElementById(id);

export class SettingsScreen {
  /** @param {(message: object) => void} send message to Rust */
  constructor(send) {
    this.send = send;
    this.returnTo = null;
    this.listen();
  }

  get open() {
    return !$("settings").hidden;
  }

  show() {
    if (this.open) {
      return;
    }
    this.returnTo = document.activeElement;
    $("settings").hidden = false;
    document.querySelector("#settings input:checked")?.focus();
  }

  hide() {
    if (!this.open) {
      return;
    }
    $("settings").hidden = true;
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

  /** What the settings are (presentation/view.rs, `settings`). */
  draw(settings) {
    for (const input of document.querySelectorAll("#settings input[name=language]")) {
      input.checked = input.value === settings.language;
    }
    for (const input of document.querySelectorAll("#settings input[name=theme]")) {
      input.checked = input.value === settings.theme;
    }
    $("settings-language-note").hidden = settings.chosen;
  }

  listen() {
    const screen = $("settings");
    screen.addEventListener("change", (event) => {
      const { name, value } = event.target;
      if (name === "language" || name === "theme") {
        this.send({ type: "settings", [name]: value });
      }
    });
    screen.addEventListener("click", (event) => {
      // The dimmed app around the dialog, and the close buttons.
      if (event.target === screen || event.target.closest("[data-close]")) {
        this.hide();
      }
    });
    screen.addEventListener("keydown", (event) => {
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        this.hide();
      } else if (event.key === "Tab") {
        this.trap(event);
      }
    });
  }

  /** Keeps Tab inside the dialog while it is open. */
  trap(event) {
    const stops = [...document.querySelectorAll("#settings input:checked, #settings button")];
    const first = stops[0];
    const last = stops.at(-1);
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  }
}
