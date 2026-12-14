import { awaitSnapshot } from '../snapshot';
import { configAtom, store } from '../store';

export function ping(payload?: { generation?: number }): void {
  Byond.sendMessage('ping/reply');
  const generation = payload?.generation;
  if (
    generation &&
    generation > (store.get(configAtom).window?.generation ?? 0)
  )
    awaitSnapshot(store, generation, (generation) =>
      Byond.sendMessage('snapshot/resync', { generation }),
    );
}
