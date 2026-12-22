// Renaming a column's title in place (FR-35): a field over the title,
// which Enter or leaving it writes and Esc leaves as it was.

const $ = (id) => document.getElementById(id);

export class TitleEditor {
  /**
   * @param {(key: string, values?: object) => string} t
   * @param {(message: object) => void} send message to Rust
   */
  constructor(t, send) {
    this.t = t;
    this.send = send;
    this.field = null;
  }

  /** Edits the title of `column` of tab `tab`, `title`, over `node`. */
  start(tab, column, title, node) {
    this.stop(false);
    const box = node.getBoundingClientRect();
    const field = document.createElement("input");
    field.id = "title-field";
    field.value = title;
    field.setAttribute("aria-label", this.t("rename.label", { column: title }));
    // At least wide enough to type in, kept inside the window: a column
    // just inserted at the right edge is narrow.
    const width = Math.max(box.width, 120);
    field.style.left = `${Math.max(0, Math.min(box.left, window.innerWidth - width))}px`;
    field.style.top = `${box.top}px`;
    field.style.width = `${width}px`;
    field.style.height = `${box.height}px`;
    document.body.append(field);
    this.field = { field, tab, column, title };
    field.addEventListener("keydown", (event) => {
      // Its keys are its own: none reaches the grid or the shortcuts.
      event.stopPropagation();
      if (event.key === "Enter") {
        event.preventDefault();
        this.stop(true);
      } else if (event.key === "Escape") {
        event.preventDefault();
        this.stop(false);
      }
    });
    field.addEventListener("blur", () => this.stop(true));
    field.focus();
    field.select();
  }

  /** Ends the editing, writing the title when `write` and it changed. */
  stop(write) {
    const editing = this.field;
    if (!editing) {
      return;
    }
    this.field = null;
    editing.field.remove();
    if (write && editing.field.value !== editing.title) {
      this.send({
        type: "rename",
        tab: editing.tab,
        column: editing.column,
        text: editing.field.value,
      });
    }
    $("body").focus();
  }
}
