import { storage } from 'common/storage';
import { useEffect, useState } from 'react';

/** The theme name windows pass to <Window theme=...>; styles/themes/console.scss. */
export const CONSOLE_THEME = 'console';

/** Every theme that has a stylesheet in styles/themes (consoleTheme.test.ts keeps this equal to the directory). */
export const WINDOW_THEMES: readonly string[] = [
  'abductor',
  'abstract',
  'admin',
  'algae',
  'bingle',
  'cardtable',
  'console',
  'crtsoul',
  'hackerman',
  'malfunction',
  'neutral',
  'ntos',
  'nuclear',
  'paper',
  'retro',
  'spookyconsole',
  'syndicate',
  'wizard',
];

/** The theme a window is drawn in: its own when it names one with a stylesheet, the console look otherwise (no name, '' or a name nothing styles). */
export function resolveTheme(theme?: string | null): string {
  // The render preview's ?theme= (tgui/packages/tgui/preview) draws every window in one theme.
  const forced = (globalThis as any).__TGUI_PREVIEW_THEME__;
  if (forced) return forced;
  return theme && WINDOW_THEMES.includes(theme) ? theme : CONSOLE_THEME;
}

/** Preserve the old lobby mute for clients that have not set an intensity yet. */
export const SCANLINES_DISABLED_KEY = 'lobby-filter-disabled';

export type ConsoleSetting = 'crt-strength' | 'menu-volume' | 'ui-volume';

export function consolePercent(value: unknown, muted: unknown) {
  return typeof value === 'number' && Number.isFinite(value)
    ? Math.min(100, Math.max(0, value))
    : muted
      ? 0
      : 100;
}

// A floating window and the docked column have independent React roots.
export function useConsoleSetting(key: ConsoleSetting) {
  const [value, setValue] = useState<number>();
  useEffect(() => {
    let revision = 0;
    const change = (next: unknown) => {
      revision++;
      setValue(consolePercent(next, false));
    };
    const load = async () => {
      const request = ++revision;
      const legacy =
        key === 'crt-strength'
          ? SCANLINES_DISABLED_KEY
          : 'lobby-audio-disabled';
      try {
        const [saved, muted] = await Promise.all([
          storage.get(key),
          storage.get(legacy),
        ]);
        if (revision === request) change(consolePercent(saved, muted));
      } catch {
        if (revision === request) change(100);
      }
    };
    const receive = (e: Event) => change((e as CustomEvent).detail);
    const channel =
      typeof BroadcastChannel === 'function' ? new BroadcastChannel(key) : null;
    if (channel) channel.onmessage = (e) => change(e.data);
    window.addEventListener(key, receive);
    window.addEventListener('focus', load);
    void load();
    return () => {
      revision++;
      channel?.close();
      window.removeEventListener(key, receive);
      window.removeEventListener('focus', load);
    };
  }, [key]);
  return [
    value,
    (next: number) => {
      window.dispatchEvent(new CustomEvent(key, { detail: next }));
      void storage.set(key, next);
      if (typeof BroadcastChannel === 'function') {
        const channel = new BroadcastChannel(key);
        channel.postMessage(next);
        channel.close();
      }
    },
  ] as const;
}

export function useConsoleScanlines(_theme?: string): void {
  const [strength] = useConsoleSetting('crt-strength');
  useEffect(() => {
    const style = document.documentElement.style;
    style.setProperty('--crt-intensity', String((strength ?? 100) / 100));
    return () => {
      style.removeProperty('--crt-intensity');
    };
  }, [strength]);
}
