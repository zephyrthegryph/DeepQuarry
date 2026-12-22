import { expect, test } from 'bun:test';
import { newestFirst } from './index';

test('opens on the newest archive month and orders each day newest first', () => {
  expect(['2025-12', '2026-04', '2026-02'].sort(newestFirst)).toEqual([
    '2026-04',
    '2026-02',
    '2025-12',
  ]);
  expect(['2026-04-02', '2026-04-30', '2026-04-03'].sort(newestFirst)).toEqual([
    '2026-04-30',
    '2026-04-03',
    '2026-04-02',
  ]);
});
