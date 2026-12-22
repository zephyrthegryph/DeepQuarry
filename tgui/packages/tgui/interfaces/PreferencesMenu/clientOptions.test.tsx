// The viewport controls and the two tools sit in the Game options window's tabs (they left the escape menu).
import { describe, expect, it } from 'bun:test';
import { clientOptionEntries } from './clientOptions';
import { arrangeOptions } from './gameOptionsLayout';

describe('clientOptionEntries', () => {
  const opened: string[] = [];
  const entries = clientOptionEntries((tool) => opened.push(tool));
  const tabs = arrangeOptions(entries);
  const where = (name: string) => {
    for (const tab of tabs) {
      for (const group of tab.groups) {
        if (
          entries.some(
            (e) =>
              e.name === name &&
              e.category === tab.category &&
              e.group === group.group,
          )
        ) {
          return `${tab.category}/${group.group}`;
        }
      }
    }
    return null;
  };

  it('puts the viewport settings on Interface and the mixer on Sound; keybindings are not here', () => {
    expect(where('Icon size')).toBeNull();
    expect(where('Scaling')).toBeNull();
    expect(where('Text mode')).toBeNull();
    expect(where('Fit viewport')).toBe('Interface/Viewport');
    expect(where('Keybindings')).toBeNull();
    expect(where('CRT intensity')).toBe('Interface/Display');
    expect(where('Main menu volume')).toBe('Sound/Music and media');
    expect(where('UI sounds')).toBe('Sound/Music and media');
    expect(where('Volume mixer')).toBe('Sound/Volume');
  });

  it('is found by the search box', () => {
    const found = arrangeOptions(entries, 'viewport');
    expect(found.flatMap((t) => t.groups.flatMap((g) => g.items)).length).toBe(
      1,
    );
  });
});
