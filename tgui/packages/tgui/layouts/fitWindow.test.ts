import { describe, expect, it } from 'bun:test';
import {
  FIT_MIN_HEIGHT,
  FIT_STEP,
  FIT_TOLERANCE,
  fitOverflow,
  fitTarget,
  fitWidthTarget,
  measureMinSize,
  measureNaturalBottom,
  raiseToContent,
  resizeLimit,
} from './fitWindow';

describe('fitOverflow', () => {
  it('is zero when the content fits', () => {
    expect(fitOverflow(120, 168)).toBe(0);
    expect(fitOverflow(168, 168)).toBe(0);
  });
  it('ignores sub-pixel noise', () => {
    expect(fitOverflow(168 + FIT_TOLERANCE, 168)).toBe(0);
  });
  it('reports the clipped height rounded up', () => {
    expect(fitOverflow(230.2, 168)).toBe(63);
  });
});

describe('measureNaturalBottom', () => {
  // A root whose height follows the window unless released to auto, like
  // .Window__contentPadding with a fill Section inside.
  function fillRoot(windowHeight: number, naturalHeight: number) {
    const root = document.createElement('div');
    Object.assign(root.style, { height: '100px', marginBottom: '8px' });
    root.getBoundingClientRect = () => {
      const height =
        root.style.height === 'auto' ? naturalHeight : windowHeight;
      return {
        top: 40,
        bottom: 40 + height,
        height,
        width: 100,
        left: 0,
        right: 100,
      } as DOMRect;
    };
    document.body.appendChild(root);
    return root;
  }

  it('reads the natural height plus the bottom margin', () => {
    const root = fillRoot(168, 130);
    expect(measureNaturalBottom(root)).toBe(40 + 130 + 8);
    root.remove();
  });
  it('is independent of the window height, so growing cannot loop', () => {
    const results = [168, 240, 408, 900].map((h) => {
      const root = fillRoot(h, 130);
      const bottom = measureNaturalBottom(root);
      root.remove();
      return bottom;
    });
    expect(new Set(results).size).toBe(1);
  });
  it('settles after one grow: the fit it asks for satisfies itself', () => {
    const root = fillRoot(168, 300);
    let inner = 168;
    for (let i = 0; i < 5; i++) {
      inner += fitOverflow(measureNaturalBottom(root), inner);
    }
    expect(inner).toBe(40 + 300 + 8);
    expect(fitOverflow(measureNaturalBottom(root), inner)).toBe(0);
    root.remove();
  });
  it('restores the inline styles it touched', () => {
    const root = fillRoot(168, 130);
    const list = document.createElement('div');
    list.style.overflowY = 'auto';
    root.appendChild(list);
    measureNaturalBottom(root);
    expect(root.style.height).toBe('100px');
    expect(list.style.maxHeight).toBe('');
    root.remove();
  });
});

describe('fitTarget (auto-fit)', () => {
  it('shrinks a window to its content', () => {
    expect(fitTarget(300, 670, { max: 972 })).toBe(-370);
  });
  it('grows a window to its content, up to the screen limit', () => {
    expect(fitTarget(800, 600, { max: 972 })).toBe(200);
    expect(fitTarget(5000, 600, { max: 972 })).toBe(372);
  });
  it('never goes below the minimum height', () => {
    expect(fitTarget(40, 400, { max: 972 })).toBe(FIT_MIN_HEIGHT - 400);
    expect(fitTarget(40, 400, { min: 200, max: 972 })).toBe(-200);
  });
  it('ignores a change smaller than one step (layout noise)', () => {
    expect(fitTarget(400 + FIT_STEP - 1, 400, { max: 972 })).toBe(0);
  });
});

describe('fitWidthTarget (auto-fit width)', () => {
  it('shrinks to the unwrapped content width, never past the declared width', () => {
    expect(fitWidthTarget({ max: 300, min: 120 }, 450, 1728)).toBe(300);
    expect(fitWidthTarget({ max: 900, min: 120 }, 450, 1728)).toBe(450);
  });
  it('keeps a sane minimum', () => {
    expect(fitWidthTarget({ max: 90, min: 60 }, 450, 1728)).toBe(240);
    expect(fitWidthTarget({ max: 90, min: 60 }, 200, 1728)).toBe(200);
  });
  it('grows past the declared width only when the wrapped content does not fit, up to the screen', () => {
    expect(fitWidthTarget({ max: 1400, min: 700 }, 450, 1728)).toBe(700);
    expect(fitWidthTarget({ max: 4000, min: 3000 }, 450, 1728)).toBe(1728);
  });
});

describe('resizeLimit', () => {
  it('holds a drag to the content minimum', () => {
    expect(resizeLimit(300, 500, 150, 1800)).toBe(300);
  });
  it('never goes under the floor or over the screen', () => {
    expect(resizeLimit(40, 500, 150, 1800)).toBe(150);
    expect(resizeLimit(null, 500, 150, 1800)).toBe(150);
    expect(resizeLimit(5000, 9000, 150, 1800)).toBe(1800);
  });
  it('does not push a window already under its minimum up when the drag starts', () => {
    expect(resizeLimit(300, 260, 150, 1800)).toBe(260);
    expect(resizeLimit(300, 100, 150, 1800)).toBe(150);
  });
});

describe('raiseToContent', () => {
  it('leaves a size that holds the content', () => {
    expect(
      raiseToContent([400, 300], { width: 200, height: 100 }, [1800, 900]),
    ).toEqual([400, 300]);
  });
  it('raises each side that is under the content, up to the screen', () => {
    expect(
      raiseToContent([200, 80], { width: 320, height: 150 }, [1800, 900]),
    ).toEqual([320, 150]);
    expect(
      raiseToContent([200, 80], { width: 4000, height: 2000 }, [1800, 900]),
    ).toEqual([1800, 900]);
  });
  it('keeps the size when the content cannot be measured', () => {
    expect(raiseToContent([200, 80], null, [1800, 900])).toEqual([200, 80]);
  });
});

describe('measureMinSize', () => {
  it('is null for a window with nothing to measure', () => {
    expect(measureMinSize(document.createElement('div'))).toBeNull();
  });
});
