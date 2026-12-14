import { afterEach, describe, expect, it } from 'bun:test';
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
} from '@testing-library/react';
import { Provider, useAtomValue } from 'jotai';
import {
  applyEmbeddedMessage,
  createEmbeddedBackend,
  EmbeddedContext,
} from '../../embedded';
import { backendStateAtom } from '../../events/store';
import { LobbyButtons } from './LobbyButtons';

afterEach(cleanup);

const playing = { round_start: 0, display_loading: 0, round_playing: 1 };

function LobbyRoute() {
  // RoutedComponent owns the subscription. useBackend reads its snapshot.
  useAtomValue(backendStateAtom);
  return (
    <LobbyButtons hidden={false} setHidden={() => {}} setModal={() => {}} />
  );
}

function mount(state: typeof playing) {
  const sent: string[] = [];
  const backend = createEmbeddedBackend('lobby', (type) => sent.push(type));
  const update = (next: typeof playing) =>
    act(() => {
      applyEmbeddedMessage(backend, 'update', {
        data: { can_start_now: 1, ready: 0, ...next },
      });
    });
  update(state);
  render(
    <Provider store={backend.store}>
      <EmbeddedContext.Provider value={backend}>
        <LobbyRoute />
      </EmbeddedContext.Provider>
    </Provider>,
  );
  return { sent, update };
}

describe('lobby round actions', () => {
  it('sends character setup directly to its standalone window', () => {
    const { sent } = mount(playing);
    fireEvent.click(screen.getByText('Setup Character'));
    expect(sent).toEqual(['act/character_setup']);
  });

  it('offers only late join on first paint during an active round', () => {
    const { sent } = mount(playing);
    expect(!!screen.queryByText('Ready')).toBeFalse();
    expect(!!screen.queryByText('Start Now')).toBeFalse();
    fireEvent.click(screen.getByText('Join Game'));
    fireEvent.click(screen.getByText('Join Game'));
    expect(sent).toEqual(['act/late_join']);
  });

  it('closes readiness during setup and removes joining after round end', () => {
    const { update } = mount({ ...playing, round_start: 1, round_playing: 0 });
    expect(screen.getByText('Ready')).toBeTruthy();
    expect(screen.getByText('Start Now')).toBeTruthy();
    update({ ...playing, display_loading: 1, round_playing: 0 });
    expect(!!screen.queryByText('Ready')).toBeFalse();
    expect(!!screen.queryByText('Join Game')).toBeFalse();
    expect(!!screen.queryByText('Start Now')).toBeFalse();
    expect(screen.getByText('Starting round…')).toBeTruthy();
    update(playing);
    expect(screen.getByText('Join Game')).toBeTruthy();
    update({ ...playing, round_playing: 0 });
    expect(!!screen.queryByText('Join Game')).toBeFalse();
    expect(screen.getByText('Round ended')).toBeTruthy();
  });
});
