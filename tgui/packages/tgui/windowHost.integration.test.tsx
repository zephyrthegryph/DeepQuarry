import { afterEach, expect, spyOn, test } from 'bun:test';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { Provider } from 'jotai';
import { EmbeddedContext } from './embedded';
import { bus } from './events/listeners';
import { LateChoices } from './interfaces/LateChoices';
import { lobbyHost } from './windowHost';

afterEach(() => {
  cleanup();
  lobbyHost.reset();
});

test('the lobby routes a real job selection through the correct child document', () => {
  const sent = spyOn(Byond, 'sendMessage').mockImplementation(() => {});
  try {
    const address = { wid: 'col-17', document: 'col-17-19.5-1' };
    const entry = { kind: 'lobby', interface: 'LateChoices', ...address };
    lobbyHost.request('LateChoices', 'Join Game', () => {});
    bus.dispatch({ type: 'col/open', payload: entry });
    bus.dispatch({
      type: 'col/msg',
      payload: {
        ...address,
        type: 'update',
        payload: {
          config: { interface: { name: 'LateChoices' }, status: 2 },
          data: {
            duration: '0:45',
            name: 'Tester',
            evac: 'None',
            jobs: [
              {
                title: 'Visitor',
                departments: ['Service'],
                priority: 0,
                current_positions: 0,
                active: 0,
                offmap: false,
              },
            ],
          },
        },
      },
    });
    const backend = lobbyHost.snapshot().active!.backend!;
    render(
      <Provider store={backend.store}>
        <EmbeddedContext.Provider value={backend}>
          <LateChoices />
        </EmbeddedContext.Provider>
      </Provider>,
    );
    fireEvent.click(screen.getByText('Visitor'));
    expect(sent).toHaveBeenCalledWith('wm/child', {
      ...address,
      type: 'act/join',
      payload: { job: 'Visitor' },
    });
    bus.dispatch({ type: 'col/close', payload: address });
    expect(lobbyHost.snapshot().views).toHaveLength(0);
    const count = sent.mock.calls.length;
    fireEvent.click(screen.getByText('Visitor'));
    expect(sent.mock.calls.length).toBe(count);
  } finally {
    sent.mockRestore();
  }
});
