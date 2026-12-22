import { afterEach, expect, it, spyOn } from 'bun:test';
import { storage } from 'common/storage';
import {
  WindowGeometryStore,
  type StoredWindowGeometry,
} from './geometryStore';

const frame: StoredWindowGeometry = {
  pos: [60, 90],
  size: [440, 300],
  sized: true,
  dpr: 1,
};
const saved = new Map<string, StoredWindowGeometry>();
function setup() {
  const read = spyOn(storage, 'get').mockImplementation(async (key) =>
    saved.get(key),
  );
  const write = spyOn(storage, 'set').mockImplementation(async (key, value) => {
    saved.set(key, value);
  });
  const remove = spyOn(storage, 'remove').mockImplementation(async (key) => {
    saved.delete(key);
  });
  return { read, write, remove };
}
let mocks: ReturnType<typeof setup>;
afterEach(() => {
  mocks.read.mockRestore();
  mocks.write.mockRestore();
  mocks.remove.mockRestore();
  saved.clear();
});
it('trusts a warm geometry result only when other shells can update it', async () => {
  mocks = setup();
  const channel = {} as BroadcastChannel;
  const a = new WindowGeometryStore(channel);
  expect(a.synchronized('Menu')).toBe(false);
  await a.prepare('Menu');
  expect(a.synchronized('Menu')).toBe(true);
  channel.onmessage?.({ data: { key: 'Menu', frame } } as MessageEvent);
  expect(a.current('Menu', 1)?.size).toEqual(frame.size);
  const isolated = new WindowGeometryStore();
  await isolated.prepare('Menu');
  expect(isolated.synchronized('Menu')).toBe(false);
});

it('reopens in a pooled page that previously cached a miss or an older size', async () => {
  mocks = setup();
  const a = new WindowGeometryStore();
  const b = new WindowGeometryStore();
  await a.prepare('Apc');
  expect(a.current('Apc', 1)).toBeNull();
  await b.save('Apc', frame);
  await a.prepare('Apc');
  expect(a.current('Apc', 1)?.size).toEqual([440, 300]);
  await b.save('Apc', { ...frame, size: [640, 460] });
  await a.prepare('Apc');
  expect(a.current('Apc', 1)?.size).toEqual([640, 460]);
  await b.save('Apc', null);
  await a.prepare('Apc');
  expect(a.current('Apc', 1)).toBeNull();
});
it('retains slow reads and ignores a stale answer after a drag or reset', async () => {
  mocks = setup();
  const a = new WindowGeometryStore();
  mocks.read.mockImplementation(async () => {
    await new Promise((r) => setTimeout(r, 80));
    return frame;
  });
  await a.prepare('Cargo');
  expect(a.current('Cargo', 1.5)?.size).toEqual([660, 450]);
  const stale = a.prepare('Cargo');
  await a.save('Cargo', { ...frame, size: [800, 500] });
  await stale;
  expect(a.current('Cargo', 1)?.size).toEqual([800, 500]);
  const older = a.prepare('Cargo');
  await a.save('Cargo', null);
  await older;
  expect(a.current('Cargo', 1)).toBeNull();
});
it('keeps more than fifty interface sizes and resets only one mode', async () => {
  mocks = setup();
  const a = new WindowGeometryStore();
  await a.save('PreferencesMenu-main/game', frame);
  await a.save('PreferencesMenu-main/character', {
    ...frame,
    size: [1200, 800],
  });
  for (let i = 0; i < 80; i++) await a.save(`machine-${i}`, frame);
  expect(saved.size).toBe(82);
  await a.save('PreferencesMenu-main/game', null);
  expect(saved.get('PreferencesMenu-main/character')?.size).toEqual([
    1200, 800,
  ]);
  expect(saved.size).toBe(81);
});
