// The bar at the top of the grid that says the file changed on disk, or is
// gone, and offers to reload or keep the changes (FR-52).

import { diskBar } from "../lib/diskbar.js";

const $ = (id) => document.getElementById(id);

export class DiskBar {
  /**
   * @param {(key: string) => string} t
   * @param {(action: string) => void} run does what a button says
   */
  constructor(t, run) {
    this.t = t;
    $("disk-bar").addEventListener("click", (event) => {
      const button = event.target.closest("button");
      if (button) {
        run(button.value);
      }
    });
  }

  /** Shows what there is to say of a file `disk` on disk, `modified` or not. */
  draw(disk, modified) {
    const bar = diskBar(this.t, disk, modified);
    $("disk-bar").hidden = bar === null;
    if (!bar) {
      return;
    }
    $("disk-text").textContent = bar.text;
    $("disk-buttons").replaceChildren(
      ...bar.buttons.map((item, index) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = index === 0 ? "primary" : "secondary";
        button.value = item.action;
        button.textContent = item.label;
        return button;
      }),
    );
    const close = $("disk-close");
    close.hidden = !bar.close;
    close.title = this.t("disk.close");
    close.setAttribute("aria-label", this.t("disk.close"));
  }
}
