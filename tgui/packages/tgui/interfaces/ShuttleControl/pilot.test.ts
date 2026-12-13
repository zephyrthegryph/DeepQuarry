import { expect, test } from 'bun:test';
import { blend, chartData, vector } from './pilot';

test('helm axes combine, cancel and clear', () => {
  const held = new Set(['KeyW', 'KeyA', 'KeyE']);
  expect(vector(held)).toEqual({ forward: 1, lateral: -1, turn: 1 });
  held.add('KeyS');
  held.add('KeyD');
  held.add('KeyQ');
  expect(vector(held)).toEqual(vector(new Set()));
  held.clear();
  expect(vector(held)).toEqual({ forward: 0, lateral: 0, turn: 0 });
});
test('helm blends fractional positions across tile edges and takes the short turn across north', () => {
  const a = { x: 1.49, y: 4, z: 1, angle: 2 * Math.PI - 0.1 };
  const b = { x: 1.55, y: 5, z: 1, angle: 0.1 };
  expect(blend(a, b, 0.5).x).toBeCloseTo(1.52);
  expect(blend(a, b, 0.5).angle).toBeCloseTo(2 * Math.PI);
  expect(blend({ ...a, z: 2 }, b, 0.1)).toEqual(b);
  expect(chartData(null)).toBeNull();
  expect(chartData('bad')).toBeNull();
});
