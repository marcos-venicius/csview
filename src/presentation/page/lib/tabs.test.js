import assert from "node:assert/strict";
import { test } from "node:test";
import { cycle, isBare, landing, menuDisabled } from "./tabs.js";

// Four tabs of 100px from x = 10, and one of 50px at the end.
const slots = [
  { left: 10, width: 100 },
  { left: 110, width: 100 },
  { left: 210, width: 100 },
  { left: 310, width: 50 },
];

test("a tab that hardly moves stays", () => {
  assert.deepEqual(landing(slots, 1, 0), { to: 1, shifts: [0, 0, 0, 0], by: 0 });
  assert.deepEqual(landing(slots, 1, 49), { to: 1, shifts: [0, 0, 0, 0], by: 49 });
  assert.deepEqual(landing(slots, 1, -49), { to: 1, shifts: [0, 0, 0, 0], by: -49 });
});

test("passing a neighbour's middle takes its place", () => {
  // The trailing edge, at 210 + 51, is past the middle of the third (260).
  assert.deepEqual(landing(slots, 1, 51), { to: 2, shifts: [0, 0, -100, 0], by: 51 });
  // The leading edge, at 110 - 51, is before the middle of the first (60).
  assert.deepEqual(landing(slots, 1, -51), { to: 0, shifts: [100, 0, 0, 0], by: -51 });
  // Exactly on a middle is not past it.
  assert.equal(landing(slots, 1, 50).to, 1);
  assert.equal(landing(slots, 1, -50).to, 1);
});

test("a tab can pass several", () => {
  assert.deepEqual(landing(slots, 0, 230), { to: 3, shifts: [0, -100, -100, -100], by: 230 });
  assert.deepEqual(landing(slots, 3, -300), {
    to: 0,
    shifts: [50, 50, 50, 0],
    by: -300,
  });
});

test("the drag is held inside the strip", () => {
  // The last tab ends at 360: the first can go 250 to the right at most.
  assert.deepEqual(landing(slots, 0, 1000), { to: 3, shifts: [0, -100, -100, -100], by: 250 });
  assert.deepEqual(landing(slots, 2, -1000), { to: 0, shifts: [100, 100, 0, 0], by: -200 });
  assert.deepEqual(landing(slots, 0, -5), { to: 0, shifts: [0, 0, 0, 0], by: 0 });
  assert.deepEqual(landing(slots, 3, 5), { to: 3, shifts: [0, 0, 0, 0], by: 0 });
});

test("one tab has nowhere to go", () => {
  assert.deepEqual(landing([{ left: 0, width: 80 }], 0, 40), { to: 0, shifts: [0], by: 0 });
});

test("cycling goes round", () => {
  assert.equal(cycle(0, 3, 1), 1);
  assert.equal(cycle(2, 3, 1), 0);
  assert.equal(cycle(0, 3, -1), 2);
  assert.equal(cycle(1, 3, -1), 0);
  assert.equal(cycle(0, 1, 1), 0);
  assert.equal(cycle(0, 1, -1), 0);
  assert.equal(cycle(1, 3, -4), 0);
});

test("the menu greys what would close nothing", () => {
  assert.deepEqual(menuDisabled(0, 1, true), {
    this: true,
    others: true,
    right: true,
    left: true,
    all: true,
  });
  assert.deepEqual(menuDisabled(0, 1, false), {
    this: false,
    others: true,
    right: true,
    left: true,
    all: false,
  });
  assert.deepEqual(menuDisabled(1, 3, false), {
    this: false,
    others: false,
    right: false,
    left: false,
    all: false,
  });
  assert.deepEqual(menuDisabled(2, 3, false).right, true);
  assert.deepEqual(menuDisabled(2, 3, false).left, false);
  assert.deepEqual(menuDisabled(0, 2, false).others, false);
});

test("a single empty tab is bare", () => {
  assert.equal(isBare([{ id: 1, name: null }]), true);
  assert.equal(isBare([{ id: 1, name: "a.csv" }]), false);
  assert.equal(
    isBare([
      { id: 1, name: null },
      { id: 2, name: null },
    ]),
    false,
  );
  assert.equal(isBare([]), false);
});
