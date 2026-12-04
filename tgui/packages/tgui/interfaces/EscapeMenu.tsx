// The escape menu (code/content/client/escape_menu.dm): what the Escape key opens when the player is not aiming, throwing or in a menu.
// Every button opens a window that already exists (Game options, the keybinding editor, the volume mixer, the side panel's display
// controls, the wiki); the server sends the sections and their buttons, so this page only lays them out. Escape here closes it again:
// a focused tgui window keeps the key (hotkeys.ts), so the game's Escape macro never sees it.
import { useEffect } from 'react';
import { useBackend } from 'tgui/backend';
import { Window } from 'tgui/layouts';
import { Box, Button, Section, Stack } from 'tgui-core/components';
import { isEscape } from 'tgui-core/keys';
import type { EscapeMenuActions, EscapeMenuData } from './generated/EscapeMenu';

type MenuSection = EscapeMenuData['sections'][number];

type ContentProps = {
  sections: MenuSection[];
  keys: string[];
  onOpen: (id: string) => void;
  onResume: () => void;
  onDisconnect: () => void;
};

/** The key names a player reads ("ESCAPE" is shown as "Esc"). */
export function keyLabel(keys: string[]): string {
  return keys.map((key) => (key === 'ESCAPE' ? 'Esc' : key)).join(' or ');
}

/** The menu's body: Resume, the server's sections, then Disconnect. */
export function EscapeMenuContent(props: ContentProps) {
  const { sections, keys, onOpen, onResume, onDisconnect } = props;
  return (
    <Stack vertical fill>
      <Stack.Item>
        <Button
          fluid
          icon="play"
          fontSize="1.2em"
          textAlign="center"
          onClick={onResume}
        >
          Resume
        </Button>
        {keys.length > 0 && (
          <Box color="label" textAlign="center" mt={0.5}>
            {keyLabel(keys)} opens and closes this menu (rebind it under
            Keybindings, Client).
          </Box>
        )}
      </Stack.Item>
      <Stack.Item grow>
        {sections.map((section) => (
          <Section key={section.name} title={section.name}>
            <Stack vertical>
              {section.buttons.map((button) => (
                <Stack.Item key={button.id}>
                  <Button
                    fluid
                    icon={button.icon}
                    tooltip={button.tooltip}
                    tooltipPosition="left"
                    onClick={() => onOpen(button.id)}
                  >
                    {button.label}
                  </Button>
                </Stack.Item>
              ))}
            </Stack>
          </Section>
        ))}
      </Stack.Item>
      <Stack.Item>
        <Button
          fluid
          color="bad"
          icon="power-off"
          textAlign="center"
          onClick={onDisconnect}
        >
          Disconnect
        </Button>
      </Stack.Item>
    </Stack>
  );
}

export const EscapeMenu = () => {
  const { act, data } = useBackend<EscapeMenuData, EscapeMenuActions>();

  // Escape closes the menu (Resume).
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (isEscape(event.key)) {
        act('resume');
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  return (
    <Window title="Menu" width={360} height={720}>
      <Window.Content scrollable>
        <EscapeMenuContent
          sections={data.sections ?? []}
          keys={data.keys ?? []}
          onOpen={(id) => act('open', { id })}
          onResume={() => act('resume')}
          onDisconnect={() => act('disconnect')}
        />
      </Window.Content>
    </Window>
  );
};
