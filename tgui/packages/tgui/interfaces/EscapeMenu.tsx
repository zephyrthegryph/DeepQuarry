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
 * One menu button, every one the full width of the column: the icon in a slot of fixed width with the glyph centred in it, then the label
 * from the slot's edge, left-aligned, so every label starts at the same x. Icon and label are one flex row (EscapeMenu.scss), so they
 * share a centre line; the button's own icon prop is not used, as it sits inline at the glyph's own width.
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
      className="EscapeMenu__button"
      color={color}
      fontSize={fontSize}
      textAlign="left"
      onClick={onClick}
    >
      <span className="EscapeMenu__icon">
        <Icon name={icon} />
      </span>
      <span className="EscapeMenu__label">{label}</span>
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
