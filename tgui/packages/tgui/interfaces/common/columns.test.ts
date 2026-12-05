import { describe, expect, it } from 'bun:test';
import { COLUMN_ROWS, planColumns, rowsFor, stepAcrossColumns } from './columns';

const base = {
  itemWidth: 200,
  rowHeight: 22,
  chromeW: 64,
  chromeH: 190,
  screenW: 1920,
  screenH: 1080,
};

describe('planColumns', () => {
  it('keeps a short list in one column', () => {
    expect(planColumns({ ...base, count: 2 }).cols).toBe(1);
    expect(planColumns({ ...base, count: COLUMN_ROWS }).cols).toBe(1);
  });
  it('flows a long list into columns that grow the window wider', () => {
    const plan = planColumns({ ...base, count: 60 });
    expect(plan.cols).toBe(4);
    expect(plan.rows).toBe(15);
    expect(plan.width).toBe(4 * 200 + 64);
    expect(plan.scrolls).toBe(false);
  });
  it('never makes the window wider than the screen allows', () => {
    const plan = planColumns({ ...base, count: 2000 });
    expect(plan.width).toBeLessThanOrEqual(1920 * 0.9);
    expect(plan.scrolls).toBe(true);
  });
  it('does not scroll while the columns can hold the list', () => {
    expect(planColumns({ ...base, count: 250 }).scrolls).toBe(false);
  });
  it('caps a long label at the widest column', () => {
    expect(planColumns({ ...base, itemWidth: 900, count: 40 }).colWidth).toBe(
      360,
    );
  });
});

describe('stepAcrossColumns', () => {
  // 10 entries in 3 rows: columns [0 1 2] [3 4 5] [6 7 8] [9].
  it('moves a column right and left in the same row', () => {
    expect(stepAcrossColumns(1, 10, 3, 1)).toBe(4);
    expect(stepAcrossColumns(4, 10, 3, -1)).toBe(1);
  });
  it('wraps to the first column going right from the last', () => {
    expect(stepAcrossColumns(7, 10, 3, 1)).toBe(1);
  });
  it('wraps to the last column going left from the first', () => {
    expect(stepAcrossColumns(0, 10, 3, -1)).toBe(9);
    // The last column holds one entry: row 1 goes to the one above it.
    expect(stepAcrossColumns(1, 10, 3, -1)).toBe(7);
  });
  it('does nothing in a single column', () => {
    expect(stepAcrossColumns(2, 5, 5, 1)).toBe(2);
  });
});

describe('rowsFor', () => {
  it('splits the entries over the columns', () => {
    expect(rowsFor(60, 4)).toBe(15);
    expect(rowsFor(5, 4)).toBe(2);
    expect(rowsFor(0, 4)).toBe(1);
  });
});
