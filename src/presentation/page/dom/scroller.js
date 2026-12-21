// Scrolls a list or a dialog's body by code: by the wheel, by the keys
// ../lib/scrolling.js maps, and by a thin bar shown over it while the
// pointer is there, which can be dragged. The element is overflow: hidden:
// WebKitGTK draws text a user can scroll heavier than the rest of the page
// (see #body in style.css). Focus still scrolls it to what takes the keys.

import { scrollKeyDelta } from "../lib/scrolling.js";
import { thumb, topFromThumb, wheelPixels } from "../lib/viewport.js";

/** The bar's width and its gap from the element's edge, in pixels. */
const WIDTH = 6;
const GAP = 3;

/** Whether `element` takes typing, so that its own keys come first. */
function typing(element) {
  return (
    element instanceof HTMLInputElement ||
    element instanceof HTMLTextAreaElement ||
    element instanceof HTMLSelectElement
  );
}

/**
 * Makes `element` scroll by code. The keys are read on `keys`: the element
 * or the dialog around it, which has the keyboard while nothing in it does.
 * @param {HTMLElement} element
 * @param {HTMLElement} keys
 */
export function scroller(element, keys = element) {
  element.classList.add("scroller");
  const bar = document.createElement("div");
  bar.className = "scroller-thumb";
  bar.hidden = true;
  document.body.append(bar);
  let dragging = null;

  const draw = () => {
    const box = element.getBoundingClientRect();
    const total = element.scrollHeight;
    const visible = element.clientHeight;
    if (box.height === 0 || total <= visible) {
      bar.hidden = true;
      return;
    }
    const track = box.height - 2 * GAP;
    const { size, position } = thumb(element.scrollTop, total, visible, track);
    bar.style.top = `${box.top + GAP + position}px`;
    bar.style.left = `${box.right - WIDTH - GAP}px`;
    bar.style.height = `${size}px`;
    bar.hidden = false;
  };
  const by = (pixels) => {
    element.scrollTop += pixels;
    draw();
  };

  element.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      by(wheelPixels(event.deltaY, event.deltaMode, element.clientHeight, 1));
    },
    { passive: false },
  );
  keys.addEventListener("keydown", (event) => {
    if (event.ctrlKey || event.altKey || event.shiftKey || typing(event.target)) {
      return;
    }
    const delta = scrollKeyDelta(event.key, element.clientHeight);
    if (delta !== null && element.scrollHeight > element.clientHeight) {
      event.preventDefault();
      by(Math.max(-element.scrollHeight, Math.min(element.scrollHeight, delta)));
    }
  });
  element.addEventListener("scroll", () => {
    if (!bar.hidden) {
      draw();
    }
  });
  element.addEventListener("mouseenter", draw);
  element.addEventListener("mousemove", draw);
  const leave = (event) => {
    if (!dragging && event.relatedTarget !== bar && !element.contains(event.relatedTarget)) {
      bar.hidden = true;
    }
  };
  element.addEventListener("mouseleave", leave);
  bar.addEventListener("mouseleave", leave);
  bar.addEventListener("pointerdown", (event) => {
    event.preventDefault();
    bar.setPointerCapture(event.pointerId);
    dragging = {
      y: event.clientY,
      position: bar.offsetTop - element.getBoundingClientRect().top - GAP,
    };
    bar.classList.add("dragging");
  });
  bar.addEventListener("pointermove", (event) => {
    if (!dragging) {
      return;
    }
    const track = element.getBoundingClientRect().height - 2 * GAP;
    const position = dragging.position + event.clientY - dragging.y;
    element.scrollTop = topFromThumb(position, element.scrollHeight, element.clientHeight, track);
    draw();
  });
  const release = () => {
    dragging = null;
    bar.classList.remove("dragging");
  };
  bar.addEventListener("pointerup", release);
  bar.addEventListener("pointercancel", release);
}
