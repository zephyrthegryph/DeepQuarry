/**
 * @file
 * @copyright 2020 Aleksej Komarov
 * @license MIT
 */

import { useAtom, useAtomValue } from 'jotai';
import { Pane } from 'tgui/layouts';
import { Button, Section, Stack } from 'tgui-core/components';
import { playingAtom, visibleAtom } from './audio/atoms';
import { MusicButton } from './audio/MusicButton';
import { NowPlayingWidget } from './audio/NowPlayingWidget';
import { ChatPanel, ScrollToBottom } from './chat/ChatPanel';
import { ChatTabs } from './chat/ChatTabs';
import { useChatPersistence } from './chat/use-chat-persistence';
import { useChatScanlines } from './consoleScanlines';
import { gameAtom } from './game/atoms';
import { useKeepAlive } from './game/use-keep-alive';
import { ChatInput } from './input/ChatInput';
import { PingIndicator } from './ping/PingIndicator';
import { useAutoReconnect } from './reconnect';
import { settingsVisibleAtom } from './settings/atoms';
import { SettingsPanel } from './settings/SettingsPanel';
import { useSettings } from './settings/use-settings';

export function Panel(props) {
  const audioVisible = useAtomValue(visibleAtom);
  const audioPlaying = useAtomValue(playingAtom);
  const game = useAtomValue(gameAtom);
  // Loads the stored settings (and migrates them) once.
  useSettings();
  const [settingsVisible, setSettingsVisible] = useAtom(settingsVisibleAtom);
  useChatPersistence();
  useAutoReconnect(!!game.connectionLostAt || !!game.roundRestartedAt);
  useChatScanlines();
  useKeepAlive();

  return (
    // The chat is a window of the right-hand column (column/Column.tsx): the column frames, moves and sizes it.
    <Pane canSuspend={false} className="ChatConsole">
      <Stack fill vertical>
        <Stack.Item>
          <Section fitted>
            <div className="ChatDragRow">
              <ChatTabs>
                <PingIndicator />
                <MusicButton />
                <Button
                  icon={settingsVisible ? 'times' : 'cog'}
                  selected={settingsVisible}
                  tooltip={settingsVisible ? 'Close settings' : 'Open settings'}
                  tooltipPosition="bottom-start"
                  onClick={() => setSettingsVisible((v) => !v)}
                />
              </ChatTabs>
            </div>
          </Section>
        </Stack.Item>
        {audioVisible && audioPlaying && (
          <Stack.Item>
            <Section>
              <NowPlayingWidget />
            </Section>
          </Stack.Item>
        )}
        {settingsVisible && (
          <Stack.Item>
            <SettingsPanel />
          </Stack.Item>
        )}
        <Stack.Item grow>
          <Section fill fitted position="relative">
            {/* fitted: no Window__contentPadding (a 0.5rem margin all round, 0.5rem under the last line); .Chat pads itself. */}
            <Pane.Content fitted scrollable id="chat-pane">
              <ChatPanel />
            </Pane.Content>
            <ScrollToBottom />
          </Section>
        </Stack.Item>
        <Stack.Item>
          <ChatInput />
        </Stack.Item>
      </Stack>
    </Pane>
  );
}
