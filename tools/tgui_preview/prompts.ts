/**
 * The window-size check for the prompt windows (alerts, text, number, list, key, bitfield, checkbox and colour prompts) and every
 * preset variant of them (`__fixtures__/windows/<Window>.<variant>.json`: short and long messages, two to many buttons, long
 * lists). doc/tgui_preview.md "Prompt size check".
 *
 *   bun tools/tgui_preview/prompts.ts [--reuse] [--jobs N] [--label x]      (build.sh tgui-fit)
 *
 * Renders each in headless Chrome at the size it opens at and fails when one has more than 16 px of empty space under or beside its
 * content (`slack`, `slack-x`), or content cut off (`overfull`, `overfull-x`), or the usual render problems (exceptions, blank,
 * off the edge). A prompt sized to its own content passes whatever the message; a window that opens at one fixed size does not.
 * Also fails when a prompt has fewer than MIN_VARIANTS presets, so the range it is judged over cannot be quietly deleted.
 */
import { spawnSync } from 'node:child_process';
import { readdirSync } from 'node:fs';
import path from 'node:path';

const root = path.resolve(import.meta.dirname, '..', '..');
const fixtures = path.join(
  root,
  'tgui/packages/tgui/interfaces/__fixtures__/windows',
);

/** The prompt windows: every interface opened by a tgui_alert / tgui_input_* call (code/library/ui/tgui_input/). */
export const PROMPT_WINDOWS = [
  'AlertModal',
  'TextInputModal',
  'NumberInputModal',
  'ListInputModal',
  'KeyComboModal',
  'BitfieldInput',
  'CheckboxInput',
  'ColorPickerModal',
];
/** Presets a prompt must keep: short, long, many... (see doc/tgui_preview.md). */
const MIN_VARIANTS = 2;

const names = readdirSync(fixtures);
const missing = PROMPT_WINDOWS.filter(
  (w) =>
    names.filter((n) => n.startsWith(`${w}.`) && n.split('.').length === 3)
      .length < MIN_VARIANTS,
);
if (missing.length) {
  console.error(
    `prompt windows with fewer than ${MIN_VARIANTS} preset variants in ${fixtures}: ${missing.join(', ')}`,
  );
  process.exit(1);
}

const passthrough = process.argv.slice(2);
// A name filter is a substring: `AlertModal` would also match a window that merely contains it, so each is named exactly by its
// fixtures (the renderer takes `Window` and `Window.variant`).
const r = spawnSync(
  'bun',
  [
    path.join(root, 'tools/tgui_preview/render.ts'),
    ...PROMPT_WINDOWS,
    '--widths',
    'std',
    '--fit-fail',
    ...(passthrough.includes('--label') ? [] : ['--label', 'prompts']),
    ...(passthrough.includes('--jobs') ? [] : ['--jobs', '2']),
    ...passthrough,
  ],
  { stdio: 'inherit', cwd: root },
);
process.exit(r.status ?? 1);
