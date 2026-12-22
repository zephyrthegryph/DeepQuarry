import { useMemo, useState } from 'react';
import { useBackend } from 'tgui/backend';
import { Window } from 'tgui/layouts';
import {
  Button,
  Icon,
  Input,
  NoticeBox,
  Section,
  Stack,
  Tooltip,
} from 'tgui-core/components';
import { isEscape, KEY } from 'tgui-core/keys';
import { createSearch, decodeHtmlEntities } from 'tgui-core/string';
import { ColumnGrid } from './common/ColumnGrid';
import {
  planColumns,
  rowsFor,
  screenSize,
  widestLabel,
} from './common/columns';
import { InputButtons } from './common/InputButtons';
import { Loader } from './common/Loader';
import type {
  CheckboxInputActions,
  CheckboxInputData,
} from './generated/CheckboxInput';

type Data = CheckboxInputData;

/** One checkbox row, the window around the list (notice, search field, buttons), and the checkbox and padding beside a label. */
const ROW_HEIGHT = 20;
const CHROME_W = 64;
const CHROME_H = 230;
const ITEM_EXTRA = 44;
const SINGLE_COLUMN_WIDTH = 425;

/** Renders a list of checkboxes per items for input. */
export const CheckboxInput = (props) => {
  const { act, data } = useBackend<Data, CheckboxInputActions>();
  const {
    items = [],
    min_checked,
    max_checked,
    message,
    timeout,
    title,
  } = data;

  const [selections, setSelections] = useState<string[]>([]);

  const [searchQuery, setSearchQuery] = useState('');
  const search = createSearch<string>(searchQuery, (item) => item);
  const toDisplay = items.filter(search);
  // A long list flows into columns (common/columns.ts); the column count follows the whole list, the rows what is shown.
  const plan = useMemo(() => {
    const [screenW, screenH] = screenSize();
    return planColumns({
      count: items.length,
      itemWidth: widestLabel(items, ITEM_EXTRA),
      rowHeight: ROW_HEIGHT,
      chromeW: CHROME_W,
      chromeH: CHROME_H,
      screenW,
      screenH,
    });
  }, [items]);

  const selectItem = (name: string) => {
    const newSelections = selections.includes(name)
      ? selections.filter((item) => item !== name)
      : [...selections, name];

    setSelections(newSelections);
  };

  function handleKeyDown(event: React.KeyboardEvent<HTMLDivElement>) {
    if (event.key === KEY.Enter) {
      act('submit', { entry: selections });
    }
    if (isEscape(event.key)) {
      act('cancel');
    }
  }

  return (
    <Window
      fitPerOpen
      hideStatus
      focusInput
      title={title}
      width={plan.cols > 1 ? plan.width : SINGLE_COLUMN_WIDTH}
      height={300}
    >
      {!!timeout && <Loader value={timeout} />}
      <Window.Content onKeyDown={handleKeyDown}>
        <Stack fill vertical g={0}>
          <Stack.Item>
            <NoticeBox info textAlign="center">
              {decodeHtmlEntities(message)}{' '}
              {min_checked > 0 && ` (Min: ${min_checked})`}
              {max_checked < 50 && ` (Max: ${max_checked})`}
            </NoticeBox>
          </Stack.Item>
          <Stack.Item grow>
            <Section fill scrollable={plan.scrolls}>
              <ColumnGrid
                cols={plan.cols}
                rows={rowsFor(toDisplay.length, plan.cols)}
                colWidth={plan.colWidth}
              >
                {toDisplay.map((item, index) => (
                  <Button.Checkbox
                    checked={selections.includes(item)}
                    className="candystripe"
                    disabled={
                      selections.length >= max_checked &&
                      !selections.includes(item)
                    }
                    fluid
                    key={index}
                    onClick={() => selectItem(item)}
                  >
                    {item}
                  </Button.Checkbox>
                ))}
              </ColumnGrid>
            </Section>
          </Stack.Item>
          <Stack m={1}>
            <Stack.Item>
              <Tooltip content="Search" position="bottom">
                <Icon name="search" mt={0.5} />
              </Tooltip>
            </Stack.Item>
            <Stack.Item grow>
              <Input fluid value={searchQuery} onChange={setSearchQuery} />
            </Stack.Item>
          </Stack>
          <Stack.Item>
            <Section>
              <InputButtons input={selections} />
            </Section>
          </Stack.Item>
        </Stack>
      </Window.Content>
    </Window>
  );
};
