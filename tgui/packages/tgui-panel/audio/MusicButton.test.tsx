// The music button in the chat's tab row shows only while music plays.
import '../column/requireContext.testing';
import { afterEach, describe, expect, it } from 'bun:test';
import { act, cleanup, render } from '@testing-library/react';
import { Provider } from 'jotai';
import { store } from '../events/store';
import { playingAtom } from './atoms';
import { MusicButton } from './MusicButton';

afterEach(() => {
  cleanup();
  store.set(playingAtom, false);
});

describe('music button', () => {
  it('hides with no music, shows while it plays, hides when it stops', () => {
    const { container } = render(
      <Provider store={store}>
        <MusicButton />
      </Provider>,
    );
    expect(container.querySelector('.Button')).toBeNull();
    act(() => store.set(playingAtom, true));
    expect(container.querySelector('.Button .fa-music')).not.toBeNull();
    act(() => store.set(playingAtom, false));
    expect(container.querySelector('.Button')).toBeNull();
  });
});
