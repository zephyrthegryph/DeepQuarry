import { storage } from 'common/storage';
import { store } from '../events/store';
import {
  DEFAULT_MUSIC_VOLUME,
  type Meta,
  metaAtom,
  playingAtom,
  visibleAtom,
  volumeAtom,
} from './atoms';
import { AudioPlayer } from './player';

export const player = new AudioPlayer();

player.onPlay(() => {
  store.set(playingAtom, true);
  store.set(visibleAtom, true);
});

player.onStop(() => {
  store.set(playingAtom, false);
  store.set(visibleAtom, false);
  store.set(metaAtom, null);
});

type PlayPayload = {
  url: string;
  pitch: number;
  start: number;
  end: number;
} & Meta;

export function playMusic(payload: PlayPayload): void {
  const { url, ...options } = payload;

  player.play(url, options);
  store.set(metaAtom, options);
}

export function stopMusic(): void {
  player.stop();
}

const VOLUME_KEY = 'music-volume';

/** The player turned the music knob: the volume applies and is kept. */
export function setMusicVolume(volume: number): void {
  player.setVolume(volume);
  store.set(volumeAtom, volume);
  storage.set(VOLUME_KEY, volume);
}

/** The volume the player last chose (the default when none), applied to the player. */
export async function loadMusicVolume(): Promise<void> {
  const stored = await storage.get(VOLUME_KEY);
  const volume =
    typeof stored === 'number' && stored >= 0 && stored <= 1
      ? stored
      : DEFAULT_MUSIC_VOLUME;
  player.setVolume(volume);
  store.set(volumeAtom, volume);
}
