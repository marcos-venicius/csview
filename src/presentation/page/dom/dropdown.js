// The dropdown (FR-66): csview's own list to choose from, drawn over a
// native <select> that stays in the page, hidden, as its model. The select
// keeps the value, the options and the label, and fires "change" as before,
// so the code that fills and reads it is unchanged: setting its value, its
// options, `hidden` or `disabled`, or focusing it, acts on the dropdown.
// What the keys do and where the list goes is decided in ../lib/dropdown.js.
//
// The list is laid over everything, at the end of the body, placed by code:
// dialogs and the column menu clip what passes their edge. While it is open
// the keys are heard on the window, before the dialogs' own Esc and Tab.

import { actionOf, endOf, jumped, placed, stepped } from "../lib/dropdown.js";
import { scroller } from "./scroller.js";

/** Pixels between the trigger and its list. */
const GAP = 4;
const CHEVRON =
  '<svg class="dropdown-chevron" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>';
const VALUE = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value");

let made = 0;
/** The dropdown whose list is open, if any. */
let current = null;

window.addEventListener("keydown", (event) => current?.key(event), true);
document.addEventListener(
  "pointerdown",
  (event) => {
    if (current && !current.holds(event.target)) {
      current.close();
    }
  },
  true,
);
window.addEventListener("resize", () => current?.close());
window.addEventListener(
  "scroll",
  (event) => {
    if (current && !current.holds(event.target)) {
      current.close();
    }
  },
  true,
);

/** Turns every select under `root` into a dropdown. */
export function dropdowns(root) {
  for (const select of root.querySelectorAll("select")) {
    dropdown(select);
  }
}

/** Draws a dropdown over `select`, which stays as its model. */
export function dropdown(select) {
  if (select.closest(".dropdown")) {
    return;
  }
  made += 1;
  const box = document.createElement("div");
  box.className = "dropdown";
  if (select.id) {
    box.dataset.for = select.id;
  }
  const trigger = document.createElement("button");
  trigger.type = "button";
  trigger.className = "dropdown-trigger";
  trigger.setAttribute("role", "combobox");
  trigger.setAttribute("aria-haspopup", "listbox");
  trigger.setAttribute("aria-expanded", "false");
  trigger.innerHTML = `<span class="dropdown-value"></span>${CHEVRON}`;
  const shown = trigger.firstElementChild;
  const list = document.createElement("ul");
  list.className = "dropdown-list";
  list.id = `dropdown-list-${made}`;
  list.setAttribute("role", "listbox");
  list.hidden = true;
  trigger.setAttribute("aria-controls", list.id);
  select.before(box);
  box.append(select, trigger);
  document.body.append(list);
  scroller(list);

  // The trigger is named by the select's labels, or its own aria-label.
  const names = [...select.labels].map((label, index) => {
    const name = label.querySelector("span") ?? label;
    name.id ||= `dropdown-label-${made}-${index}`;
    return name.id;
  });
  if (names.length > 0) {
    trigger.setAttribute("aria-labelledby", names.join(" "));
  }
  for (const label of select.labels) {
    label.addEventListener("click", (event) => {
      if (!box.contains(event.target)) {
        event.preventDefault();
        trigger.focus();
      }
    });
  }

  let active = -1;
  const options = () =>
    [...select.options].map((option) => ({ label: option.textContent, disabled: option.disabled }));

  const draw = () => {
    shown.textContent = select.selectedOptions[0]?.textContent ?? "";
    trigger.disabled = select.disabled;
    box.hidden = select.hidden;
    const label = select.getAttribute("aria-label");
    if (label === null) {
      trigger.removeAttribute("aria-label");
    } else {
      trigger.setAttribute("aria-label", label);
    }
  };

  const highlight = (index) => {
    active = index;
    for (const item of list.children) {
      const here = Number(item.dataset.index) === index;
      item.classList.toggle("active", here);
      if (here) {
        trigger.setAttribute("aria-activedescendant", item.id);
        item.scrollIntoView({ block: "nearest" });
      }
    }
  };

  const choose = (index) => {
    if (index < 0 || index === select.selectedIndex || select.options[index].disabled) {
      return;
    }
    select.selectedIndex = index;
    draw();
    select.dispatchEvent(new Event("input", { bubbles: true }));
    select.dispatchEvent(new Event("change", { bubbles: true }));
  };

  const api = {
    holds: (node) => box.contains(node) || list.contains(node),
    close() {
      list.hidden = true;
      delete box.dataset.open;
      trigger.setAttribute("aria-expanded", "false");
      trigger.removeAttribute("aria-activedescendant");
      if (current === api) {
        current = null;
      }
    },
    key(event) {
      const action = actionOf(event.key, {
        alt: event.altKey,
        ctrl: event.ctrlKey || event.metaKey,
        open: true,
      });
      if (action === null) {
        return;
      }
      if (action === "choose-and-leave") {
        // Tab still moves the focus on, or round the dialog.
        choose(active);
        api.close();
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      const all = options();
      if (action === "step-down" || action === "step-up") {
        highlight(stepped(all, active, action === "step-down" ? 1 : -1));
      } else if (action === "first" || action === "last") {
        highlight(endOf(all, action));
      } else if (action === "jump") {
        const found = jumped(all, active, event.key);
        if (found >= 0) {
          highlight(found);
        }
      } else if (action === "choose") {
        choose(active);
        api.close();
      } else if (action === "cancel") {
        api.close();
      }
    },
  };

  const open = () => {
    if (select.disabled) {
      return;
    }
    current?.close();
    const all = options();
    list.replaceChildren(
      ...all.map((option, index) => {
        const item = document.createElement("li");
        item.className = "dropdown-option";
        item.id = `${list.id}-${index}`;
        item.dataset.index = String(index);
        item.setAttribute("role", "option");
        item.setAttribute("aria-selected", String(index === select.selectedIndex));
        item.setAttribute("aria-disabled", String(option.disabled));
        item.textContent = option.label;
        // The focus stays on the trigger, which has the keys.
        item.addEventListener("pointerdown", (event) => event.preventDefault());
        item.addEventListener("pointermove", () => {
          if (!option.disabled && active !== index) {
            highlight(index);
          }
        });
        item.addEventListener("click", () => {
          if (!option.disabled) {
            choose(index);
            api.close();
          }
        });
        return item;
      }),
    );
    const at = trigger.getBoundingClientRect();
    list.style.minWidth = `${at.width}px`;
    list.hidden = false;
    const spot = placed(at, list.offsetHeight, window.innerHeight, GAP);
    list.style.top = `${spot.top}px`;
    list.style.left = `${Math.max(GAP, Math.min(at.left, window.innerWidth - list.offsetWidth - GAP))}px`;
    box.dataset.open = "";
    trigger.setAttribute("aria-expanded", "true");
    current = api;
    highlight(select.selectedIndex >= 0 ? select.selectedIndex : endOf(all, "first"));
  };

  // A click from the pointer opens or closes it; one the keyboard makes
  // (detail 0) is left to the keys below.
  trigger.addEventListener("click", (event) => {
    if (event.detail === 0) {
      return;
    }
    if (current === api) {
      api.close();
    } else {
      open();
    }
  });
  trigger.addEventListener("keydown", (event) => {
    if (current === api) {
      return;
    }
    const action = actionOf(event.key, {
      alt: event.altKey,
      ctrl: event.ctrlKey || event.metaKey,
      open: false,
    });
    if (action === null) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    if (action === "open") {
      open();
    } else if (action === "jump") {
      choose(jumped(options(), select.selectedIndex, event.key));
    } else {
      choose(stepped(options(), select.selectedIndex, action === "step-down" ? 1 : -1));
    }
  });
  trigger.addEventListener("focusout", () => {
    if (current === api) {
      api.close();
    }
  });

  // The select stays the model: whatever the code does to it shows.
  new MutationObserver(() => {
    if (current === api) {
      api.close();
    }
    draw();
  }).observe(select, {
    attributes: true,
    attributeFilter: ["hidden", "disabled", "aria-label"],
    childList: true,
    subtree: true,
    characterData: true,
  });
  Object.defineProperty(select, "value", {
    configurable: true,
    get: () => VALUE.get.call(select),
    set: (value) => {
      VALUE.set.call(select, value);
      draw();
    },
  });
  select.focus = (options) => trigger.focus(options);
  draw();
}
