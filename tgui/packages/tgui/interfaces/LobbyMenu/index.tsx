import { storage } from 'common/storage';
import { type ReactNode, useEffect, useRef, useState } from 'react';
import { resolveAsset } from 'tgui/assets';
import { useBackend } from 'tgui/backend';
import { Window } from 'tgui/layouts';
import { useConsoleSetting } from 'tgui/layouts/consoleTheme';
import { Box, Modal, Section, Stack } from 'tgui-core/components';
import { classes } from 'tgui-core/react';
import type { LobbyMenuActions } from '../generated/LobbyMenu';
import { LobbyContext } from './constants';
import { LobbyButtons } from './LobbyButtons';
import { CustomButton } from './LobbyElements';
import type { LobbyData } from './types';

export const LobbyMenu = (props) => {
  const { act, data } = useBackend<LobbyData, LobbyMenuActions>();

  const onLoadPlayer = useRef<HTMLAudioElement>(null);

  const [modal, setModal] = useState<ReactNode | false>(false);

  const [menuVolume] = useConsoleSetting('menu-volume');
  const [uiVolume] = useConsoleSetting('ui-volume');
  const played = useRef(false);
  useEffect(() => {
    if (menuVolume === undefined || !onLoadPlayer.current) return;
    onLoadPlayer.current.volume = menuVolume / 100;
    if (played.current) return;
    const timer = setTimeout(() => {
      played.current = true;
      if (menuVolume) void onLoadPlayer.current?.play().catch(() => {});
    }, 250);
    return () => clearTimeout(timer);
  }, [menuVolume]);
  const [animationsDisabled, setAnimationsDisabled] = useState(false);
  const [animationsFinished, setAnimationsFinished] = useState(false);

  useEffect(() => {
    void storage
      .get('lobby-animations-disabled')
      .then((v) => setAnimationsDisabled(!!v));
    const timer = setTimeout(() => setAnimationsFinished(true), 10000);
    return () => clearTimeout(timer);
  }, []);

  const [hidden, setHidden] = useState<boolean>(false);

  return (
    <Window fitted scrollbars={false} theme="ntos">
      <audio src={resolveAsset('load.ogg')} ref={onLoadPlayer} />
      <Window.Content
        className={classes([
          'LobbyScreen',
          animationsDisabled ? null : 'animationsEnabled',
          'filterEnabled',
        ])}
        fitted
      >
        <LobbyContext.Provider
          value={{
            uiVolume: uiVolume ?? 0,
            animationsDisabled,
            animationsFinished: animationsFinished,
            setModal: setModal,
          }}
        >
          {!!modal && <Modal>{modal}</Modal>}
          <Box
            height="100%"
            width="100%"
            style={{
              backgroundImage: data.display_loading
                ? `url(${resolveAsset('lobby_loading.gif')})`
                : `url(${resolveAsset('lobby_bg.gif')})`,
            }}
            className="bgLoad bgBackground"
          />
          <Box height="100%" width="100%" position="absolute" className="crt" />
          <Box position="absolute" top="10px" right="10px">
            <CustomButton
              icon="cog"
              onClick={() => {
                setModal(
                  <Section
                    p={5}
                    title="Lobby Settings"
                    buttons={
                      <CustomButton
                        icon="xmark"
                        onClick={() => setModal(false)}
                      />
                    }
                  >
                    <Stack>
                      <Stack.Item>
                        <CustomButton
                          icon="bolt"
                          onClick={() => {
                            storage.set(
                              'lobby-animations-disabled',
                              !animationsDisabled,
                            );
                            setAnimationsDisabled(!animationsDisabled);
                            setModal(false);
                          }}
                          tooltip="Disables animations."
                        >
                          {`${animationsDisabled ? 'Enable' : 'Disable'} Animations`}
                        </CustomButton>
                      </Stack.Item>
                    </Stack>
                  </Section>,
                );
              }}
            />
          </Box>
          {hidden && (
            <Box position="absolute" top="10px" left="10px">
              <CustomButton icon={'check'} onClick={() => setHidden(false)} />
            </Box>
          )}
          <Stack vertical height="100%" justify="space-around" align="center">
            {/* Centred at its own width, but never wider than the window (the welcome lines are one line each). */}
            <Stack.Item maxWidth="100%">
              <LobbyButtons
                setModal={setModal}
                hidden={hidden}
                setHidden={setHidden}
              />
            </Stack.Item>
          </Stack>
        </LobbyContext.Provider>
      </Window.Content>
    </Window>
  );
};
