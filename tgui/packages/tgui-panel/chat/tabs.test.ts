import { describe, expect, it } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const read = (path: string) =>
  readFileSync(join(import.meta.dir, '..', path), 'utf8');

describe('chat tabs', () => {
  it('keep a press on a tab out of the window drag', () => {
    // tgui-core renders a tab as .Tab.Tabs__Tab; the column's header drag leaves presses on tabs alone (column/Column.tsx NO_DRAG).
    expect(read('column/Column.tsx')).toMatch(/const NO_DRAG = '[^']*\.Tab\b/);
  });

  it('are fixed: no adding, reordering or settings panel', () => {
    const tabs = read('chat/ChatTabs.tsx');
    expect(tabs).not.toContain('onReorder');
    expect(tabs).not.toContain('afterTabs');
    expect(tabs).not.toContain('settings');
    const panel = read('Panel.tsx');
    expect(panel).not.toContain('SettingsPanel');
    expect(panel).not.toContain("icon={settingsVisible ? 'times' : 'cog'}");
  });

  it('share the stat panel tab row', () => {
    expect(read('chat/ChatTabs.tsx')).toContain("from 'tgui/dq'");
    // The stat panel's views are the column's stacked tabs: the same DQ tab strip (column/Column.tsx).
    expect(read('column/Column.tsx')).toContain("from 'tgui/dq'");
    // No second tab row of their own (tgui-core's Tabs.Tab used directly).
    for (const path of [
      'chat/ChatTabs.tsx',
      'column/Column.tsx',
      'statpanel/App.tsx',
      'statpanel/InspectTab.tsx',
      'statpanel/McHealth.tsx',
    ]) {
      expect(read(path)).not.toContain('Tabs.Tab');
      expect(read(path)).not.toMatch(
        /import \{[^}]*\bTabs\b[^}]*\} from 'tgui-core\/components'/,
      );
    }
  });
});
