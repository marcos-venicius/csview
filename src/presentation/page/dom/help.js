// The shortcut help's DOM (FR-58): every shortcut in the table Rust sends
// (presentation/shortcuts.rs), with what it does.

import { Modal } from "./modal.js";

export class HelpScreen extends Modal {
  constructor() {
    super("help");
  }

  /**
   * Lists the shortcuts.
   * @param {(key: string) => string} t
   * @param {[string, string[]][]} shortcuts action and key combinations, in order
   */
  draw(t, shortcuts) {
    const rows = shortcuts.map(([action, combos]) => {
      const row = document.createElement("tr");
      const what = document.createElement("td");
      what.textContent = t(`action.${action}`);
      const keys = document.createElement("td");
      keys.append(
        ...combos.map((combo) => {
          const key = document.createElement("kbd");
          key.textContent = combo;
          return key;
        }),
      );
      row.append(what, keys);
      return row;
    });
    document.getElementById("help-list").replaceChildren(...rows);
  }
}
