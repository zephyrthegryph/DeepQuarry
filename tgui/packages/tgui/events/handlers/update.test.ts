import { afterEach, describe, expect, test } from 'bun:test';
import { registerInterfacePreparer } from '../../interfacePreparation';
import {
  backendStateAtom,
  configAtom,
  gameDataAtom,
  gameStaticDataAtom,
  store,
  suspendedAtom,
} from '../store';
import type { BackendState, Config } from '../types';
import { cancelPendingResume, update } from './update';

type UpdatePayload = Omit<BackendState<Record<string, unknown>>, 'act'> & {
  static_data: Record<string, unknown>;
};

afterEach(() => {
  cancelPendingResume();
  registerInterfacePreparer(undefined);
  store.set(configAtom, {} as Config);
  store.set(gameDataAtom, {});
  store.set(gameStaticDataAtom, {});
  store.set(suspendedAtom, Date.now());
});

describe('backend resume ordering', () => {
  test('mounts the bundled character frame without fetching an unflushed chunk', () => {
    store.set(configAtom, {} as Config);
    store.set(suspendedAtom, Date.now());
    let requests = 0;
    registerInterfacePreparer(() => {
      requests++;
      return new Promise<void>(() => {});
    });
    const config = {
      interface: { name: 'PreferencesMenu' },
      window: { generation: 1 },
      opening: 1,
      early_shell: 1,
    };
    update({ config } as unknown as UpdatePayload);
    expect(requests).toBe(0);
    expect(store.get(suspendedAtom)).toBeFalse();
    expect(store.get(configAtom).opening).toBe(1);
    update({
      config: { ...config, opening: 0 },
      data: { window: 0 },
    } as unknown as UpdatePayload);
    expect(store.get(configAtom).opening).toBe(0);
    expect(store.get(gameDataAtom).window).toBe(0);
  });

  test('starts HTTP route loading before the private snapshot without blocking its arrival', () => {
    (globalThis as any).__webpack_public_path__ = '';
    store.set(configAtom, {} as Config);
    store.set(suspendedAtom, Date.now());
    const requests: string[] = [];
    registerInterfacePreparer((name) => {
      requests.push(name);
      return new Promise<void>(() => {});
    });
    const config = {
      interface: { name: 'PreferencesMenu' },
      window: { generation: 11, native_shell: 1 },
      chunk_base_url: 'http://localhost:18715/build/',
      opening: 1,
    };
    update({ config } as unknown as UpdatePayload);
    expect(requests).toEqual(['PreferencesMenu']);
    expect(store.get(configAtom).opening).toBe(1);
    update({
      config: { ...config, opening: 0 },
      data: { window: 1 },
    } as unknown as UpdatePayload);
    expect(store.get(configAtom).opening).toBe(0);
    expect(store.get(gameDataAtom).window).toBe(1);
  });

  test('installs new config and data before the shell becomes renderable', () => {
    store.set(configAtom, {
      interface: { name: 'PreviousInterface' },
      window: { generation: 1, size: [400, 600] },
    } as Config);
    store.set(gameDataAtom, { stale: true });
    store.set(suspendedAtom, Date.now());

    const snapshots: Array<{
      interfaceName?: string;
      generation?: number;
      data: Record<string, unknown>;
    }> = [];
    const unsubscribe = store.sub(suspendedAtom, () => {
      if (!store.get(suspendedAtom)) {
        snapshots.push({
          interfaceName: store.get(configAtom).interface?.name,
          generation: store.get(configAtom).window?.generation,
          data: store.get(gameDataAtom),
        });
      }
    });

    update({
      config: {
        interface: { name: 'ColdInterface' },
        window: { generation: 2, size: [700, 500] },
      } as Config,
      data: { fresh: true },
      static_data: { catalog: 'ready' },
    } as unknown as UpdatePayload);
    unsubscribe();

    expect(snapshots).toEqual([
      {
        interfaceName: 'ColdInterface',
        generation: 2,
        data: { fresh: true },
      },
    ]);
    expect(store.get(gameStaticDataAtom)).toEqual({ catalog: 'ready' });
  });

  test('keeps a cold interface suspended until its module is prepared', async () => {
    let finishPreparation: (() => void) | undefined;
    registerInterfacePreparer(
      () =>
        new Promise<void>((resolve) => {
          finishPreparation = resolve;
        }),
    );

    update({
      config: {
        interface: { name: 'ColdInterface' },
        window: { generation: 3, size: [700, 500] },
      } as Config,
      data: { fresh: true },
      static_data: {},
    } as unknown as UpdatePayload);

    expect(Boolean(store.get(suspendedAtom))).toBeTrue();
    finishPreparation?.();
    await Promise.resolve();
    expect(store.get(suspendedAtom)).toBeFalse();
  });

  test('applies slim pushes while the opening snapshot is preparing', async () => {
    let finishPreparation: (() => void) | undefined;
    registerInterfacePreparer(
      () =>
        new Promise<void>((resolve) => {
          finishPreparation = resolve;
        }),
    );
    update({
      config: {
        interface: { name: 'ColdInterface' },
        window: { generation: 6 },
      },
      data: { old: true },
      static_data: { catalog: 'ready' },
    } as unknown as UpdatePayload);
    const config = { status: 2, title: 'Updated', refreshing: 0, mapZLevel: 1 };
    update({ config, data: { fresh: true } } as unknown as UpdatePayload);
    update({ config } as unknown as UpdatePayload);
    expect(Boolean(store.get(suspendedAtom))).toBeTrue();
    finishPreparation?.();
    await Promise.resolve();
    expect(store.get(suspendedAtom)).toBeFalse();
    expect(store.get(configAtom)).toMatchObject({
      ...config,
      interface: { name: 'ColdInterface' },
      window: { generation: 6 },
    });
    expect(store.get(backendStateAtom).data).toEqual({
      catalog: 'ready',
      fresh: true,
    });
  });

  test('a delayed full snapshot cannot reopen a dismissed native window', () => {
    const full = (generation: number) =>
      ({
        config: {
          interface: { name: 'LateChoices' },
          window: { generation, size: [300, 660] },
        },
        data: { jobs: [generation] },
      }) as unknown as UpdatePayload;
    update(full(4));
    store.set(suspendedAtom, Date.now());
    store.set(gameDataAtom, {});
    update(full(4));
    expect(store.get(gameDataAtom)).toEqual({});
    expect(Boolean(store.get(suspendedAtom))).toBeTrue();
    update(full(5));
    update(full(4));
    expect(store.get(suspendedAtom)).toBeFalse();
    expect(store.get(gameDataAtom)).toEqual({ jobs: [5] });
  });

  test('a slim push alone cannot wake a released shell', () => {
    update({ config: { status: 2 } } as unknown as UpdatePayload);
    expect(Boolean(store.get(suspendedAtom))).toBeTrue();
  });

  test('does not resume a superseded cold interface', async () => {
    const resolvers = new Map<string, () => void>();
    registerInterfacePreparer(
      (name) =>
        new Promise<void>((resolve) => {
          resolvers.set(name, resolve);
        }),
    );

    const coldUpdate = (name: string, generation: number) =>
      update({
        config: {
          interface: { name },
          window: { generation, size: [700, 500] },
        } as Config,
        data: { name },
        static_data: {},
      } as unknown as UpdatePayload);

    coldUpdate('FirstInterface', 4);
    coldUpdate('SecondInterface', 5);
    resolvers.get('FirstInterface')?.();
    await Promise.resolve();
    expect(Boolean(store.get(suspendedAtom))).toBeTrue();
    expect(store.get(configAtom).interface?.name).toBe('SecondInterface');

    resolvers.get('SecondInterface')?.();
    await Promise.resolve();
    expect(store.get(suspendedAtom)).toBeFalse();
  });
});

describe('data replacement', () => {
  const push = (payload: Record<string, unknown>) =>
    update({
      config: {
        interface: { name: 'SameInterface' },
        window: { generation: 9, size: [400, 400] },
      } as Config,
      ...payload,
    } as unknown as UpdatePayload);

  test('a key the server stops sending disappears', () => {
    push({ data: { a: 1, b: 2 }, static_data: { s: 1 } });
    push({ data: { a: 3 } });
    expect(store.get(gameDataAtom)).toEqual({ a: 3 });
    // A push without static data keeps the static block.
    expect(store.get(gameStaticDataAtom)).toEqual({ s: 1 });
  });

  test('a payload without data keeps the previous data', () => {
    push({ data: { a: 1 } });
    push({});
    expect(store.get(gameDataAtom)).toEqual({ a: 1 });
  });

  test('dynamic data wins over static data on a shared key', () => {
    push({ data: { k: 'dynamic' }, static_data: { k: 'static', s: 1 } });
    expect(store.get(backendStateAtom).data).toEqual({ k: 'dynamic', s: 1 });
  });
});
