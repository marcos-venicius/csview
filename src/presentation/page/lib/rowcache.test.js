import assert from "node:assert/strict";
import { test } from "node:test";

import { BLOCK, blockOf, RowCache } from "./rowcache.js";

const rows = (first, count) => Array.from({ length: count }, (_, i) => [`${first + i}`]);

test("blocks are aligned", () => {
  assert.equal(blockOf(0), 0);
  assert.equal(blockOf(BLOCK - 1), 0);
  assert.equal(blockOf(BLOCK), BLOCK);
  assert.equal(blockOf(BLOCK * 3 + 5), BLOCK * 3);
});

test("asks for each missing block once", () => {
  const cache = new RowCache();
  assert.deepEqual(cache.missing(0, 10), [0]);
  assert.deepEqual(cache.missing(0, 10), []);
  assert.deepEqual(cache.missing(BLOCK - 5, 10), [BLOCK]);
  assert.deepEqual(cache.missing(BLOCK * 2, BLOCK * 2), [BLOCK * 2, BLOCK * 3]);
  assert.deepEqual(cache.missing(BLOCK * 5, BLOCK + 1), [BLOCK * 5, BLOCK * 6]);
  assert.deepEqual(cache.missing(BLOCK * 9, 0), []);
  assert.deepEqual(cache.missing(BLOCK * 9, -1), []);
  assert.deepEqual(cache.missing(BLOCK * 9 + 5, 0), []);
});

test("stored rows are found by row", () => {
  const cache = new RowCache();
  cache.missing(BLOCK, 1);
  cache.store(BLOCK, rows(BLOCK, BLOCK));
  assert.deepEqual(cache.row(BLOCK), [`${BLOCK}`]);
  assert.deepEqual(cache.row(BLOCK * 2 - 1), [`${BLOCK * 2 - 1}`]);
  assert.equal(cache.row(0), undefined);
  assert.equal(cache.row(BLOCK * 2), undefined);
  assert.deepEqual(cache.missing(BLOCK, BLOCK), []);
});

test("a short last block is kept as it is", () => {
  const cache = new RowCache();
  cache.store(0, rows(0, 3));
  assert.deepEqual(cache.row(2), ["2"]);
  assert.equal(cache.row(3), undefined);
  assert.deepEqual(cache.missing(0, 5), []);
});

test("the oldest blocks are dropped and can be asked for again", () => {
  const cache = new RowCache(2);
  cache.store(0, rows(0, 1));
  cache.store(BLOCK, rows(BLOCK, 1));
  cache.store(0, rows(0, 1));
  cache.store(BLOCK * 2, rows(BLOCK * 2, 1));
  assert.equal(cache.row(BLOCK), undefined);
  assert.deepEqual(cache.row(0), ["0"]);
  assert.deepEqual(cache.row(BLOCK * 2), [`${BLOCK * 2}`]);
  assert.deepEqual(cache.missing(BLOCK, 1), [BLOCK]);
  assert.equal(cache.blocks.size, 2);
});

test("an answer ends the wait for its block", () => {
  const cache = new RowCache();
  cache.missing(0, 1);
  cache.store(0, rows(0, 1));
  assert.equal(cache.asked.size, 0);
});

test("rows keep their numbers in the file", () => {
  const cache = new RowCache(1);
  assert.equal(cache.number(5), 5, "a row not here is its own number");
  cache.store(0, rows(0, 3), [4, 9, 20]);
  assert.equal(cache.number(0), 4);
  assert.equal(cache.number(2), 20);
  assert.equal(cache.number(3), 3);
  cache.store(0, rows(0, 3));
  assert.equal(cache.number(1), 1, "without numbers, rows are not filtered");
  cache.store(0, rows(0, 1), [7]);
  cache.store(BLOCK, rows(BLOCK, 1), [8]);
  assert.equal(cache.number(0), 0, "dropped with its block");
  assert.equal(cache.number(BLOCK), 8);
});

test("cells that match a search", () => {
  const cache = new RowCache(1);
  assert.equal(cache.found(0, 0), false, "nothing stored");
  cache.store(
    0,
    [
      ["a", "b"],
      ["c", "d"],
    ],
    null,
    [[1], [0]],
  );
  assert.equal(cache.found(0, 1), true);
  assert.equal(cache.found(0, 0), false);
  assert.equal(cache.found(1, 0), true, "the second row of the block");
  assert.equal(cache.found(1, 1), false);
  assert.equal(cache.found(2, 1), false, "beyond the rows");
  cache.store(BLOCK, [["e"]]);
  assert.equal(cache.found(BLOCK, 0), false, "no search");
  assert.equal(cache.matches.has(0), false, "dropped with its block");
});
