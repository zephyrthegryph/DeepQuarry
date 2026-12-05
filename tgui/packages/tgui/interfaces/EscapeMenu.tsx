// The escape menu (code/content/client/escape_menu.dm): what the Escape key opens when the player is not aiming, throwing or in a menu.
// Navigation and the session only: Resume, Game options, Character setup, Hotkeys, Wiki, Admin help, Ghost, OOC Escape, Disconnect. Every game setting is in the Game options
// window (clientOptions.tsx); the server sends the sections and their buttons, so this page only lays them out. Escape here closes it again
// like any window: a focused tgui window keeps the key (hotkeys.ts), so the game's Escape macro never sees it.
import { useBackend } from 'tgui/backend';
import { Window } from 'tgui/layouts';
import { Button, Icon, Stack } from 'tgui-core/components';
import type { EscapeMenuActions, EscapeMenuData } from './generated/EscapeMenu';

type MenuSection = EscapeMenuData['sections'][number];

type ContentProps = {
  sections: MenuSection[];
  onOpen: (id: string) => void;
  onResume: () => void;
  onDisconnect: () => void;
};

/**
 * One menu button: the icon in a slot of fixed width and the label after it, the pair centred in the button and both on the one
 * line, so every row's icon sits at the same offset whatever its glyph's own width and the labels do not wander.
 */
export function MenuButton(props: {
  icon: string;
  label: string;
  color?: string;
  fontSize?: string;
  onClick: () => void;
}) {
  const { icon, label, color, fontSize, onClick } = props;
  return (
    <Button
      fluid
      color={color}
      fontSize={fontSize}
      textAlign="center"
      onClick={onClick}
    >
      <span
        style={{
          display: 'inline-flex',
          alignItems: 'center',
          justifyContent: 'center',
          lineHeight: 1.6,
        }}
      >
        <span
          style={{
            display: 'inline-block',
            width: '1.5em',
            textAlign: 'center',
          }}
        >
          <Icon name={icon} />
        </span>
        <span style={{ marginLeft: '0.4em' }}>{label}</span>
      </span>
    </Button>
  );
}

/** The menu's body: Resume, the server's buttons in their section order as one plain list, then Disconnect. */
export function EscapeMenuContent(props: ContentProps) {
  const { sections, onOpen, onResume, onDisconnect } = props;
  return (
    <Stack vertical>
      <Stack.Item>
        <MenuButton
          icon="play"
          label="Resume"
          fontSize="1.2em"
          onClick={onResume}
        />
      </Stack.Item>
      {sections.flatMap((section) =>
        section.buttons.map((button) => (
          <Stack.Item key={button.id}>
            <MenuButton
              icon={button.icon}
              label={button.label}
              onClick={() => onOpen(button.id)}
            />
          </Stack.Item>
        )),
      )}
      <Stack.Item mt={1}>
        <MenuButton
          icon="power-off"
          label="Disconnect"
          color="bad"
          onClick={onDisconnect}
        />
      </Stack.Item>
    </Stack>
  );
}

export const EscapeMenu = () => {
  const { act, data } = useBackend<EscapeMenuData, EscapeMenuActions>();

  // Escape closes the menu like any window (layouts/Window.tsx EscapeCloses); it opens centred over the map, where the player is looking.
  return (
    <Window hideStatus title="Menu" width={300} height={330} centerOverMap>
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
