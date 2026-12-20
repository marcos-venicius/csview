// The "Sorted by" strip's DOM (FR-27): each criterion in priority order,
// which a click turns around, × takes out and a drag moves; and "Clear
// sort". The decisions are in ../lib/sortlist.js.

import { markOf, moved, toggled, unsorted } from "../lib/sortlist.js";
import { landing } from "../lib/tabs.js";

const $ = (id) => document.getElementById(id);

/** How far the pointer moves before a press is a drag, in pixels. */
const DRAG_AFTER = 4;

export class SortBar {
  /**
   * @param {(key: string, values?: object) => string} t
   * @param {(message: object) => void} send message to Rust
   */
  constructor(t, send) {
    this.t = t;
    this.send = send;
    this.tab = 0;
    this.list = [];
    this.columns = [];
    $("sort-clear").addEventListener("click", () => this.sort([]));
  }

  /** Shows tab `tab`'s sort, as its description `doc` has it. */
  draw(tab, doc) {
    this.tab = tab;
    this.list = doc?.sort ?? [];
    this.columns = doc?.columns ?? [];
    $("sortbar").hidden = this.list.length === 0;
    $("sortbar-list").replaceChildren(
      ...this.list.map((criterion, index) => this.chip(criterion, index)),
    );
  }

  chip(criterion, index) {
    const title = this.columns[criterion.column]?.title ?? "";
    const mark = markOf(this.list, criterion.column);
    const chip = document.createElement("span");
    chip.className = "sort-chip";
    const turn = document.createElement("button");
    turn.type = "button";
    turn.className = "sort-turn";
    turn.textContent = `${title} ${mark.arrow}`;
    turn.title = this.t("sort.toggle", { column: title });
    turn.addEventListener("click", () => {
      if (!this.dragged) {
        this.sort(toggled(this.list, index));
      }
    });
    turn.addEventListener("pointerdown", (event) => this.press(event, index));
    const drop = document.createElement("button");
    drop.type = "button";
    drop.className = "sort-drop";
    drop.textContent = "×";
    const label = this.t("sort.drop", { column: title });
    drop.title = label;
    drop.setAttribute("aria-label", label);
    drop.addEventListener("click", () => this.sort(unsorted(this.list, criterion.column)));
    chip.append(turn, drop);
    return chip;
  }

  /** A press on a criterion: a click, or the start of a drag. */
  press(event, from) {
    if (event.button !== 0) {
      return;
    }
    const chips = [...$("sortbar-list").children];
    const slots = chips.map((chip) => ({ left: chip.offsetLeft, width: chip.offsetWidth }));
    const start = event.clientX;
    const target = event.currentTarget;
    target.setPointerCapture(event.pointerId);
    this.dragged = false;
    let to = from;
    const move = (moving) => {
      const by = moving.clientX - start;
      if (!this.dragged && Math.abs(by) < DRAG_AFTER) {
        return;
      }
      this.dragged = true;
      const landed = landing(slots, from, by);
      to = landed.to;
      chips.forEach((chip, index) => {
        chip.style.transform = `translateX(${index === from ? landed.by : landed.shifts[index]}px)`;
      });
      chips[from].classList.add("dragging");
    };
    const stop = () => {
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", stop);
      target.removeEventListener("pointercancel", stop);
      for (const chip of chips) {
        chip.style.transform = "";
        chip.classList.remove("dragging");
      }
      if (this.dragged && to !== from) {
        this.sort(moved(this.list, from, to));
      }
      // The click that ends a drag is not a click on the criterion.
      setTimeout(() => {
        this.dragged = false;
      });
    };
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", stop);
    target.addEventListener("pointercancel", stop);
  }

  sort(list) {
    this.send({ type: "sort", tab: this.tab, sort: list });
  }
}
