import { DOCK_SAVE_MAX, parseSaved } from '../column/model';

/**
 * Only layout text lives here. A change that hasn't reached DM yet survives
 * an immediate page refresh. A newer preference from another client wins.
 * Reading synchronously avoids replacing a layout after a drag has started.
 */
export class LayoutPreference {
  private key?: string;
  private last?: string;

  constructor(
    scope: unknown,
    private readonly baseline: string,
  ) {
    if (typeof scope === 'string' && /^[a-f0-9]{32}$/i.test(scope)) {
      this.key = `fluff-column-${scope}`;
    }
  }

  restore() {
    const saved = parseSaved(this.baseline);
    if (!this.key) return saved;
    try {
      const raw = window.localStorage.getItem(this.key);
      if (!raw || raw.length > 6 * DOCK_SAVE_MAX) return saved;
      const row = JSON.parse(raw);
      if (
        row?.baseline !== this.baseline ||
        typeof row.layout !== 'string' ||
        row.layout.length > DOCK_SAVE_MAX
      )
        return saved;
      const local = parseSaved(row.layout);
      for (const [iface, place] of Object.entries(local)) {
        // Native windows are explicit. A stale placement cannot pop one out.
        if (Object.hasOwn(saved, iface)) place.dock = saved[iface].dock;
      }
      return { ...saved, ...local };
    } catch {
      return saved;
    }
  }

  remember(layout: string) {
    if (!this.key || this.last === layout || layout.length > DOCK_SAVE_MAX)
      return;
    try {
      window.localStorage.setItem(
        this.key,
        JSON.stringify({ baseline: this.baseline, layout }),
      );
      this.last = layout;
    } catch {
      // Blocked browser storage leaves the in-memory layout and DM sync intact.
    }
  }
}
