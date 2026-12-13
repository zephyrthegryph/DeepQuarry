import { afterEach, describe, expect, it } from 'bun:test';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { cleanup, render, screen } from '@testing-library/react';
import {
  CharacterSetupColumns,
  PRELOAD_TABS,
  pageReady,
} from './CharacterSetup';
import { CanvasBackedImage } from './helper_components';
import type { PrefCategory } from './types';

afterEach(cleanup);

describe('character setup layout', () => {
  it('puts the preview in the side column beside the editor', () => {
    const { container } = render(
      <CharacterSetupColumns
        main={<div data-testid="editor" />}
        side={<div data-testid="preview" />}
      />,
    );
    const row = container.querySelector('.Stack--horizontal');
    expect(row).toBeTruthy();
    const items = Array.from(row?.children ?? []);
    expect(items.length).toBe(2);
    expect(items[0].querySelector('[data-testid="editor"]')).toBeTruthy();
    expect(items[1].querySelector('[data-testid="preview"]')).toBeTruthy();
  });

  it('is exempt from the narrow layout that stacks columns', () => {
    const { container } = render(
      <CharacterSetupColumns main={<div />} side={<div />} />,
    );
    expect(
      container
        .querySelector('.Stack--horizontal')
        ?.classList.contains('keep-columns'),
    ).toBe(true);
    const scss = readFileSync(
      resolve(import.meta.dir, '../../../styles/kit/narrow.scss'),
      'utf8',
    );
    const stacking = scss
      .split('\n')
      .filter(
        (l) => l.includes('.Stack--horizontal') && l.includes('.Section)'),
      );
    expect(stacking.length).toBeGreaterThan(0);
    for (const line of stacking) {
      expect(line).toContain(':not(.keep-columns)');
    }
  });
});

describe('background tabs', () => {
  const page = {
    category: 'loadout',
    groups: [
      {
        group: 'gear',
        items: [{ type: 'editor', key: 'loadout' }],
      },
    ],
  } as unknown as PrefCategory;

  it('preloads the Looks and Loadout tabs', () => {
    expect(PRELOAD_TABS).toEqual(['appearance', 'loadout']);
  });

  it('mounts a page only once its editors have their data', () => {
    expect(pageReady(undefined, {})).toBe(false);
    expect(pageReady(page, {})).toBe(false);
    expect(pageReady(page, { loadout: {} } as never)).toBe(true);
  });
});

describe('missing sprite', () => {
  it('keeps the picker usable and does not cache failed renders', async () => {
    const previous = Object.getOwnPropertyDescriptor(
      globalThis,
      'OffscreenCanvas',
    );
    const observer = Object.getOwnPropertyDescriptor(
      globalThis,
      'IntersectionObserver',
    );
    let attempts = 0;
    try {
      Object.defineProperty(globalThis, 'IntersectionObserver', {
        configurable: true,
        value: undefined,
      });
      Object.defineProperty(globalThis, 'OffscreenCanvas', {
        configurable: true,
        value: class {
          getContext() {
            return {};
          }
        },
      });
      const fail = async () => {
        attempts++;
        throw new Error('missing sprite');
      };
      for (let attempt = 1; attempt <= 2; attempt++) {
        const { unmount } = render(
          <CanvasBackedImage cacheKey="absent" render={fail} />,
        );
        expect(await screen.findByLabelText('Sprite unavailable')).toBeTruthy();
        expect(attempts).toBe(attempt);
        unmount();
      }
    } finally {
      if (previous)
        Object.defineProperty(globalThis, 'OffscreenCanvas', previous);
      else Reflect.deleteProperty(globalThis, 'OffscreenCanvas');
      if (observer)
        Object.defineProperty(globalThis, 'IntersectionObserver', observer);
      else Reflect.deleteProperty(globalThis, 'IntersectionObserver');
    }
  });
});
