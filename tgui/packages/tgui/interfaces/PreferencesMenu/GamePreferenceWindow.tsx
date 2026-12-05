// import { exhaustiveCheck } from 'common/exhaustive';
import { useState } from 'react';
import { useBackend } from 'tgui/backend';
import { Window } from 'tgui/layouts';
import { Stack } from 'tgui-core/components';
import type { PreferencesMenuActions } from '../generated/PreferencesMenu';
import { GamePreferencesSelectedPage, type PreferencesMenuData } from './data';
import { GamePreferencesPage } from './GamePreferencesPage';
// import { KeybindingsPage } from './KeybindingsPage';

export const GamePreferenceWindow = (props: {
  startingPage?: GamePreferencesSelectedPage;
}) => {
  const { act, data } = useBackend<
    PreferencesMenuData,
    PreferencesMenuActions
  >();

  const [currentPage, setCurrentPage] = useState(
    props.startingPage ?? GamePreferencesSelectedPage.Settings,
  );

  // The Game Options tab on show: the window refits its width and height to each tab's content (Window fitKey).
  const [category, setCategory] = useState('');

  let pageContents;

  switch (currentPage) {
    // case GamePreferencesSelectedPage.Keybindings:
    //   pageContents = <KeybindingsPage />;
    //   break;
    case GamePreferencesSelectedPage.Settings:
      pageContents = (
        <GamePreferencesPage category={category} setCategory={setCategory} />
      );
      break;
    // default:
    //   exhaustiveCheck(currentPage);
  }

  return (
    <Window
      hideStatus
      title="Game Preferences"
      width={560}
      height={520}
      fitKey={category}
    >
      <Window.Content>
        <Stack vertical fill>
          {/* <Stack.Item>
            <Stack fill>
              <Stack.Item grow>
                <PageButton
                  currentPage={currentPage}
                  page={GamePreferencesSelectedPage.Settings}
                  setPage={setCurrentPage}
                >
                  Settings
                </PageButton>
              </Stack.Item>

              <Stack.Item grow>
                <PageButton
                  currentPage={currentPage}
                  page={GamePreferencesSelectedPage.Keybindings}
                  setPage={setCurrentPage}
                >
                  Keybindings
                </PageButton>
              </Stack.Item>
            </Stack>
          </Stack.Item> */}

          {/* <Stack.Divider /> */}

          <Stack.Item grow shrink basis="1px">
            {pageContents}
          </Stack.Item>
        </Stack>
      </Window.Content>
    </Window>
  );
};
