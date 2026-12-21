// The rows the grid has asked Rust for, kept in aligned blocks so that a
// scroll by a few rows asks for nothing new, and dropped oldest first.

/** Rows per request. */
export const BLOCK = 128;

/** The start of the block holding `row`. */
export function blockOf(row) {
  return row - (row % BLOCK);
}

export class RowCache {
  /** @param {number} maxBlocks how many blocks to keep */
  constructor(maxBlocks = 64) {
    this.maxBlocks = maxBlocks;
    /** @type {Map<number, string[][]>} block start → rows, oldest first */
    this.blocks = new Map();
    /** @type {Map<number, number[]>} block start → the rows' numbers in the file */
    this.numbers = new Map();
    /** @type {Map<number, number[][]>} block start → each row's columns that match a search */
    this.matches = new Map();
    /** @type {Set<number>} blocks asked for and not yet answered */
    this.asked = new Set();
  }

  /**
   * The number in the file (from 0) of the row at `row`: itself, unless a
   * filter leaves rows out and its block came with their numbers.
   */
  number(row) {
    return this.numbers.get(blockOf(row))?.[row % BLOCK] ?? row;
  }

  /** Whether the cell of `row` in `column` holds what is looked for. */
  found(row, column) {
    return this.matches.get(blockOf(row))?.[row % BLOCK]?.includes(column) ?? false;
  }

  /** The cells of `row`, or undefined when it has not arrived. */
  row(row) {
    return this.blocks.get(blockOf(row))?.[row % BLOCK];
  }

  /**
   * The starts of the blocks covering `count` rows from `first` that are
   * neither here nor asked for. They count as asked for from now on.
   */
  missing(first, count) {
    const wanted = [];
    if (count <= 0) {
      return wanted;
    }
    for (let block = blockOf(first); block < first + count; block += BLOCK) {
      if (!this.blocks.has(block) && !this.asked.has(block)) {
        this.asked.add(block);
        wanted.push(block);
      }
    }
    return wanted;
  }

  /**
   * Keeps the rows Rust sent for the block starting at `first`, their
   * numbers in the file when a filter leaves rows out, and the columns of
   * each that match a search (null otherwise).
   */
  store(first, rows, numbers = null, found = null) {
    this.asked.delete(first);
    this.blocks.delete(first);
    this.blocks.set(first, rows);
    this.numbers.set(first, numbers);
    this.matches.set(first, found);
    while (this.blocks.size > this.maxBlocks) {
      const oldest = this.blocks.keys().next().value;
      this.blocks.delete(oldest);
      this.numbers.delete(oldest);
      this.matches.delete(oldest);
    }
  }
}
