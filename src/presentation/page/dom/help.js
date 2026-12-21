// The shortcut help's DOM (FR-58): the places shortcuts work in on the
// left, under a search; the shortcuts of the one picked on the right, or,
// while searching, those that match in every place, with what matched
// marked. What to show is decided in ../lib/help.js.

import { helpGroups, searchHelp } from "../lib/help.js";
import { Modal } from "./modal.js";

const $ = (id) => document.getElementById(id);

export class HelpScreen extends Modal {
  constructor() {
    super("help");
    this.t = (key) => key;
    /** The shortcuts by where they work, with their text. */
    this.groups = [];
    /** The place picked, shown while not searching. */
    this.picked = null;
    $("help-search").addEventListener("input", () => this.render());
    $("help-contexts").addEventListener("click", (event) => {
      const button = event.target.closest("button[data-context]");
      if (button) {
        this.picked = button.dataset.context;
        $("help-search").value = "";
        this.render();
      }
    });
  }

  /**
   * Takes the shortcut table and the language's text.
   * @param {(key: string, values?: object) => string} t
   * @param {[string, string[], string][]} table action, key combinations and context, in order
   */
  draw(t, table) {
    this.t = t;
    this.groups = helpGroups(table).map(({ context, shortcuts }) => ({
      context,
      shortcuts: shortcuts.map(([action, keys]) => ({ label: t(`action.${action}`), keys })),
    }));
    this.picked ??= this.groups[0]?.context ?? null;
    this.render();
  }

  show() {
    super.show();
    $("help-search").select();
  }

  /** The search starts every time the help opens. */
  initial() {
    return $("help-search");
  }

  render() {
    const t = this.t;
    const query = $("help-search").value;
    const found = searchHelp(this.groups, query);
    const searching = found.length !== this.groups.length || query.trim() !== "";
    const counts = new Map(found.map((group) => [group.context, group.rows.length]));
    $("help-contexts").replaceChildren(
      ...this.groups.map(({ context, shortcuts }) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "help-context";
        button.dataset.context = context;
        const picked = !searching && context === this.picked;
        button.setAttribute("aria-pressed", String(picked));
        const count = searching ? (counts.get(context) ?? 0) : shortcuts.length;
        button.classList.toggle("none", count === 0);
        const name = document.createElement("span");
        name.textContent = t(`help.context.${context}`);
        const number = document.createElement("span");
        number.className = "help-count";
        number.textContent = String(count);
        button.append(name, number);
        return button;
      }),
    );
    const total = found.reduce((sum, group) => sum + group.rows.length, 0);
    $("help-heading").textContent = searching
      ? t(total === 1 ? "help.results_one" : "help.results", { count: total })
      : t(`help.context.${this.picked}`);
    $("help-empty").hidden = !searching || total > 0;
    const shown = searching ? found : found.filter((group) => group.context === this.picked);
    $("help-list").replaceChildren(
      ...shown.map((group) => {
        const section = document.createElement("tbody");
        if (searching) {
          const heading = document.createElement("tr");
          const title = document.createElement("th");
          title.colSpan = 2;
          title.scope = "colgroup";
          title.textContent = t(`help.context.${group.context}`);
          heading.append(title);
          section.append(heading);
        }
        section.append(...group.rows.map((row) => this.row(row)));
        return section;
      }),
    );
    $("help-pane").scrollTop = 0;
  }

  /** A shortcut's row: what it does, then its keys, with what matched marked. */
  row({ label, keys, mark, keyMarks }) {
    const row = document.createElement("tr");
    const what = document.createElement("td");
    if (mark) {
      const marked = document.createElement("mark");
      marked.textContent = label.slice(mark.start, mark.end);
      what.append(label.slice(0, mark.start), marked, label.slice(mark.end));
    } else {
      what.textContent = label;
    }
    const cell = document.createElement("td");
    cell.append(
      ...keys.map((combo, index) => {
        const key = document.createElement("kbd");
        key.textContent = combo;
        key.classList.toggle("marked", keyMarks[index]);
        return key;
      }),
    );
    row.append(what, cell);
    return row;
  }
}
