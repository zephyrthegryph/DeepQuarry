import { afterEach, describe, expect, it } from 'bun:test';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { cleanup, render } from '@testing-library/react';
import {
  CharacterSetupColumns,
  PRELOAD_TABS,
  pageReady,
} from './CharacterSetup';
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
