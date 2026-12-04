import { describe, expect, it } from 'bun:test';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

// The Game Options window shows one tab per category; a preference without a feature here, or a feature in a stray
// category, would show as the "ERROR" tab or as a tab of its own.
const CATEGORIES = ['ADMIN', 'ADULT CONTENT', 'GAMEPLAY', 'SOUNDS', 'UI'];

// Game preferences the server keeps for itself: they never reach the window (is_accessible() is false).
const HIDDEN = ['lastchangelog', 'MAP_SPLIT'];

const DM_DIR = join(
  import.meta.dir,
  '../../../../../../../../code/content/client/preferences/types/game',
);

async function loadFeatures() {
  const features: Record<string, { category?: string }> = {};
  for (const file of readdirSync(import.meta.dir)) {
    if (!file.endsWith('.tsx')) continue;
    const mod = await import(join(import.meta.dir, file));
    for (const [id, feature] of Object.entries(mod)) {
      features[id] = feature as { category?: string };
    }
  }
  return features;
}

describe('game preference features', () => {
  it('sit in a known category', async () => {
    const features = await loadFeatures();
    for (const [id, feature] of Object.entries(features)) {
      expect(CATEGORIES, `${id} is in an unknown category`).toContain(
        feature.category as string,
      );
    }
  });

  it('exist for every game preference the server sends', async () => {
    const features = await loadFeatures();
    const missing: string[] = [];
    for (const file of readdirSync(DM_DIR)) {
      if (!file.endsWith('.dm')) continue;
      const source = readFileSync(join(DM_DIR, file), 'utf8');
      for (const block of source.split(/\n(?=\/datum\/preference\/)/)) {
        if (!block.includes('PREFERENCE_CATEGORY_GAME_PREFERENCES')) continue;
        const key = block.match(/savefile_key = "([^"]+)"/)?.[1];
        if (key && !HIDDEN.includes(key) && !(key in features)) {
          missing.push(key);
        }
      }
    }
    expect(missing).toEqual([]);
  });
});
