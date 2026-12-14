// Bitfield editor — TGUI.
//
// Replaces the legacy /datum/browser/modal/list_picker UI that
// input_bitfield() used to render. Each flag is a toggle row; read-only
// flags appear but their toggle is disabled.

import { useMemo } from 'react';
import { useBackend } from 'tgui/backend';
import { Window } from 'tgui/layouts';
import { Box, Button, Section } from 'tgui-core/components';
import { ColumnGrid } from './common/ColumnGrid';
import { planColumns, screenSize, widestLabel } from './common/columns';
import type {
  BitfieldInputActions,
  BitfieldInputData,
} from './generated/BitfieldInput';

type Data = BitfieldInputData;

/** One flag row with the gap under it, the window around the list (title, save row), and the icon and padding beside a name. */
const ROW_GAP = 4;
const ROW_HEIGHT = 22 + ROW_GAP;
const CHROME_W = 64;
const CHROME_H = 150;
const ITEM_EXTRA = 44;
const SINGLE_COLUMN_WIDTH = 420;

export const BitfieldInput = () => {
  const { data, act } = useBackend<Data, BitfieldInputActions>();
  const { title, flags = [] } = data;
  // A long list of flags flows into columns (common/columns.ts), so the window grows wider rather than scrolling.
  const plan = useMemo(() => {
    const [screenW, screenH] = screenSize();
    return planColumns({
      count: flags.length,
      itemWidth: widestLabel(
        flags.map((flag) => flag.name),
        ITEM_EXTRA,
      ),
      rowHeight: ROW_HEIGHT,
      chromeW: CHROME_W,
      chromeH: CHROME_H,
      screenW,
      screenH,
    });
  }, [flags]);
  return (
    <Window
      fitPerOpen
      width={plan.cols > 1 ? plan.width : SINGLE_COLUMN_WIDTH}
      height={520}
      title={title}
    >
      <Window.Content scrollable={plan.scrolls}>
        <Section title={title}>
          <ColumnGrid
            cols={plan.cols}
            rows={plan.rows}
            colWidth={plan.colWidth}
            rowGap={ROW_GAP}
          >
            {flags.map((flag) => (
              <Button
                fluid
                key={flag.bit}
                selected={!!flag.checked}
                disabled={!flag.editable}
                icon={flag.checked ? 'check-square-o' : 'square-o'}
                onClick={() => act('toggle', { bit: flag.bit })}
              >
                {flag.name}
              </Button>
            ))}
          </ColumnGrid>
        </Section>
        <Section>
          <Box>
            <Button color="good" onClick={() => act('submit')}>
              Save
            </Button>{' '}
            <Button onClick={() => act('cancel')}>Cancel</Button>
          </Box>
        </Section>
      </Window.Content>
    </Window>
  );
};
