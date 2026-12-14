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
import { LateChoices } from './LateChoices';

afterEach(cleanup);

function Picker() {
  useAtomValue(backendStateAtom);
  return <LateChoices />;
}

test('search is local across job refreshes and only a job click asks to join', () => {
  const sent: unknown[] = [];
  const backend = createEmbeddedBackend('jobs', (type, data) =>
    sent.push([type, data]),
  );
  const refresh = (active: number) =>
    applyEmbeddedMessage(backend, 'update', {
      data: {
        name: 'Alex',
        evac: 'None',
        duration: '1:00',
        jobs: [
          {
            title: 'Doctor',
            priority: 1,
            departments: ['Medical'],
            current_positions: 3,
            active,
          },
          {
            title: 'Chef',
            priority: 0,
            departments: ['Service'],
            current_positions: 2,
            active: 1,
          },
        ],
      },
    });
  applyEmbeddedMessage(backend, 'update', { config: { opening: 1 } });
  const { container } = render(
    <Provider store={backend.store}>
      <EmbeddedContext.Provider value={backend}>
        <Picker />
      </EmbeddedContext.Provider>
    </Provider>,
  );
  const frame = container.querySelector('.Window');
  expect(frame?.getAttribute('data-autofit')).toBe('off');
  expect(screen.getByText('Checking available jobs…')).toBeTruthy();
  expect(screen.queryByText('No positions available.')).toBeNull();
  const input = screen.getByPlaceholderText('Search jobs or departments');
  fireEvent.input(input, { target: { value: 'medi' } });
  act(() => refresh(1));
  expect(screen.queryByText('Chef')).toBeNull();
  act(() => refresh(2));
  expect(screen.queryByText('Chef')).toBeNull();
  expect(screen.getByText(/Active: 2/)).toBeTruthy();
  expect(container.querySelector('.Window')).toBe(frame);
  expect(frame?.getAttribute('data-autofit')).toBe('off');
  expect(sent).toEqual([]);
  fireEvent.click(screen.getByText('Doctor'));
  fireEvent.click(screen.getByText('Doctor'));
  expect(sent).toEqual([['act/join', { job: 'Doctor' }]]);
});
