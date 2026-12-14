import { UI_INTERACTIVE } from '../../constants';
import { prepareWindowGeometry } from '../../drag';
import { focusWindow } from '../../focus';
import { profileTransition } from '../../profiling/transitions';
import { hasRevealed } from '../../reveal';
import { measureOpen, type NavigationStamp, trackOpen } from '../latency';
import { awaitSnapshot, installSnapshotAtom } from '../snapshot';
import { configAtom, store, suspendedAtom, suspendingAtom } from '../store';
import type { Config } from '../types';
import { resume } from './update';

type Standby = { generation: number; layout: string; scale: 0 | 1 };
type Route = 'late_join' | 'character_setup' | 'game_options';
let standby: Standby | undefined;

// Only offer the next acquisition. The server remains the source of all
// character data, job decisions, permissions and publication revisions.
export function reserveShell(offer: Standby) {
  delete Byond.lobbyShell;
  if (
    !Number.isSafeInteger(offer?.generation) ||
    offer.generation <= (store.get(configAtom).window?.generation ?? 0) ||
    offer.generation <= (standby?.generation ?? 0)
  )
    return;
  standby = offer;
}

// Revocation can arrive before the user ever activated an offer.
export function retireShell(generation?: number) {
  if (
    Byond.lobbyShell &&
    generation !== undefined &&
    Byond.lobbyShell.generation <= generation
  )
    delete Byond.lobbyShell;
  if (standby && generation !== undefined && standby.generation <= generation)
    standby = undefined;
}

export function openShell(
  intent: Route | (NavigationStamp & { route: Route }),
) {
  const route = typeof intent === 'string' ? intent : intent?.route;
  const jobs = route === 'late_join';
  if (
    (!jobs && route !== 'character_setup' && route !== 'game_options') ||
    Byond.windowId !== (jobs ? 'tgui-window-2' : 'tgui-window-1') ||
    store.get(suspendingAtom)
  )
    return;
  if (Byond.lobbyShell) reserveShell(Byond.lobbyShell);
  const name = jobs ? 'LateChoices' : 'PreferencesMenu';
  const previous = store.get(configAtom);
  if (!store.get(suspendedAtom)) {
    if (previous.interface?.name === name) {
      const generation = previous.window?.generation;
      if (generation && typeof intent !== 'string') {
        trackOpen(generation, intent);
        if (hasRevealed(generation)) measureOpen(generation);
      }
      focusWindow();
    }
    return;
  }
  if (!standby || standby.generation <= (previous.window?.generation ?? 0))
    return;
  const { generation, scale, layout } = standby;
  if (typeof intent !== 'string') trackOpen(generation, intent);
  standby = undefined;
  const options = route === 'game_options';
  const config: Config = {
    title: jobs ? 'Join Game' : options ? 'Game Preferences' : 'Preferences',
    opening: 1,
    early_shell: options ? 0 : 1,
    interface: { name, layout },
    refreshing: 0,
    // Enable local job search. sendAct blocks gameplay until opening clears.
    status: UI_INTERACTIVE,
    window: {
      generation,
      key: `${name}-main`,
      native_shell: 1,
      prewarmed: 1,
      scale,
      locked: 0,
      fancy: 1,
      size: jobs ? [300, 660] : options ? [560, 520] : [1500, 900],
    },
    map: '',
    mapZLevel: 1,
    mapInfo: { maxx: 0, maxy: 0 },
    client: { ckey: '', address: '', computer_id: '', chatlog_token: '' },
    user: { name: '', observer: 0 },
  };
  // A local view never advances the server revision cursor.
  store.set(installSnapshotAtom, { config });
  awaitSnapshot(store, generation, (generation) =>
    Byond.sendMessage('snapshot/resync', { generation }),
  );
  prepareWindowGeometry(config.window.key);
  resume({ config });
  store.set(suspendedAtom, false);
  profileTransition('session-open', {
    next_interface: name,
    next_generation: generation,
  });
}
