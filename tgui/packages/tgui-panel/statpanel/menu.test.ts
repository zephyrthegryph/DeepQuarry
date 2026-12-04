import { describe, expect, it } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { allCommands, HELP_ITEMS } from './menu';

const skin = readFileSync(
  join(import.meta.dir, '../../../../interface/skin.dmf'),
  'utf8',
);

/** What the native menu bar did, before it left skin.dmf, less what moved elsewhere (reconnect, ping, quit: the chat box and the window). */
const NATIVE_MENU_COMMANDS = [
  '.screenshot auto',
  '.screenshot',
  '.winset "mapwindow.map.icon-size=0"',
  '.winset "mapwindow.map.icon-size=128"',
  '.winset "mapwindow.map.icon-size=96"',
  '.winset "mapwindow.map.icon-size=64"',
  '.winset "mapwindow.map.icon-size=48"',
  '.winset "mapwindow.map.icon-size=32"',
  '.winset "mapwindow.map.zoom-mode=distort"',
  '.winset "mapwindow.map.zoom-mode=normal"',
  '.winset "mapwindow.map.zoom-mode=blur"',
];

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

  it('reaches every command of the old native menu bar', () => {
    const reachable = allCommands();
    expect(NATIVE_MENU_COMMANDS.filter((c) => !reachable.includes(c))).toEqual(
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
      'request-help',
      'station-wiki',
      'hotkeys-help',
      'character-setup',
      'game-options',
    ]) {
      expect(commands).not.toContain(gone);
      expect(HELP_ITEMS.map((item) => item.command)).not.toContain(gone);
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
