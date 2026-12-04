import { describe, expect, it } from 'bun:test';
import { readdirSync } from 'node:fs';
import { join } from 'node:path';
import { arrangeOptions, GROUP_ORDER, TAB_ORDER } from './gameOptionsLayout';

const entry = (name: string, category: string, group: string) => ({
  name,
  category,
  group,
  item: name,
});

describe('arrangeOptions', () => {
  const entries = [
    entry('Adminhelp Sound', 'Admin', 'Alerts'),
    entry('Jukebox Volume', 'Sound', 'Music and media'),
    entry('UI Style', 'Interface', 'Display'),
    entry('Screentips', 'Interface', 'Windows'),
    entry('FPS', 'Interface', 'Display'),
    entry('Mentorhelp Pings', 'Sound', 'Alerts'),
  ];

  it('orders the tabs and panels, and the settings in a panel by name', () => {
    const tabs = arrangeOptions(entries);
    expect(tabs.map((t) => t.category)).toEqual([
      'Interface',
      'Sound',
      'Admin',
    ]);
    expect(tabs[0].groups).toEqual([
      { group: 'Display', items: ['FPS', 'UI Style'] },
      { group: 'Windows', items: ['Screentips'] },
    ]);
    expect(tabs[1].groups.map((g) => g.group)).toEqual([
      'Music and media',
      'Alerts',
    ]);
  });

  it('keeps only what a search matches, dropping empty panels and tabs', () => {
    const tabs = arrangeOptions(entries, 'vol');
    expect(tabs).toEqual([
      {
        category: 'Sound',
        groups: [{ group: 'Music and media', items: ['Jukebox Volume'] }],
      },
    ]);
    expect(arrangeOptions(entries, 'zzz')).toEqual([]);
  });

  it('puts an unlisted tab or panel after the listed ones', () => {
    const tabs = arrangeOptions([
      entry('A', 'Zebra', 'Zed'),
      entry('B', 'Interface', 'Other'),
      entry('C', 'Interface', 'Display'),
    ]);
    expect(tabs.map((t) => t.category)).toEqual(['Interface', 'Zebra']);
    expect(tabs[0].groups.map((g) => g.group)).toEqual(['Display', 'Other']);
  });
});

describe('game preference features', () => {
  it('each name a listed tab and panel, so none falls to a tab or panel of its own', async () => {
    const dir = join(import.meta.dir, 'preferences/features/game_preferences');
    for (const file of readdirSync(dir)) {
      if (!file.endsWith('.tsx')) continue;
      const mod = await import(join(dir, file));
      for (const [id, feature] of Object.entries<any>(mod)) {
        expect(TAB_ORDER, `${id} tab`).toContain(feature.category);
        expect(GROUP_ORDER, `${id} panel`).toContain(feature.group);
      }
    }
  });
});
