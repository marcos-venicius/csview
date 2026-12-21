// The menu a right click on the grid opens, under the pointer (FR-36,
// FR-44): cut, copy, paste, and adding, copying and deleting rows.

import { cellMenu } from "../lib/cellmenu.js";
import { keyOf } from "../lib/keys.js";

const $ = (id) => document.getElementById(id);

export class CellMenu {
  /**
   * @param {(action: string) => void} run does what an item says
   */
  constructor(run) {
    this.run = run;
    const menu = $("cell-menu");
    menu.addEventListener("click", (event) => {
      const item = event.target.closest("button");
      this.close();
      if (item && !item.disabled) {
        this.run(item.value);
      }
    });
    document.addEventListener("pointerdown", (event) => {
      if (!event.target.closest("#cell-menu")) {
        this.close();
      }
    });
    document.addEventListener("keydown", (event) => {
      if (keyOf(event) === "Escape") {
        this.close();
      }
    });
    window.addEventListener("blur", () => this.close());
  }

  /** Whether it is open. */
  get open() {
    return !$("cell-menu").hidden;
  }

  /** Opens at `x`, `y`, with the items `cellMenu` makes of the rest. */
  show(x, y, t, rows, count, locked, shortcuts) {
    const menu = $("cell-menu");
    menu.replaceChildren(
      ...cellMenu(t, rows, count, locked, shortcuts).map((item) => {
        if (!item) {
          const line = document.createElement("hr");
          line.className = "menu-line";
          return line;
        }
        const button = document.createElement("button");
        button.type = "button";
        button.setAttribute("role", "menuitem");
        button.value = item.action;
        button.disabled = item.disabled;
        const label = document.createElement("span");
        label.textContent = item.label;
        const keys = document.createElement("span");
        keys.className = "menu-keys";
        keys.textContent = item.keys;
        button.append(label, keys);
        return button;
      }),
    );
    menu.hidden = false;
    // Under the pointer, pulled back in where it would run off the window.
    const box = menu.getBoundingClientRect();
    menu.style.left = `${Math.max(4, Math.min(x, window.innerWidth - box.width - 4))}px`;
    menu.style.top = `${Math.max(4, Math.min(y, window.innerHeight - box.height - 4))}px`;
    menu.querySelector("button:enabled")?.focus();
  }

  close() {
    $("cell-menu").hidden = true;
  }
}
