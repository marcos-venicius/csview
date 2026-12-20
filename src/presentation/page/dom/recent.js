// The start screen's recent files (FR-03): drawn from the list Rust sends
// (presentation/view.rs, `recent`); a click opens one, its × takes it off
// the list, and "Clear list" forgets them all. The files stay where they are. The texts are made in ../lib/format.js.

import { recentDetails } from "../lib/format.js";

const $ = (id) => document.getElementById(id);

export class RecentList {
  /**
   * @param {(key: string, values?: object) => string} t
   * @param {(message: object) => void} send message to Rust
   */
  constructor(t, send) {
    this.t = t;
    this.list = [];
    $("recent-list").addEventListener("click", (event) => {
      const item = event.target.closest("li[data-path]");
      if (!item) {
        return;
      }
      const path = item.dataset.path;
      const forget = event.target.closest(".recent-forget");
      send(forget ? { type: "forget-recent", path } : { type: "open", path });
    });
    $("recent-clear").addEventListener("click", () => send({ type: "clear-recent" }));
  }

  /** The × that takes a file off the list. */
  dismiss(label) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "recent-forget";
    button.title = label;
    button.setAttribute("aria-label", label);
    button.textContent = "×";
    return button;
  }

  /** Draws `list`, or the last one again, e.g. in a new language. */
  draw(list = this.list) {
    this.list = list;
    const language = document.documentElement.lang;
    $("recent").hidden = list.length === 0;
    const forget = this.t("recent.forget");
    $("recent-list").replaceChildren(
      ...list.map((file) => {
        const item = document.createElement("li");
        item.dataset.path = file.path;
        const button = document.createElement("button");
        button.type = "button";
        button.className = "recent-file";
        button.title = file.path;
        const name = document.createElement("span");
        name.className = "recent-name";
        name.textContent = file.name ?? file.path;
        const folder = document.createElement("span");
        folder.className = "recent-folder";
        folder.textContent = file.folder ?? "";
        const details = document.createElement("span");
        details.className = "recent-details";
        details.textContent = recentDetails(this.t, language, file);
        button.append(name, folder, details);
        item.append(button, this.dismiss(forget));
        return item;
      }),
    );
  }
}
