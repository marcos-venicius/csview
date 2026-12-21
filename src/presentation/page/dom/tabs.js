// The tab strip's DOM, adapted from mark: draws the tabs Rust sends and
// turns clicks, the middle button, drags and the tab menu into messages.
// Rust owns the tabs (application/tabs.rs) and answers every message with
// the strip as it now is. The decisions are in ../lib/tabs.js, where they
// are tested.

import { keyOf } from "../lib/keys.js";
import { isBare, landing, menuDisabled } from "../lib/tabs.js";

const $ = (id) => document.getElementById(id);

/** How far a press may wobble and still be a click, in pixels. */
const DRAG_SLACK = 5;
/** As long as the slide in style.css, and a little over, in milliseconds. */
const DRAG_SETTLE = 170;

export class TabStrip {
  /**
   * @param {(key: string, values?: object) => string} t
   * @param {(message: object) => void} send message to Rust
   * @param {() => void} leaving called before a message that may change the
   *   tab on screen, so that where the user was reaches Rust first
   */
  constructor(t, send, leaving) {
    this.t = t;
    this.send = send;
    this.leaving = leaving;
    this.list = [];
    this.active = 0;
    this.drag = null;
    this.dragged = false;
    this.menuTab = -1;
    this.listen();
  }

  /** Draws the strip Rust sent (presentation/sheet.rs, `strip`). */
  draw(list, active) {
    this.list = list;
    this.active = active;
    this.render();
  }

  /** Draws the strip again, e.g. in a new language. */
  render() {
    const strip = $("tabs-list");
    const close = this.t("action.close_tab");
    // Closing a single empty tab does nothing, so its × is off.
    const bare = isBare(this.list);
    strip.replaceChildren(
      ...this.list.map((tab, index) => {
        const node = document.createElement("div");
        node.className = "tab";
        node.setAttribute("role", "tab");
        node.setAttribute("aria-selected", String(index === this.active));
        node.dataset.index = index;
        node.title = tab.path ?? "";
        const name = document.createElement("span");
        name.className = "tab-name";
        name.textContent = tab.name ?? this.t("tabs.new_tab");
        const button = document.createElement("button");
        button.type = "button";
        button.className = "tab-close";
        button.title = close;
        button.setAttribute("aria-label", close);
        button.textContent = "×";
        button.disabled = bare;
        if (tab.modified) {
          const modified = document.createElement("span");
          modified.className = "tab-modified";
          modified.title = this.t("tabs.modified");
          modified.textContent = "●";
          node.append(modified);
        }
        node.append(name, button);
        return node;
      }),
    );
    strip.children[this.active]?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }

  /** Shows the tab at `index`. */
  select(index) {
    if (index !== this.active && index >= 0 && index < this.list.length) {
      this.leaving();
      this.send({ type: "select-tab", index });
    }
  }

  /** Closes tabs, counted from the one at `index`. */
  close(index, scope = "this") {
    this.leaving();
    this.send({ type: "close-tabs", index, scope });
  }

  /** A new, empty tab. */
  add() {
    this.leaving();
    this.send({ type: "new-tab" });
  }

  listen() {
    const tabs = $("tabs");
    const strip = $("tabs-list");
    const at = (event) => {
      const tab = event.target.closest(".tab");
      return tab ? Number(tab.dataset.index) : -1;
    };

    tabs.addEventListener("click", (event) => {
      // The click that ends a drag lands on the tab dragged, and is not a
      // request to show it.
      if (this.dragged) {
        this.dragged = false;
        return;
      }
      const index = at(event);
      if (index < 0) {
        return;
      }
      const button = event.target.closest(".tab-close");
      if (button) {
        if (!button.disabled) {
          this.close(index);
        }
      } else {
        this.select(index);
      }
    });

    // The middle button closes a tab without showing it first.
    tabs.addEventListener("auxclick", (event) => {
      const index = at(event);
      if (event.button === 1 && index >= 0) {
        event.preventDefault();
        this.close(index);
      }
    });

    // Dragging is done with pointer events: wry takes the page's own drag
    // events away, since Rust handles dropped files (window.rs).
    strip.addEventListener("mousedown", (event) => {
      if (event.button === 0 && !event.target.closest(".tab-close")) {
        event.preventDefault();
      }
    });
    strip.addEventListener("pointerdown", (event) => {
      const tab = event.target.closest(".tab");
      if (event.button !== 0 || !tab || event.target.closest(".tab-close")) {
        return;
      }
      this.dragged = false;
      this.drag = { tab, from: at(event), x: event.clientX, pointer: event.pointerId };
    });
    strip.addEventListener("pointermove", (event) => this.moveDrag(event));
    strip.addEventListener("pointerup", (event) => this.endDrag(event));
    strip.addEventListener("pointercancel", (event) => this.endDrag(event));

    tabs.addEventListener("contextmenu", (event) => {
      event.preventDefault();
      const index = at(event);
      if (index < 0) {
        this.closeMenu();
      } else {
        this.openMenu(index, event.clientX, event.clientY);
      }
    });
    const menu = $("tab-menu");
    menu.addEventListener("click", (event) => {
      const item = event.target.closest("button");
      if (item && this.menuTab >= 0) {
        this.close(this.menuTab, item.value);
      }
      this.closeMenu();
    });
    document.addEventListener("pointerdown", (event) => {
      if (!event.target.closest("#tab-menu")) {
        this.closeMenu();
      }
    });
    document.addEventListener("keydown", (event) => {
      if (keyOf(event) === "Escape") {
        this.closeMenu();
      }
    });
    window.addEventListener("blur", () => this.closeMenu());
  }

  moveDrag(event) {
    const drag = this.drag;
    if (!drag || event.pointerId !== drag.pointer) {
      return;
    }
    const strip = $("tabs-list");
    if (!drag.slots) {
      // A press that wobbles is still a click.
      if (Math.abs(event.clientX - drag.x) < DRAG_SLACK) {
        return;
      }
      this.dragged = true;
      drag.slots = [...strip.children].map((tab) => {
        const box = tab.getBoundingClientRect();
        return { left: box.left, width: box.width };
      });
      drag.tab.classList.add("dragging");
      document.documentElement.toggleAttribute("data-tab-dragging", true);
      // From here on the moves belong to the tab wherever the pointer goes.
      // Not before: a captured pointer would take the click from the ×.
      drag.tab.setPointerCapture(drag.pointer);
    }
    const landed = landing(drag.slots, drag.from, event.clientX - drag.x);
    drag.to = landed.to;
    drag.tab.style.transform = `translateX(${landed.by}px)`;
    [...strip.children].forEach((tab, index) => {
      if (index !== drag.from) {
        tab.style.transform = landed.shifts[index] ? `translateX(${landed.shifts[index]}px)` : "";
      }
    });
  }

  endDrag(event) {
    const drag = this.drag;
    if (!drag || event.pointerId !== drag.pointer) {
      return;
    }
    this.drag = null;
    if (!drag.slots) {
      return;
    }
    // Let go between two places, the tab slides the rest of the way into the
    // one it was over, then Rust is told and draws the strip in its order.
    let rest = 0;
    for (let at = drag.from + 1; at <= drag.to; at += 1) {
      rest += drag.slots[at].width;
    }
    for (let at = drag.to; at < drag.from; at += 1) {
      rest -= drag.slots[at].width;
    }
    drag.tab.classList.add("settling");
    drag.tab.style.transform = `translateX(${rest}px)`;
    setTimeout(() => {
      document.documentElement.toggleAttribute("data-tab-dragging", false);
      if (drag.to === drag.from) {
        this.render();
      } else {
        this.send({ type: "move-tab", from: drag.from, to: drag.to });
      }
    }, DRAG_SETTLE);
  }

  openMenu(index, x, y) {
    this.menuTab = index;
    const disabled = menuDisabled(index, this.list.length, isBare(this.list));
    const menu = $("tab-menu");
    const items = [...menu.querySelectorAll("button")];
    for (const item of items) {
      item.disabled = disabled[item.value];
    }
    menu.hidden = false;
    // Under the pointer, pulled back in where it would run off the window.
    // Measured once shown: hidden, it has no size.
    const box = menu.getBoundingClientRect();
    menu.style.left = `${Math.max(4, Math.min(x, window.innerWidth - box.width - 4))}px`;
    menu.style.top = `${Math.max(4, Math.min(y, window.innerHeight - box.height - 4))}px`;
    items.find((item) => !item.disabled)?.focus();
  }

  closeMenu() {
    const menu = $("tab-menu");
    if (!menu.hidden) {
      menu.hidden = true;
      this.menuTab = -1;
    }
  }
}
