import { useContext } from 'react';
import { Button, Stack } from 'tgui-core/components';

import { LobbyContext } from './constants';
import type { LobbyButtonProps, LobbyContextType } from './types';

// Reserve the full layout from the first frame, including the hit targets.
export const TimedDivider = () => (
  <Stack.Item>
    <div
      style={{ borderStyle: 'solid', borderWidth: '1px' }}
      className="dividerEffect"
    />
  </Stack.Item>
);

export const LobbyButton = (props: LobbyButtonProps) => {
  const { children, index, className, ...rest } = props;

  const context = useContext<LobbyContextType>(LobbyContext);

  return (
    <Stack.Item
      className="buttonEffect"
      style={{
        animationDelay:
          context.animationsFinished || context.animationsDisabled
            ? '0s'
            : `${index * 12}ms`,
      }}
    >
      <CustomButton fluid className={`distinctButton ${className}`} {...rest}>
        {children}
      </CustomButton>
    </Stack.Item>
  );
};

// A local click must never enqueue a second player action or delay the first.
let audio: AudioContext | undefined;
function clickSound() {
  if (typeof AudioContext === 'undefined') return;
  try {
    audio ??= new AudioContext();
    const source = audio.createOscillator();
    const volume = audio.createGain();
    const now = audio.currentTime;
    source.frequency.setValueAtTime(860, now);
    source.frequency.exponentialRampToValueAtTime(280, now + 0.025);
    volume.gain.setValueAtTime(0.035, now);
    volume.gain.exponentialRampToValueAtTime(0.0001, now + 0.03);
    source.connect(volume).connect(audio.destination);
    source.start(now);
    source.stop(now + 0.03);
  } catch (error) {
    console.warn('Lobby audio unavailable', error);
  }
}

export const CustomButton = (props) => {
  const { audioDisabled } = useContext(LobbyContext);
  return (
    <Button
      {...props}
      onClick={(event) => {
        props.onClick?.(event);
        if (!audioDisabled && !props.disabled) clickSound();
      }}
    />
  );
};
