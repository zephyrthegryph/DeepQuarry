import { expect, test } from 'bun:test';
import { gameDataAtom } from './events/store';
import { WindowHost } from './windowHost';

const child = {
  kind: 'lobby',
  document: 'first',
  interface: 'LateChoices',
  wid: 'col-3',
};
const first = {
  ...child,
  type: 'update',
  payload: {
    config: { interface: { name: child.interface } },
    data: { jobs: [1] },
  },
};

test('a stalled world cannot block local open, focus, cancel or duplicate the command', () => {
  const sent: unknown[] = [];
  const host = new WindowHost((_, message) => sent.push(message.type));
  let count = 0;
  const open = () => host.request('LateChoices', 'Join Game', () => count++);
  open();
  host.focus();
  open();
  expect(count).toBe(1);
  expect(host.snapshot().active?.title).toBe('Join Game');
  host.close(host.snapshot().active!);
  host.open(child);
  host.receive(first);
  expect(host.snapshot().views).toHaveLength(0);
  expect(sent).toEqual(['close']);
});

test('data is scoped to one document and actions from old renders expire', () => {
  const sent: unknown[] = [];
  const host = new WindowHost((_, message) => sent.push(message.type));
  host.open(child);
  host.receive(first);
  const view = host.snapshot().active!;
  expect(view.ready).toBe(true);
  host.focus();
  host.receive({ ...first, payload: { data: { name: 'new' } } });
  expect(host.snapshot().active).toBeUndefined();
  expect(view.backend!.store.get(gameDataAtom)).toEqual({ name: 'new' });
  host.open({ ...child, document: 'second' });
  view.backend!.send('act/join');
  host.receive(first);
  host.revoke(child);
  expect(host.snapshot().views).toHaveLength(1);
  expect(host.snapshot().views[0].ready).toBeUndefined();
  host.close(host.snapshot().views[0]);
  expect(sent).toEqual(['ready', 'ready', 'close']);
});

test('closing one view leaves the other mounted and reset drops all action routes', () => {
  const sent: unknown[] = [];
  const host = new WindowHost((_, message) => sent.push(message.type));
  host.open(child);
  host.receive(first);
  const backend = host.snapshot().active!.backend!;
  host.open({
    ...child,
    wid: 'col-4',
    document: 'other',
    interface: 'PreferencesMenu',
  });
  host.snapshot().active!.backend!.send('close');
  expect(host.snapshot().active?.backend).toBe(backend);
  host.reset();
  backend.send('act/join');
  expect(host.snapshot().views).toHaveLength(0);
  expect(sent).toEqual(['ready', 'ready', 'close']);
});
