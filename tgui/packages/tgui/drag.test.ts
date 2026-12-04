import { describe, expect, it } from 'bun:test';
import {
  dropNeedsCheck,
  hintWanted,
  overlapsColumn,
  pointInColumn,
  resizeStartHandler,
  setWindowKey,
  usableStoredGeometry,
  windowUserSized,
} from './drag';

const column = { x: 1600, y: 0, w: 320, h: 900 };

describe('overlapsColumn', () => {
  it('docks a small window that is inside the column', () => {
    expect(overlapsColumn(column, { x: 1620, y: 100, w: 250, h: 300 })).toBe(
      true,
    );
  });

  it('does not dock a small window only half over the column', () => {
    expect(overlapsColumn(column, { x: 1475, y: 100, w: 250, h: 300 })).toBe(
      false,
    );
  });

  it('does not dock a big window whose edge just entered the column', () => {
    expect(overlapsColumn(column, { x: 1000, y: 50, w: 700, h: 700 })).toBe(
      false,
    );
    expect(overlapsColumn(column, { x: 1000, y: 50, w: 1000, h: 700 })).toBe(
      false,
    );
  });

  it('docks a window once 60% of its width is over the column', () => {
    expect(overlapsColumn(column, { x: 1500, y: 50, w: 400, h: 700 })).toBe(
      true,
    );
  });

  it('never docks a window clear of the column', () => {
    expect(overlapsColumn(column, { x: 100, y: 100, w: 300, h: 300 })).toBe(
      false,
    );
    expect(overlapsColumn(column, { x: 1700, y: 950, w: 200, h: 200 })).toBe(
      false,
    );
  });
});

describe('dropNeedsCheck', () => {
  it('asks the server only for a window mostly over the column', () => {
    expect(dropNeedsCheck(column, { x: 1620, y: 100, w: 250, h: 300 })).toBe(
      true,
    );
    expect(dropNeedsCheck(column, { x: 800, y: 100, w: 250, h: 300 })).toBe(
      false,
    );
  });

  it('leaves it to the page when the column cannot be measured', () => {
    expect(dropNeedsCheck(null, { x: 800, y: 100, w: 250, h: 300 })).toBe(true);
  });
});

describe('drop hint', () => {
  it('shows only while the overlap rule holds', () => {
    expect(hintWanted(column, { x: 1620, y: 100, w: 250, h: 300 })).toBe(true);
    expect(hintWanted(column, { x: 1000, y: 50, w: 700, h: 700 })).toBe(false);
    expect(hintWanted(null, { x: 1620, y: 100, w: 250, h: 300 })).toBe(false);
  });

  it('sends the same point the drop does', () => {
    expect(pointInColumn(column, [1500.4, 950])).toEqual({ x: 1600, y: 900 });
    expect(pointInColumn(column, [1700, 400])).toEqual({ x: 1700, y: 400 });
  });
});

describe('what the player sized', () => {
  it('belongs to one window: the next interface in a pooled page starts unsized', () => {
    const saved = { winset: Byond.winset, winget: Byond.winget };
    Byond.winset = (() => undefined) as any;
    Byond.winget = (async () => ({})) as any;
    try {
      setWindowKey('Apc-main');
      resizeStartHandler(
        1,
        1,
      )({
        screenX: 10,
        screenY: 10,
        target: document.body,
        preventDefault: () => undefined,
      } as any);
      expect(windowUserSized()).toBe(true);
      // The same window opened again keeps it; another one does not inherit it.
      setWindowKey('Apc-main');
      expect(windowUserSized()).toBe(true);
      setWindowKey('Cargo-main');
      expect(windowUserSized()).toBe(false);
    } finally {
      document.dispatchEvent(new MouseEvent('mouseup'));
      Byond.winset = saved.winset;
      Byond.winget = saved.winget;
    }
  });
});

describe('usableStoredGeometry', () => {
  const saved = {
    pos: [100, 80] as [number, number],
    size: [500, 700] as [number, number],
  };

  it('keeps the size only of a window the player sized', () => {
    expect(usableStoredGeometry({ ...saved, sized: true }, 1)?.size).toEqual([
      500, 700,
    ]);
    // An automatic fit's size (measured before the content arrived, at another scale) never comes back; the place does.
    const unsized = usableStoredGeometry({ ...saved, sized: false }, 1);
    expect(unsized?.size).toBeUndefined();
    expect(unsized?.pos).toEqual([100, 80]);
    expect(usableStoredGeometry(saved, 1)?.size).toBeUndefined();
  });

  it('discards a size under the window floor', () => {
    const tiny = usableStoredGeometry(
      { pos: [0, 0], size: [150, 40], sized: true },
      1,
    );
    expect(tiny?.size).toBeUndefined();
    expect(tiny?.sized).toBe(false);
    // The floor is in CSS px: the same window at twice the density needs twice the physical px.
    expect(
      usableStoredGeometry({ pos: [0, 0], size: [300, 200], sized: true }, 2)
        ?.size,
    ).toBeUndefined();
    expect(
      usableStoredGeometry({ pos: [0, 0], size: [400, 240], sized: true }, 2)
        ?.size,
    ).toEqual([400, 240]);
  });

  it('discards what was saved at another pixel density', () => {
    expect(
      usableStoredGeometry({ ...saved, sized: true, dpr: 1.5 }, 1),
    ).toBeNull();
    expect(
      usableStoredGeometry({ ...saved, sized: true, dpr: 1 }, 1)?.size,
    ).toEqual([500, 700]);
  });

  it('discards garbage', () => {
    expect(usableStoredGeometry(null, 1)).toBeNull();
    expect(usableStoredGeometry({} as any, 1)).toBeNull();
    expect(
      usableStoredGeometry({ pos: [Number.NaN, 0], size: [500, 500] }, 1),
    ).toBeNull();
  });
});
