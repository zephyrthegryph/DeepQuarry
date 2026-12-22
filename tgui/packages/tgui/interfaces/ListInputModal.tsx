import { useMemo, useState } from 'react';
import { useBackend } from 'tgui/backend';
import { Window } from 'tgui/layouts';
import { Autofocus, Button, Input, Section, Stack } from 'tgui-core/components';
import { isAlphabetic, isNumeric, KEY } from 'tgui-core/keys';

import { ColumnGrid } from './common/ColumnGrid';
import {
  planColumns,
  rowsFor,
  screenSize,
  stepAcrossColumns,
  widestLabel,
} from './common/columns';
import { InputButtons } from './common/InputButtons';
import { Loader } from './common/Loader';
import type {
  ListInputModalActions,
  ListInputModalData,
} from './generated/ListInputModal';

type ListInputData = ListInputModalData;

/** One row of the list: a transparent button, 22 px tall. The window around the list: its frame, message, search field and buttons. */
const ROW_HEIGHT = 22;
const CHROME_W = 64;
const CHROME_H = 190;
/** A button's own padding on both sides of its text. */
const ITEM_PADDING = 24;
const SINGLE_COLUMN_WIDTH = 325;

export const ListInputModal = (props) => {
  const { act, data } = useBackend<ListInputData, ListInputModalActions>();
  const {
    items = [],
    message = '',
    init_value,
    large_buttons,
    timeout,
    title,
  } = data;
  const [selected, setSelected] = useState(items.indexOf(init_value));
  const [searchBarVisible, setSearchBarVisible] = useState(items.length > 9);
  const [searchQuery, setSearchQuery] = useState('');
  // A long list lays out in columns (common/columns.ts): the column count follows the whole list, so the window does not change
  // width as a search narrows it; the rows follow what is shown.
  const plan = useMemo(() => {
    const [screenW, screenH] = screenSize();
    return planColumns({
      count: items.length,
      itemWidth: widestLabel(items, ITEM_PADDING),
      rowHeight: ROW_HEIGHT,
      chromeW: CHROME_W,
      chromeH: CHROME_H,
      screenW,
      screenH,
    });
  }, [items]);
  // User presses up or down on keyboard
  // Simulates clicking an item

  const onArrowKey = (key: KEY) => {
    const len = filteredItems.length - 1;
    if (key === KEY.Left || key === KEY.Right) {
      // Across the columns, in the same row (a single column has nowhere to go).
      const next = stepAcrossColumns(
        selected,
        filteredItems.length,
        rows,
        key === KEY.Right ? 1 : -1,
      );
      setSelected(next);
      document!.getElementById(next.toString())?.scrollIntoView();
    } else if (key === KEY.Down) {
      if (selected === null || selected === len) {
        setSelected(0);
        document!.getElementById('0')?.scrollIntoView();
      } else {
        setSelected(selected + 1);
        document!.getElementById((selected + 1).toString())?.scrollIntoView();
      }
    } else if (key === KEY.Up) {
      if (selected === null || selected === 0) {
        setSelected(len);
        document!.getElementById(len.toString())?.scrollIntoView();
      } else {
        setSelected(selected - 1);
        document!.getElementById((selected - 1).toString())?.scrollIntoView();
      }
    }
  };
  // User selects an item with mouse
  const onClick = (index: number) => {
    if (index === selected) {
      return;
    }
    setSelected(index);
  };
  // User presses a letter key and searchbar is visible
  const onFocusSearch = () => {
    setSearchBarVisible(false);
    setTimeout(() => {
      setSearchBarVisible(true);
    }, 1);
  };
  // User presses a letter key with no searchbar visible
  const onLetterSearch = (key: string) => {
    const foundItem = items.find((item) => {
      return item?.toLowerCase().startsWith(key?.toLowerCase());
    });
    if (foundItem) {
      const foundIndex = items.indexOf(foundItem);
      setSelected(foundIndex);
      document!.getElementById(foundIndex.toString())?.scrollIntoView();
    }
  };
  // User types into search bar
  const onSearch = (query: string) => {
    if (query === searchQuery) {
      return;
    }
    setSearchQuery(query);
    setSelected(0);
    document!.getElementById('0')?.scrollIntoView();
  };
  // User presses the search button
  const onSearchBarToggle = () => {
    setSearchBarVisible(!searchBarVisible);
    setSearchQuery('');
  };
  const filteredItems = items.filter((item) =>
    item?.toLowerCase().includes(searchQuery.toLowerCase()),
  );
  const rows = rowsFor(filteredItems.length, plan.cols);
  // Dynamically changes the window height based on the message.
  const windowHeight =
    325 + Math.ceil(message.length / 3) + (large_buttons ? 5 : 0);
  // Grabs the cursor when no search bar is visible.
  if (!searchBarVisible) {
    setTimeout(() => document!.getElementById(selected.toString())?.focus(), 1);
  }

  function handleKeyDown<T>(event: React.KeyboardEvent<T>) {
    const key = event.key;
    if (key === KEY.Down || key === KEY.Up) {
      event.preventDefault();
      onArrowKey(key);
    }
    // Left and right move across the columns; in the search field with something typed they keep moving its caret.
    if (
      (key === KEY.Left || key === KEY.Right) &&
      plan.cols > 1 &&
      (!(event.target instanceof HTMLInputElement) || event.target.value === '')
    ) {
      event.preventDefault();
      onArrowKey(key);
    }
    if (key === KEY.Enter) {
      event.preventDefault();
      act('submit', { entry: filteredItems[selected] });
    }
    if (!searchBarVisible && (isAlphabetic(key) || isNumeric(key))) {
      event.preventDefault();
      onLetterSearch(key);
    }
    if (key === KEY.Escape) {
      event.preventDefault();
      act('cancel');
    }
  }

  return (
    <Window
      hideStatus
      fitPerOpen
      focusInput
      title={title}
      width={plan.cols > 1 ? plan.width : SINGLE_COLUMN_WIDTH}
      height={windowHeight}
    >
      {!!timeout && <Loader value={timeout} />}
      <Window.Content
        onKeyDown={(event) => {
          handleKeyDown(event);
        }}
      >
        <Section
          buttons={
            <Button
              compact
              icon={searchBarVisible ? 'search' : 'font'}
              selected
              tooltip={
                searchBarVisible
                  ? 'Search Mode. Type to search or use arrow keys to select manually.'
                  : 'Hotkey Mode. Type a letter to jump to the first match. Enter to select.'
              }
              tooltipPosition="left"
              onClick={() => onSearchBarToggle()}
            />
          }
          className="ListInput__Section"
          fill
          title={message}
        >
          <Stack fill vertical>
            <Stack.Item grow>
              <ListDisplay
                filteredItems={filteredItems}
                plan={plan}
                rows={rows}
                onClick={onClick}
                onFocusSearch={onFocusSearch}
                searchBarVisible={searchBarVisible}
                selected={selected}
              />
            </Stack.Item>
            {searchBarVisible && (
              <Input
                autoFocus
                autoSelect
                fluid
                expensive
                onEnter={() => {
                  act('submit', { entry: filteredItems[selected] });
                }}
                onChange={onSearch}
                placeholder="Search..."
                value={searchQuery}
              />
            )}
            <Stack.Item>
              <InputButtons input={filteredItems[selected]} />
            </Stack.Item>
          </Stack>
        </Section>
      </Window.Content>
    </Window>
  );
};

/**
 * Displays the list of selectable items.
 * If a search query is provided, filters the items.
 */
const ListDisplay = (props) => {
  const { act } = useBackend<ListInputData, ListInputModalActions>();
  const {
    filteredItems,
    onClick,
    onFocusSearch,
    plan,
    rows,
    searchBarVisible,
    selected,
  } = props;

  function handleKeyDown(event: React.KeyboardEvent<HTMLDivElement>) {
    const key = event.key;
    if (searchBarVisible && (isAlphabetic(key) || isNumeric(key))) {
      event.preventDefault();
      onFocusSearch();
    }
  }

  return (
    <Section fill scrollable={plan.scrolls}>
      <Autofocus />
      <ColumnGrid cols={plan.cols} rows={rows} colWidth={plan.colWidth}>
        {filteredItems.map((item, index) => {
          return (
            <Button
              className="candystripe"
              color="transparent"
              fluid
              id={index}
              key={index}
              onClick={() => onClick(index)}
              onDoubleClick={(event) => {
                event.preventDefault();
                act('submit', { entry: filteredItems[selected] });
              }}
              onKeyDown={(event) => {
                handleKeyDown(event);
              }}
              selected={index === selected}
              style={{
                animation: 'none',
                transition: 'none',
              }}
            >
              {item.replace(/^\w/, (c) => c.toUpperCase())}
            </Button>
          );
        })}
      </ColumnGrid>
    </Section>
  );
};
