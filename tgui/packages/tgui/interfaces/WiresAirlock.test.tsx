import { afterEach, expect, test } from 'bun:test';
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
} from '../embedded';
import { backendStateAtom } from '../events/store';
import { WiresAirlock } from './WiresAirlock';

afterEach(cleanup);

// EmbeddedRoute subscribes once for the full interface.
function WireWindow() {
  useAtomValue(backendStateAtom);
  return <WiresAirlock />;
}

test('wire rows and door lamps follow a cut, remote change and repair', () => {
  const sent: unknown[] = [];
  const backend = createEmbeddedBackend('wires', (type, data) =>
    sent.push([type, data]),
  );
  // The player's vision can map multiple conductors to one displayed colour.
  const row = (color: string, cut: boolean) => ({
    color,
    seen_color: 'grey',
    color_name: 'grey',
    wire: null,
    cut,
    attached: false,
  });
  function update(cut: boolean, lights: boolean) {
    applyEmbeddedMessage(backend, 'update', {
      data: {
        wires: [row('blue', false), row('red', cut)],
        status: [lights ? 'Lights on' : 'Lights off'],
      },
    });
  }
  update(false, true);
  render(
    <Provider store={backend.store}>
      <EmbeddedContext.Provider value={backend}>
        <WireWindow />
      </EmbeddedContext.Provider>
    </Provider>,
  );
  const second = screen.getAllByText('grey')[1];
  fireEvent.click(second);
  expect(sent).toEqual([['act/cut', { wire: 'red' }]]);
  expect(screen.queryByText('CUT')).toBeNull();
  act(() => update(true, true));
  expect(screen.getByText('CUT')).toBeTruthy();
  expect(screen.getAllByText('grey')[1]).toBe(second);
  act(() => update(true, false));
  expect(screen.getByText('Lights off')).toBeTruthy();
  expect(screen.queryByText('Lights on')).toBeNull();
  fireEvent.click(screen.getByText('CUT'));
  expect(sent[1]).toEqual(['act/cut', { wire: 'red' }]);
  act(() => update(false, false));
  expect(screen.queryByText('CUT')).toBeNull();
});
