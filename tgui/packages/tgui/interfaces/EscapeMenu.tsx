// The escape menu (code/content/client/escape_menu.dm): what the Escape key opens when the player is not aiming, throwing or in a menu.
// Navigation and the session only: Resume, Game options, Character setup, Hotkeys, Wiki, Admin help, Ghost, OOC Escape, Disconnect. Every game setting is in the Game options
// window (clientOptions.tsx); the server sends the sections and their buttons, so this page only lays them out. Escape here closes it again
// like any window: a focused tgui window keeps the key (hotkeys.ts), so the game's Escape macro never sees it.
import { useBackend } from 'tgui/backend';
import { Window } from 'tgui/layouts';
import { Button, Stack } from 'tgui-core/components';
import type { EscapeMenuActions, EscapeMenuData } from './generated/EscapeMenu';

type MenuSection = EscapeMenuData['sections'][number];

type ContentProps = {
  sections: MenuSection[];
  onOpen: (id: string) => void;
  onResume: () => void;
  onDisconnect: () => void;
};

/** The menu's body: Resume, the server's buttons in their section order as one plain list, then Disconnect. */
export function EscapeMenuContent(props: ContentProps) {
  const { sections, onOpen, onResume, onDisconnect } = props;
  return (
    <Stack vertical>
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
      </Stack.Item>
      {sections.flatMap((section) =>
        section.buttons.map((button) => (
          <Stack.Item key={button.id}>
            <Button fluid icon={button.icon} onClick={() => onOpen(button.id)}>
              {button.label}
            </Button>
          </Stack.Item>
        )),
      )}
      <Stack.Item mt={1}>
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

  // Escape closes the menu like any window (layouts/Window.tsx EscapeCloses); it opens centred over the map, where the player is looking.
  return (
    <Window title="Menu" width={300} height={330} centerOverMap>
      <Window.Content scrollable>
        <EscapeMenuContent
          sections={data.sections ?? []}
          onOpen={(id) => act('open', { id })}
          onResume={() => act('resume')}
          onDisconnect={() => act('disconnect')}
        />
      </Window.Content>
    </Window>
  );
};
