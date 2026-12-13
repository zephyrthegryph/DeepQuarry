import { expect, test } from 'bun:test';
import {
  blend,
  chartData,
  vector,
  screenDelta,
  predict,
  type Chart,
} from './pilot';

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

test('a forward burn stays up and starboard stays right at arbitrary bearings', () => {
  for (const a of [0, Math.PI / 2, 1.345, -0.7]) {
    const [x, y] = screenDelta(Math.sin(a), Math.cos(a), a);
    expect(x).toBeCloseTo(0);
    expect(y).toBeCloseTo(-1);
    const [right, down] = screenDelta(Math.cos(a), -Math.sin(a), a);
    expect(right).toBeCloseTo(1);
    expect(down).toBeCloseTo(0);
  }
});

test('coasting advances through tile edges and freezes on a blocked or stale sample', () => {
  const c: Chart = {
    center: [7, 1, 2],
    offset: [0.49, 0],
    heading: 0,
    velocity: [2, 0],
    spin: 1,
    blocked: false,
    hull: [],
    marks: [],
    dock: [7, 1, 2],
    width: 119,
    cells: ' '.repeat(119 * 119),
  };
  expect(chartData(JSON.stringify(c))).toEqual(c);
  expect(chartData(JSON.stringify({ ...c, width: 117 }))).toBeNull();
  for (let degrees = 0; degrees < 360; degrees++) {
    for (const x of [-32.5, 32.5])
      for (const y of [-32.5, 32.5]) {
        const [u, v] = screenDelta(x, y, (degrees * Math.PI) / 180);
        expect(Math.max(Math.abs(u), Math.abs(v)) + 12.5).toBeLessThan(
          c.width / 2,
        );
      }
  }
  expect(predict(c, 200).x).toBeCloseTo(7.89);
  expect(predict(c, 200).angle).toBeCloseTo(0.2);
  expect(predict(c, 5000)).toEqual(predict(c, 320));
  expect(predict({ ...c, blocked: true }, 200)).toEqual(predict(c, 0));
});
