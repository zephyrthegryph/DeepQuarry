// The character setup's one colour model.
//
//  - The palette is five named slots (Primary ... Extra 2), each its own colour preference.
//  - ColorField: every colour field. Clicking its swatch opens a popup listing the five palette slots (colour and
//    name; choosing one links the field to the slot and it follows it) and a Custom button, a colour picker for a
//    free colour. A palette slot itself (`ownsColor`) skips the list and opens the picker.
//  - ColorStrip: a body part's colour fields and opacity.
//  - Glow: a field given a `glowKey` has a Glow slider in its popup (its emissive level, 0-100: the part is drawn
//    again on the emissive plane at that strength). The levels reach every field through ColorTools.glow.
//  - PaletteSlots: the slots themselves, each editable through its ColorField.
//
// The palette reaches every field through ColorToolsContext, which DQCharacterSetup fills from the cached values.

import {
  createContext,
  type ReactNode,
  useContext,
  useEffect,
  useRef,
  useState,
} from 'react';
import { useBackend } from 'tgui/backend';
import { Label } from 'tgui/components/Label';
import { type HsvaColor, hexToHsva, hsvaToHex } from 'tgui-core/color';
import { Box, Button, Floating, Input } from 'tgui-core/components';
import { Hue, SaturationValue } from '../../ColorPickerModal';
import { SliderBox } from './controls';

export type SlotName =
  | 'primary'
  | 'secondary'
  | 'tertiary'
  | 'extra1'
  | 'extra2';

export const PALETTE_SLOTS: Array<{
  slot: SlotName;
  prefKey: string;
  label: string;
}> = [
  { slot: 'primary', prefKey: 'palette_primary', label: 'Primary (skin)' },
  { slot: 'secondary', prefKey: 'palette_secondary', label: 'Secondary' },
  { slot: 'tertiary', prefKey: 'palette_tertiary', label: 'Tertiary (eyes)' },
  { slot: 'extra1', prefKey: 'palette_extra1', label: 'Extra 1' },
  { slot: 'extra2', prefKey: 'palette_extra2', label: 'Extra 2' },
];

export const isSlotName = (value: unknown): value is SlotName =>
  PALETTE_SLOTS.some((s) => s.slot === value);

/// The slot a stored link names, or null for a colour of its own.
export const slotOf = (value: unknown): SlotName | null =>
  isSlotName(value) ? value : null;

export type ColorTools = {
  /// Each slot's current colour.
  slots: Record<SlotName, string>;
  /// Pref key -> the slot it links to ("" or absent: its own colour).
  links: Record<string, string>;
  /// Colour key -> its glow level (0-100); a colour that is not listed does not glow.
  glow?: Record<string, number>;
};

/// The glow editor's key (/datum/preference_editor/color_glow) and the highest level.
export const GLOW_EDITOR = 'color_glow';
export const GLOW_MAX = 100;

/// The key a palette slot's glow level is kept under (the server's dq_glow_slot_key).
export const glowSlotKey = (slot: SlotName): string => `slot:${slot}`;

/// A colour's glow level from the levels the server sent: whole, 0 to GLOW_MAX, 0 when missing.
export const glowLevel = (
  levels: Record<string, number> | undefined,
  key: string | undefined,
): number => {
  const level = key ? Number(levels?.[key]) : 0;
  return Number.isFinite(level)
    ? Math.min(GLOW_MAX, Math.max(0, Math.round(level)))
    : 0;
};

/// The slots' colours from the preference values.
export const slotColors = (
  values: Record<string, unknown>,
): Record<SlotName, string> => {
  const out = {} as Record<SlotName, string>;
  for (const { slot, prefKey } of PALETTE_SLOTS) {
    out[slot] = normalizeHex(values[prefKey]) ?? '#000000';
  }
  return out;
};

export const ColorToolsContext = createContext<ColorTools>({
  slots: {} as Record<SlotName, string>,
  links: {},
  glow: {},
});

export const useColorTools = () => useContext(ColorToolsContext);

/// The colour prefs that can glow (the server's dq_glow_fields): a colour field outside this set has no Glow slider.
export const GLOW_PREF_KEYS: Record<string, true> = Object.fromEntries(
  [
    'eyes_color',
    'hair_color',
    'facial_color',
    'skin_color',
    'ears_color1',
    'ears_color2',
    'ears_color3',
    'tail_color1',
    'tail_color2',
    'tail_color3',
    'wing_color1',
    'wing_color2',
    'wing_color3',
  ].map((key) => [key, true]),
);

const HEX = /^#[0-9a-f]{6}$/i;
export const normalizeHex = (value: unknown): string | null => {
  const s = String(value ?? '').trim();
  const withHash = s.startsWith('#') ? s : `#${s}`;
  if (HEX.test(withHash)) return withHash.toLowerCase();
  if (/^#[0-9a-f]{3}$/i.test(withHash)) {
    const [, r, g, b] = withHash;
    return `#${r}${r}${g}${g}${b}${b}`.toLowerCase();
  }
  return null;
};

const swatchStyle = (color: string, size = 1.25) => ({
  display: 'inline-block',
  width: `${size}em`,
  height: `${size}em`,
  borderRadius: '0.2em',
  background: color,
  border: '0.0833em solid rgba(255,255,255,0.45)',
  boxShadow: 'inset 0 0 0 0.0833em rgba(0,0,0,0.35)',
  verticalAlign: 'middle',
  flex: '0 0 auto',
});

/// The custom colour, picked in place: saturation and value, hue, and the hex. Apply writes it.
export const InlineColorPicker = ({
  initial,
  onApply,
}: {
  initial: string;
  onApply: (hex: string) => void;
}) => {
  const [hsva, setHsva] = useState<HsvaColor>(() => hexToHsva(initial));
  const [hexText, setHexText] = useState(initial);
  const hex = hsvaToHex(hsva).slice(0, 7).toLowerCase();
  const change = (params: Partial<HsvaColor>) => {
    setHsva((current) => {
      const next = { ...current, ...params };
      setHexText(hsvaToHex(next).slice(0, 7).toLowerCase());
      return next;
    });
  };
  return (
    <Box className="dq-inline-color-picker" mt={0.3}>
      <div className="react-colorful" style={{ width: '100%', height: '9em' }}>
        <SaturationValue hsva={hsva} onChange={change} />
        <Hue
          hue={hsva.h}
          onChange={change}
          className="react-colorful__last-control"
        />
      </div>
      <Box
        mt={0.4}
        style={{ display: 'flex', alignItems: 'center', gap: '0.3em' }}
      >
        <span style={swatchStyle(hex)} />
        <Input
          fluid
          value={hexText}
          onChange={(value) => {
            setHexText(value);
            const parsed = normalizeHex(value);
            if (parsed) setHsva(hexToHsva(parsed));
          }}
        />
        <Button
          icon="check"
          tooltip="Apply"
          aria-label="Apply"
          onClick={() => onApply(hex)}
        />
      </Box>
    </Box>
  );
};

export type PaletteRow = {
  slot: SlotName;
  label: string;
  color: string;
  selected: boolean;
};

/// The popup's palette rows: each slot's name and current colour. A field that can link has its linked slot
/// selected; one that cannot has the slot whose colour it already shows selected.
export const paletteRows = (
  slots: Record<SlotName, string>,
  hex: string,
  linked: SlotName | null,
  canLink: boolean,
): PaletteRow[] =>
  PALETTE_SLOTS.map(({ slot, label }) => {
    const color = normalizeHex(slots[slot]) ?? '#000000';
    return {
      slot,
      label,
      color,
      selected: canLink ? linked === slot : color === hex,
    };
  });

/// Every colour field in the character setup. Its swatch (and `label`, `hex`) opens a popup: the five palette slots
/// with their colours and names, and Custom, a colour picker for a free colour. With `onLink` a slot choice links
/// the field to the slot (it follows the slot, `linked` is highlighted); without it the slot's colour is copied
/// through `onPick`, which also takes the custom colour. `ownsColor` is for a palette slot itself: there is no
/// slot to link to, so the popup is the picker alone.
export const ColorField = ({
  color,
  label,
  onPick,
  onLink,
  linked,
  ownsColor,
  showHex,
  extra,
  glowKey,
}: {
  color: string;
  label?: string;
  onPick: (hex: string) => void;
  onLink?: (slot: SlotName) => void;
  linked?: SlotName | null;
  ownsColor?: boolean;
  showHex?: boolean;
  /// Extra rows for the popup (e.g. a pref's "unset" action).
  extra?: ReactNode;
  /// The key this colour's glow level is kept under: gives the popup a Glow slider.
  glowKey?: string;
}) => {
  const { act } = useBackend();
  const { slots, glow } = useColorTools();
  // A field linked to a palette slot glows at the slot's level; its own level waits for it to be unlinked.
  const glowNow = glowLevel(
    glow,
    linked && glowKey ? glowSlotKey(linked) : glowKey,
  );
  const hex = normalizeHex(color) ?? '#000000';
  const [open, setOpen] = useState(false);
  const [custom, setCustom] = useState(!!ownsColor);
  const setOpenState = (value: boolean) => {
    setOpen(value);
    if (!value) setCustom(!!ownsColor);
  };
  const trigger = useRef<HTMLSpanElement>(null);
  // The swatch toggles the popup and a press anywhere else (or Escape) closes it. `disabled` matters: with `handleOpen`
  // Floating still registers floating-ui's hover handler on the swatch, which closes a popup that was opened without a
  // pointer event as soon as the pointer leaves the swatch, i.e. on the way to the popup. Disabled, it registers no hover.
  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => {
      const target = e.target as Element | null;
      if (
        target?.closest?.('.dq-color-popup') ||
        trigger.current?.contains(target as Node)
      ) {
        return;
      }
      setOpenState(false);
    };
    const onEscape = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpenState(false);
    };
    document.addEventListener('mousedown', away);
    document.addEventListener('keydown', onEscape);
    return () => {
      document.removeEventListener('mousedown', away);
      document.removeEventListener('keydown', onEscape);
    };
  }, [open]);
  const pickedSlot = linked ?? null;
  const rows = paletteRows(slots, hex, pickedSlot, !!onLink);
  return (
    <Floating
      placement="bottom-start"
      handleOpen={open}
      disabled
      onOpenChange={setOpenState}
      contentStyles={{
        zIndex: 60,
        background: 'var(--color-base, #252525)',
        border: '0.0833em solid rgba(255,255,255,0.2)',
        borderRadius: '0.25em',
        boxShadow: '0 0.3em 1em rgba(0,0,0,0.6)',
        padding: '0.4em',
        width: '14em',
      }}
      content={
        <Box
          className="dq-color-popup"
          onKeyDown={(e) => {
            if (e.key === 'Escape') setOpenState(false);
          }}
        >
          {label && (
            <Box bold mb={0.3}>
              {label}
            </Box>
          )}
          {!ownsColor && (
            <Box
              style={{
                display: 'flex',
                flexDirection: 'column',
                gap: '0.1em',
                marginBottom: '0.4em',
              }}
            >
              {rows.map((row) => (
                <Button
                  key={row.slot}
                  fluid
                  className="dq-slot-choice"
                  color="transparent"
                  selected={row.selected}
                  tooltip={onLink ? `Follow ${row.label}` : undefined}
                  onClick={() => {
                    if (onLink) onLink(row.slot);
                    else onPick(row.color);
                    setOpenState(false);
                  }}
                >
                  <span style={swatchStyle(row.color, 1)} /> {row.label}
                </Button>
              ))}
            </Box>
          )}
          {!ownsColor && (
            <Button
              fluid
              className="dq-custom-choice"
              icon="eye-dropper"
              selected={custom || (!!onLink && !pickedSlot)}
              onClick={() => setCustom((v) => !v)}
            >
              Custom
            </Button>
          )}
          {custom && (
            <InlineColorPicker
              initial={hex}
              onApply={(picked) => {
                onPick(picked);
                setOpenState(false);
              }}
            />
          )}
          {glowKey && linked && (
            <Box mt={0.4} className="dq-glow-linked">
              <Label fontSize="0.85em">
                Glow {glowNow}% (from {linked})
              </Label>
            </Box>
          )}
          {glowKey && !linked && (
            <Box
              mt={0.4}
              className="dq-glow-slider"
              style={{ display: 'flex', alignItems: 'center', gap: '0.4em' }}
            >
              <Label fontSize="0.85em" style={{ flex: '0 0 auto' }}>
                Glow
              </Label>
              <Box style={{ flex: 1, minWidth: '6em', fontSize: '1.15em' }}>
                <SliderBox
                  serverValue={glowNow}
                  min={0}
                  max={GLOW_MAX}
                  step={1}
                  onCommit={(level) =>
                    act('dq_editor_action', {
                      editor: GLOW_EDITOR,
                      action: 'set_glow',
                      params: { key: glowKey, level },
                    })
                  }
                />
              </Box>
            </Box>
          )}
          {extra}
        </Box>
      }
    >
      <span
        ref={trigger}
        className="dq-swatch"
        onClick={() => setOpenState(!open)}
        data-link={pickedSlot ?? 'custom'}
        title={
          (label ? `${label}: ${hex}` : hex) +
          (glowNow ? ` (glow ${glowNow}%)` : '')
        }
        style={{
          display: 'inline-flex',
          alignItems: 'center',
          gap: '0.35em',
          cursor: 'pointer',
          padding: '0.1em 0.3em 0.1em 0.1em',
          borderRadius: '0.25em',
          background: 'rgba(255,255,255,0.06)',
        }}
      >
        <span
          style={{
            ...swatchStyle(hex),
            ...(glowNow
              ? { boxShadow: `0 0 ${(glowNow / 40).toFixed(2)}em ${hex}` }
              : {}),
          }}
        />
        {showHex && <span style={{ fontFamily: 'monospace' }}>{hex}</span>}
        {label && !showHex && (
          <span style={{ color: 'rgba(255,255,255,0.9)' }}>{label}</span>
        )}
      </span>
    </Floating>
  );
};

/// A colour preference's field: writes through dq_update_preference. A linkable one (it has an entry in the
/// links) follows a chosen slot; a palette slot (`ownsColor`) is edited with the picker alone.
export const PrefColorField = ({
  prefKey,
  value,
  label,
  showHex,
  extra,
  ownsColor,
}: {
  prefKey: string;
  value: unknown;
  label?: string;
  showHex?: boolean;
  extra?: ReactNode;
  ownsColor?: boolean;
}) => {
  const { act } = useBackend();
  const { links } = useColorTools();
  const write = (v: string) =>
    act('dq_update_preference', { key: prefKey, value: v });
  const linkable = !ownsColor && prefKey in links;
  const link = links[prefKey];
  const ownsSlot = ownsColor
    ? PALETTE_SLOTS.find((s) => s.prefKey === prefKey)?.slot
    : undefined;
  return (
    <ColorField
      color={String(value ?? '#000000')}
      label={label}
      showHex={showHex}
      extra={extra}
      ownsColor={ownsColor}
      onPick={write}
      onLink={linkable ? write : undefined}
      linked={slotOf(link)}
      glowKey={
        ownsSlot
          ? glowSlotKey(ownsSlot)
          : prefKey in GLOW_PREF_KEYS
            ? prefKey
            : undefined
      }
    />
  );
};

export type StripColor = { key: string; label: string };

/// A body part's colour fields and opacity.
export const ColorStrip = ({
  colors,
  alphas,
  values,
  compact,
}: {
  colors: StripColor[];
  /// Opacity sliders that shrink: for table cells.
  compact?: boolean;
  /// Opacity prefs (0-255) shown after the fields.
  alphas?: StripColor[];
  values: Record<string, unknown>;
}) => {
  const { act } = useBackend();
  const { links } = useColorTools();
  return (
    <Box
      style={{
        display: 'flex',
        flexWrap: 'wrap',
        alignItems: 'center',
        gap: '0.35em 0.6em',
      }}
    >
      {colors.map((c) => (
        <SwatchAnchor key={c.key}>
          <ColorField
            color={String(values[c.key] ?? '#000000')}
            label={c.label || undefined}
            linked={slotOf(links[c.key])}
            glowKey={c.key in GLOW_PREF_KEYS ? c.key : undefined}
            onLink={(slot) =>
              act('dq_update_preference', { key: c.key, value: slot })
            }
            onPick={(hex) =>
              act('dq_update_preference', { key: c.key, value: hex })
            }
          />
        </SwatchAnchor>
      ))}
      {(alphas ?? []).map((a) => (
        <SwatchAnchor key={a.key} grow>
          <Box
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: '0.4em',
              minWidth: compact ? '9em' : '14em',
              flex: compact ? '1 1 9em' : '1 1 14em',
            }}
          >
            <Label fontSize="0.85em" style={{ flex: '0 0 auto' }}>
              {a.label}
            </Label>
            <Box style={{ flex: 1, minWidth: '6em', fontSize: '1.15em' }}>
              <SliderBox
                serverValue={Number(values[a.key] ?? 255)}
                min={0}
                max={255}
                step={1}
                onCommit={(v) =>
                  act('dq_update_preference', { key: a.key, value: v })
                }
              />
            </Box>
          </Box>
        </SwatchAnchor>
      ))}
    </Box>
  );
};

/// A palette or channel cell: a flex box, optionally growing to share the row.
const SwatchAnchor = ({
  children,
  grow,
}: {
  children: ReactNode;
  grow?: boolean;
}) => (
  <Box
    style={{
      display: grow ? 'flex' : 'inline-flex',
      flex: grow ? '1 1 12em' : undefined,
    }}
  >
    {children}
  </Box>
);

/// The palette: each slot's name and colour. Clicking a slot's colour opens the picker, and the change is written
/// to that slot's preference at once.
export const PaletteSlots = ({
  values,
}: {
  values: Record<string, unknown>;
}) => (
  <Box style={{ display: 'flex', flexDirection: 'column', gap: '0.2em' }}>
    {PALETTE_SLOTS.map(({ slot, prefKey, label }) => (
      <SwatchAnchor key={slot}>
        <PrefColorField
          prefKey={prefKey}
          value={values[prefKey]}
          label={label}
          showHex
          ownsColor
        />
      </SwatchAnchor>
    ))}
  </Box>
);
