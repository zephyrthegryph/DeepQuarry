import { useBackend } from 'tgui/backend';
import { lobbyHost } from 'tgui/windowHost';
import { Box, Section, Stack } from 'tgui-core/components';
import type { LobbyMenuActions } from '../generated/LobbyMenu';
import { LobbyButton, TimedDivider } from './LobbyElements';
import type { LobbyData } from './types';

export const LobbyButtons = (props: {
  readonly setModal: (_) => void;
  readonly hidden: boolean;
  readonly setHidden: (_: boolean) => void;
}) => {
  const { act, data } = useBackend<LobbyData, LobbyMenuActions>();
  const { setModal, hidden, setHidden } = props;

  const {
    server_name,
    map,
    station_time,
    round_start,
    round_playing,
    display_loading,
    round_time,
    ready,
    new_news,
    can_submit_feedback,
    show_station_news,
    new_station_news,
    new_changelog,
    can_start_now,
    immediate_start,
  } = data;

  return (
    <Section
      p={2}
      className="sectionLoad"
      style={{ opacity: hidden ? '0' : '1' }}
    >
      <Stack vertical>
        <Stack.Item>
          <Stack align="center">
            <Stack.Item>
              <Box height="68px">
                <Box
                  className="loadEffect NanotrasenIcon"
                  style={{ cursor: 'pointer' }}
                  width="100px"
                  onClick={() => setHidden(true)}
                />
              </Box>
            </Stack.Item>
            {/* Grows into the space beside the logo and cuts a long line with an ellipsis instead of running off the edge. */}
            <Stack.Item grow basis={0} style={{ minWidth: 0 }}>
              <Stack vertical fill>
                <Stack.Item>
                  <Box className="typeEffect">Welcome to {server_name}.</Box>
                </Stack.Item>
                <Stack.Item>
                  <Box className="typeEffect">Map: {map}</Box>
                </Stack.Item>
                <Stack.Item>
                  <Box className="typeEffect">Station Time: {station_time}</Box>
                </Stack.Item>
                <Stack.Item>
                  <Box className="typeEffect">
                    Round Time: {round_start || display_loading
                      ? 'Initializing...'
                      : round_time}{' '}
                  </Box>
                </Stack.Item>
              </Stack>
            </Stack.Item>
          </Stack>
        </Stack.Item>
        <TimedDivider />

        <LobbyButton
          index={1}
          onClick={() =>
            lobbyHost.request('PreferencesMenu', 'Setup Character', () =>
              act('character_setup'),
            )
          }
          icon="file-lines"
        >
          Setup Character
        </LobbyButton>

        <LobbyButton
          index={2}
          onClick={() => act('game_options')}
          icon="sliders"
        >
          Game Options
        </LobbyButton>

        <LobbyButton
          index={3}
          onClick={() => act('manifest')}
          icon="circle-user"
        >
          View Crew Manifest
        </LobbyButton>

        {can_submit_feedback ? (
          <LobbyButton
            index={4}
            onClick={() => act('give_feedback')}
            icon="clipboard-question"
          >
            Give Feedback
          </LobbyButton>
        ) : null}

        <LobbyButton
          index={5}
          onClick={() => act('open_changelog')}
          icon="pencil"
        >
          Show Changelog {new_changelog ? '(NEW!)' : null}
        </LobbyButton>

        {show_station_news ? (
          <LobbyButton
            index={6}
            onClick={() => act('open_station_news')}
            icon="newspaper"
          >
            Show Station News {new_station_news ? '(NEW!)' : null}
          </LobbyButton>
        ) : null}

        <LobbyButton index={7} onClick={() => act('wiki')} icon="book">
          Wiki
        </LobbyButton>
        <TimedDivider />

        <LobbyButton index={8} icon="eye" onClick={() => act('observe')}>
          Observe
        </LobbyButton>

        {round_start ? (
          <LobbyButton
            index={9}
            selected={!!ready}
            onClick={() => act('ready')}
            icon={ready ? 'check' : 'xmark'}
          >
            {ready ? 'Unready' : 'Ready'}
          </LobbyButton>
        ) : round_playing ? (
          <LobbyButton
            index={9}
            onClick={() => act('late_join')}
            icon="users"
          >
            Join Game
          </LobbyButton>
        ) : (
          <LobbyButton index={9} disabled icon="clock">
            {display_loading ? 'Starting round…' : 'Round ended'}
          </LobbyButton>
        )}
        {!!round_start && !!can_start_now && (
          <LobbyButton
            index={10}
            disabled={!!immediate_start}
            onClick={() => act('start_immediately')}
            color={immediate_start ? 'green' : 'red'}
            icon="play"
          >
            Start Now
          </LobbyButton>
        )}
      </Stack>
    </Section>
  );
};
