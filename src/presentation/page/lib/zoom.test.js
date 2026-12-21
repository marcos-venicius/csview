import assert from "node:assert/strict";
import { test } from "node:test";

import { WHEEL_STEP, wheelZoom, zoomText } from "./zoom.js";

const t = (key, values) => `${key} ${JSON.stringify(values)}`;

test("the status bar shows the zoom only away from 100%", () => {
  assert.equal(zoomText(t, 100), "");
  assert.equal(zoomText(t, 110), 'status.zoom {"percent":110}');
  assert.equal(zoomText(t, 50), 'status.zoom {"percent":50}');
});

test("a wheel in lines or pages steps at each event", () => {
  assert.deepEqual(wheelZoom(0, -3, 1), { change: "in", rest: 0 });
  assert.deepEqual(wheelZoom(0, 3, 1), { change: "out", rest: 0 });
  assert.deepEqual(wheelZoom(20, 1, 2), { change: "out", rest: 0 });
  assert.deepEqual(wheelZoom(0, 0, 1), { change: null, rest: 0 });
});

test("a wheel in pixels steps once it has gone far enough one way", () => {
  assert.deepEqual(wheelZoom(0, -WHEEL_STEP, 0), { change: "in", rest: 0 });
  assert.deepEqual(wheelZoom(0, WHEEL_STEP, 0), { change: "out", rest: 0 });
  assert.deepEqual(wheelZoom(0, 20, 0), { change: null, rest: 20 });
  assert.deepEqual(wheelZoom(20, 20, 0), { change: null, rest: 40 });
  assert.deepEqual(wheelZoom(40, 20, 0), { change: "out", rest: 0 });
  assert.deepEqual(wheelZoom(-40, -9, 0), { change: null, rest: -49 });
  assert.deepEqual(wheelZoom(-49, -1, 0), { change: "in", rest: 0 });
  // Back the other way, the two cancel out.
  assert.deepEqual(wheelZoom(40, -30, 0), { change: null, rest: 10 });
});
