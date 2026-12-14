import { describe, expect, it, spyOn } from 'bun:test';
import { storage } from 'common/storage';
import {
  pointInColumn,
  pointerOnSeam,
  prepareWindowGeometry,
  fitWorkArea,
  recallWindowGeometry,
  resizeStartHandler,
  setWindowKey,
  usableStoredGeometry,
  windowUserSized,
} from './drag';

const column = { x: 1600, y: 0, w: 320, h: 900 };

describe('pointerOnSeam', () => {
  it('docks a drop right on the seam', () => {
    expect(pointerOnSeam(column, [1600, 400], 1)).toBe(true);
    expect(pointerOnSeam(column, [1593, 400], 1)).toBe(true);
    expect(pointerOnSeam(column, [1607, 400], 1)).toBe(true);
  });

  it('does not dock a drop near but not on the seam', () => {
    expect(pointerOnSeam(column, [1560, 400], 1)).toBe(false);
    expect(pointerOnSeam(column, [1620, 400], 1)).toBe(false);
    expect(pointerOnSeam(column, [1750, 400], 1)).toBe(false);
  });

  it('scales the zone with the UI scale', () => {
    expect(pointerOnSeam(column, [1612, 400], 2)).toBe(true);
    expect(pointerOnSeam(column, [1612, 400], 1)).toBe(false);
  });

  it('needs the pointer level with the column', () => {
    expect(pointerOnSeam(column, [1600, 950], 1)).toBe(false);
    expect(pointerOnSeam(column, [1600, -5], 1)).toBe(false);
  });

  it('never docks when the column cannot be measured', () => {
    expect(pointerOnSeam(null, [1600, 400], 1)).toBe(false);
  });
});

describe('drop point', () => {
  it('sends the same point the drop does', () => {
    expect(pointInColumn(column, [1500.4, 950])).toEqual({ x: 1600, y: 900 });
    expect(pointInColumn(column, [1700, 400])).toEqual({ x: 1700, y: 400 });
  });
});

describe('what the player sized', () => {
  it('refits a short prompt at the position of a previously enlarged prompt', async () => {
    const key = 'AlertModal-saved-test';
    const read = spyOn(storage, 'get').mockResolvedValue({
      pos: [150, 100],
      size: [900, 650],
      sized: true,
    });
    const winget = Byond.winget;
    Byond.winget = (async () => ({
      x: window.screenLeft * window.devicePixelRatio,
      y: window.screenTop * window.devicePixelRatio,
    })) as any;
    try {
      setWindowKey(key, 7);
      const next = await recallWindowGeometry({ size: [320, 140] });
      expect(next.size).toEqual([320, 140]);
      expect(next.pos).toEqual([150, 100]);
      expect(windowUserSized()).toBe(false);
      setWindowKey(key);
      expect(windowUserSized()).toBe(true);
    } finally {
      read.mockRestore();
      Byond.winget = winget;
      setWindowKey('after-prompt');
    }
  });

  it('respects a resize during a prompt but releases it on the next generation', () => {
    const winset = Byond.winset;
    Byond.winset = (() => undefined) as any;
    try {
      setWindowKey('TextInputModal-main', 1);
      resizeStartHandler(1, 1)({
        screenX: 10,
        screenY: 10,
        target: document.body,
        preventDefault: () => undefined,
      } as any);
      document.dispatchEvent(new MouseEvent('mouseup', { screenX: 70, screenY: 70 }));
      setWindowKey('TextInputModal-main', 1);
      expect(windowUserSized()).toBe(true);
      setWindowKey('TextInputModal-main', 2);
      expect(windowUserSized()).toBe(false);
    } finally {
      Byond.winset = winset;
      setWindowKey('after-drag');
    }
  });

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

describe('opening without saved geometry', () => {
  it('continues with defaults on a failed read', async () => {
    const read = spyOn(storage, 'get').mockRejectedValue(new Error('offline'));
    try {
      expect(await prepareWindowGeometry('failed-read')).toBeNull();
    } finally {
      read.mockRestore();
    }
  });

  it('bounds a pending read and shares it across the route and layout', async () => {
    const read = spyOn(storage, 'get').mockReturnValue(new Promise(() => {}));
    try {
      const query = prepareWindowGeometry('slow-read');
      expect(prepareWindowGeometry('slow-read')).toBe(query);
      expect(await query).toBeNull();
      expect(read).toHaveBeenCalledTimes(1);
    } finally {
      read.mockRestore();
    }
  }, 300);
});

describe('work area', () => {
  it('fits a saved frame after removing a larger monitor', () => {
    const frame = fitWorkArea([2500, -80], [2000, 1200], [0, 40], [1280, 680]);
    expect(frame.pos).toEqual([0, 40]);
    expect(frame.size).toEqual([1280, 680]);
  });

  it('keeps a growing prompt inside the left monitor', () => {
    const frame = fitWorkArea([-200, 800], [400, 300], [-1440, 0], [1440, 900]);
    expect(frame.pos).toEqual([-400, 600]);
  });
});
