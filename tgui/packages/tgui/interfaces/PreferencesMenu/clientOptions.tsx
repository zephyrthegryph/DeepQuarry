// The game settings that are not saved preferences but the client's own display state or tools, shown in the Game options window
// beside the preferences: the viewport (icon size, scaling, text mode, fit viewport) and the two tools (keybindings, the volume mixer).
// The escape menu used to hold them; it is now navigation only. The viewport controls run the same client commands as the side
// panel's Menu page (tgui-panel/statpanel/menu.ts), which is where their options come from.
import { type ReactNode, useEffect, useState } from 'react';
import { Button, Stack } from 'tgui-core/components';
import {
  ICON_SIZES,
  iconSizeCommand,
  run,
  textModeCommand,
  ZOOM_MODES,
  zoomModeCommand,
} from 'tgui-panel/statpanel/menu';
import type { OptionEntry } from './gameOptionsLayout';

/** The tools the Game options window opens (the server's PREF_TOOL_* values). */
export type OptionTool = 'volume' | 'keybinds';

/** winget answers by property, or by element.property on some client builds. */
function prop(props: Record<string, any> | undefined, name: string) {
  return `${props?.[name] ?? props?.[`map.${name}`] ?? props?.[`mapwindow.map.${name}`] ?? ''}`;
}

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

/** One row of choices for a map-control property; the window reads the current one when it opens. */
function MapChoice(props: {
  name: string;
  property: string;
  choices: { label: string; value: string }[];
  command: (value: string) => string;
}) {
  const { name, property, choices, command } = props;
  const [current, setCurrent] = useState('');
  useEffect(() => {
    Byond.winget('mapwindow.map', [property]).then((got: Record<string, any>) =>
      setCurrent(prop(got, property)),
    );
  }, [property]);
  return (
    <Row name={name}>
      <Stack wrap>
        {choices.map((choice) => (
          <Stack.Item key={choice.value}>
            <Button
              selected={current === choice.value}
              onClick={() => {
                setCurrent(choice.value);
                run(command(choice.value));
              }}
            >
              {choice.label}
            </Button>
          </Stack.Item>
        ))}
      </Stack>
    </Row>
  );
}

function TextMode() {
  const [on, setOn] = useState(false);
  useEffect(() => {
    Byond.winget('mapwindow.map', ['text-mode']).then(
      (got: Record<string, any>) => setOn(prop(got, 'text-mode') === 'true'),
    );
  }, []);
  return (
    <Row name="Text mode">
      <Button
        selected={on}
        onClick={() => {
          setOn(!on);
          run(textModeCommand(!on));
        }}
      >
        {on ? 'On' : 'Off'}
      </Button>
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
      'Icon size',
      'Interface',
      'Viewport',
      <MapChoice
        key="icon-size"
        name="Icon size"
        property="icon-size"
        choices={ICON_SIZES}
        command={iconSizeCommand}
      />,
    ),
    entry(
      'Scaling',
      'Interface',
      'Viewport',
      <MapChoice
        key="zoom-mode"
        name="Scaling"
        property="zoom-mode"
        choices={ZOOM_MODES}
        command={zoomModeCommand}
      />,
    ),
    entry('Text mode', 'Interface', 'Viewport', <TextMode key="text-mode" />),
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
      'Keybindings',
      'Interface',
      'Controls',
      <Row key="keybinds" name="Keybindings">
        <Button icon="keyboard" onClick={() => openTool('keybinds')}>
          Open the keybinding editor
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
