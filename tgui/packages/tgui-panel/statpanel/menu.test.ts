import { describe, expect, it } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { allCommands, menuSections } from './menu';

const skin = readFileSync(
  join(import.meta.dir, '../../../../interface/skin.dmf'),
  'utf8',
);

const NATIVE_MENU_COMMANDS = ['.screenshot auto', '.screenshot'];

describe('stat panel menu', () => {
  it('the map split has a default and is never restored from a save', () => {
    const split = skin
      .slice(skin.indexOf('elem "mainvsplit"'))
      .split('\n\n')[0];
    expect(split).toContain('splitter = 70');
    expect(split).toContain('saved-params = ""');
    // No BYOND bar between the map and the column (the gap): the pages draw the handle.
    expect(split).toContain('show-splitter = false');
  });

  it('removes the screenshot commands and drops map overrides', () => {
    const reachable = allCommands();
    expect(reachable.some((c) => c.includes('mapwindow.map'))).toBe(false);
    expect(NATIVE_MENU_COMMANDS.filter((c) => reachable.includes(c))).toEqual(
      [],
    );
  });

  it('Ghost and OOC Escape are in the escape menu, not the Status tab', () => {
    const commands = allCommands();
    expect(commands).not.toContain('ghost');
    expect(commands).not.toContain('ooc-escape');
  });

  it('admin help, the wiki, the key list and character setup are in the escape menu, not the side panel', () => {
    const commands = allCommands();
    for (const gone of [
      'request-automated-advice',
      'set-incorporeal-speed',
      'request-help',
      'station-wiki',
      'hotkeys-help',
      'character-setup',
      'game-options',
    ]) {
      expect(commands).not.toContain(gone);
    }
  });

  it('the menu bar and link strip left the skin', () => {
    expect(skin).not.toContain('menu "menu"');
    expect(skin).not.toMatch(/^\s*menu = "/m);
    for (const name of ['wikib', 'forumb', 'discord', 'patreon']) {
      expect(skin).not.toContain(`elem "${name}"`);
    }
  });
});

it('keeps the directory with round commands and only exposes active voting', () => {
  const commands = (active: boolean) =>
    menuSections(active ? ['vote'] : [])[1].items.map((item) => item.command);
  expect(commands(false)).toContain('character-directory');
  expect(commands(false)).not.toContain('vote');
  expect(commands(true)).toContain('vote');
  expect(menuSections([]).every((section) => section.items.length)).toBe(true);
});

it('filters unavailable commands in both sections', () => {
  const shown = (available: string[]) =>
    menuSections(available).flatMap((s) => s.items.map((i) => i.command));
  for (const command of [
    'vote',
    'observe',
    'cancel-camera-view',
    'check-round-info',
    'active-playtime',
  ]) {
    expect(shown([])).not.toContain(command);
    expect(shown([command])).toContain(command);
  }
});
