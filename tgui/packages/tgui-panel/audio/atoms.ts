import { atom } from 'jotai';

export type Meta = {
  album: string;
  artist: string;
  duration: string;
  link: string;
  title: string;
  upload_date: string;
};

export const playingAtom = atom(false);
export const visibleAtom = atom(false);
/** The music player's volume (0 to 1), kept in its own storage key (the knob in the music widget). */
export const DEFAULT_MUSIC_VOLUME = 0.5;
export const volumeAtom = atom(DEFAULT_MUSIC_VOLUME);
export const metaAtom = atom<Meta | null>(null);

//------- Convenience --------------------------------------------------------//

export const audioAtom = atom((get) => ({
  playing: get(playingAtom),
  visible: get(visibleAtom),
  meta: get(metaAtom),
}));
