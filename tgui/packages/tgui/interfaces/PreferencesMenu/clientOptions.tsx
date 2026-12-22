import type { ReactNode } from 'react';
import {
  type ConsoleSetting,
  useConsoleSetting,
} from 'tgui/layouts/consoleTheme';
import { Button, Slider, Stack } from 'tgui-core/components';
import { run } from 'tgui-panel/statpanel/menu';
import type { OptionEntry } from './gameOptionsLayout';

/** The tools the Game options window opens (the server's PREF_TOOL_* values). */
export type OptionTool = 'volume';

function Row(props: { name: string; children: ReactNode }) {
  return (
    <Stack align="center" py={0.5}>
      <Stack.Item grow basis={0} pr={2}>
        {props.name}
      </Stack.Item>
      <Stack.Item grow basis={0}>
        {props.children}
      </Stack.Item>
    </Stack>
  );
}

function LocalSlider({
  name,
  setting,
}: {
  name: string;
  setting: ConsoleSetting;
}) {
  const [value, save] = useConsoleSetting(setting);
  return (
    <Row name={name}>
      <Slider
        minValue={0}
        maxValue={100}
        step={1}
        stepPixelSize={2}
        value={value ?? 100}
        onChange={(_, next) => save(next)}
        unit="%"
      />
    </Row>
  );
}

/** The entries to list with the preferences: each names its tab and panel like a feature does. */
export function clientOptionEntries(
  openTool: (tool: OptionTool) => void,
): OptionEntry<ReactNode>[] {
  const entry = (
    name: string,
    category: string,
    group: string,
    item: ReactNode,
  ): OptionEntry<ReactNode> => ({ name, category, group, item });
  return [
    entry(
      'CRT intensity',
      'Interface',
      'Display',
      <LocalSlider key="crt" name="CRT intensity" setting="crt-strength" />,
    ),
    entry(
      'Main menu volume',
      'Sound',
      'Music and media',
      <LocalSlider key="menu" name="Main menu volume" setting="menu-volume" />,
    ),
    entry(
      'UI sounds',
      'Sound',
      'Music and media',
      <LocalSlider key="ui" name="UI sounds" setting="ui-volume" />,
    ),
    entry(
      'Fit viewport',
      'Interface',
      'Viewport',
      <Row key="fit-viewport" name="Fit viewport">
        <Button icon="expand" onClick={() => run('fit-viewport')}>
          Fit the map to the window
        </Button>
      </Row>,
    ),
    entry(
      'Volume mixer',
      'Sound',
      'Volume',
      <Row key="volume" name="Volume mixer">
        <Button icon="volume-high" onClick={() => openTool('volume')}>
          Open the volume mixer
        </Button>
      </Row>,
    ),
  ];
}
