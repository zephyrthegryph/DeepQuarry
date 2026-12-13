// Media player — TGUI.
//
// Hosted inside the hidden rpane.mediapanel skin element. The window
// itself is never visible to the user — this component just owns an
// HTML5 <audio> element and reacts to data changes from DM:
//   - url: source URL of the track ("" = stop)
//   - start_time: seconds into the track to seek to on (re)play
//   - volume: effective playback volume (0..1)
//
// Replaces the legacy browse(PLAYER_HTML5_HTML) + output(":SetMusic")
// JS-interop dance.
//
// It is also the second home of the automatic reconnect: the chat column page
// runs one too, but a column page that never loaded (it happened after a
// reconnect) cannot reconnect the next time the server restarts. The server
// sends this page `roundrestart` as it shuts down; the reconnect starts then,
// 1 s after the chat page's would, so two live pages do not fire together.

import { useEffect, useRef } from 'react';
import { useBackend, useWindowMessages } from 'tgui/backend';
import { Window } from 'tgui/layouts';
import { createLogger } from 'tgui/logging';
import {
  MEDIA_PANEL_RECONNECT_OFFSET,
  Reconnector,
} from 'tgui-panel/reconnect-model';
import { sessionGate } from 'tgui-panel/sessionGate';

const logger = createLogger('MediaPanelReconnect');
const canReconnect = sessionGate();

/** One per page: the page is replaced when the client comes back, which ends it. */
let reconnector: Reconnector | null = null;

/** The server said it is restarting: reconnect by ourselves on the shared backoff (offset by MEDIA_PANEL_RECONNECT_OFFSET). */
export function mediaPanelServerRestarting(): Reconnector {
  if (!reconnector) {
    reconnector = new Reconnector({
      now: () => Date.now(),
      setTimer: (fn, ms) => setTimeout(fn, ms),
      clearTimer: (id) => clearTimeout(id as ReturnType<typeof setTimeout>),
      canReconnect,
      reconnect: () => Byond.command('.reconnect'),
      log: (message) => logger.log(message),
      onChange: () => undefined,
      firstDelayOffset: MEDIA_PANEL_RECONNECT_OFFSET,
    });
    window.addEventListener('pagehide', () => reconnector?.setDown(false));
  }
  reconnector.setDown(true);
  return reconnector;
}

type Data = {
  url: string;
  start_time: number;
  volume: number;
};

export const MediaPlayer = () => {
  const { data } = useBackend<Data>();
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const lastUrlRef = useRef<string>('');

  useWindowMessages((type) => {
    if (type === 'roundrestart') mediaPanelServerRestarting();
  });

  useEffect(() => {
    const audio = audioRef.current;
    if (!audio) return;

    if (!data.url) {
      audio.pause();
      audio.removeAttribute('src');
      audio.load();
      lastUrlRef.current = '';
      return;
    }

    const clampedVolume = Math.max(0, Math.min(1, data.volume));

    // Re-seek + replay only when the URL actually changes; otherwise just
    // sync volume so the slider works without restarting the track.
    if (data.url !== lastUrlRef.current) {
      const onReady = () => {
        audio.removeEventListener('canplay', onReady);
        audio.volume = clampedVolume;
        audio.currentTime = Math.max(0, data.start_time);
        audio.play().catch(() => {
          // Autoplay can be blocked; ignore — server will retry on next update.
        });
      };
      audio.addEventListener('canplay', onReady);
      audio.src = data.url;
      lastUrlRef.current = data.url;
    } else {
      audio.volume = clampedVolume;
    }
  }, [data.url, data.start_time, data.volume]);

  return (
    <Window fitted>
      <Window.Content>
        <audio ref={audioRef} />
      </Window.Content>
    </Window>
  );
};
