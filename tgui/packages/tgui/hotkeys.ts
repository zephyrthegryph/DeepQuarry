// This is REQUIRED until we have SSinput!
import { globalEvents, type KeyEvent } from 'tgui-core/events';
import * as keycodes from 'tgui-core/keycodes';

// BYOND macros, in `key: command` format.
const byondMacros: Record<string, string> = {};

// Default set of acquired keys, which will not be sent to BYOND.
const hotKeysAcquired = [
  keycodes.KEY_ENTER,
  keycodes.KEY_SPACE,
  keycodes.KEY_TAB,
  keycodes.KEY_CTRL,
  keycodes.KEY_SHIFT,
  keycodes.KEY_UP,
  keycodes.KEY_DOWN,
  keycodes.KEY_LEFT,
  keycodes.KEY_RIGHT,
  keycodes.KEY_F5,
];

// Pair each forwarded press with the command that was bound at that
// instant. A one-shot macro has no release, but still suppresses repeats.
const held = new Map<string, string | undefined>();
const releasedOnBlur = new Set<string>();

// Custom listeners for key events
const keyListeners: ((key: KeyEvent) => void)[] = [];

/**
 * Converts a browser keycode to BYOND keycode.
 */
function keyCodeToByond(keyCode: number) {
  if (keyCode === 16) return 'Shift';
  if (keyCode === 17) return 'Ctrl';
  if (keyCode === 18) return 'Alt';
  if (keyCode === 33) return 'Northeast';
  if (keyCode === 34) return 'Southeast';
  if (keyCode === 35) return 'Southwest';
  if (keyCode === 36) return 'Northwest';
  if (keyCode === 37) return 'West';
  if (keyCode === 38) return 'North';
  if (keyCode === 39) return 'East';
  if (keyCode === 40) return 'South';
  if (keyCode === 45) return 'Insert';
  if (keyCode === 46) return 'Delete';

  if ((keyCode >= 48 && keyCode <= 57) || (keyCode >= 65 && keyCode <= 90)) {
    return String.fromCharCode(keyCode);
  }
  if (keyCode >= 96 && keyCode <= 105) {
    return `Numpad${keyCode - 96}`;
  }
  if (keyCode >= 112 && keyCode <= 123) {
    return `F${keyCode - 111}`;
  }
  if (keyCode === 188) return ',';
  if (keyCode === 189) return '-';
  if (keyCode === 190) return '.';
}

/**
 * Keyboard passthrough logic. This allows you to keep doing things
 * in game while the browser window is focused.
 */
function handlePassthrough(key: KeyEvent) {
  // Fitted panes have no close button. Respect the configured macro after
  // controls and floating windows have had first refusal.
  if (key.code === keycodes.KEY_ESCAPE) {
    if (
      key.isDown() &&
      !key.repeat &&
      !key.event.repeat &&
      !key.hasModifierKeys() &&
      !key.event.defaultPrevented &&
      !hotKeysAcquired.includes(key.code)
    ) {
      const command = byondMacros.ESCAPE ?? byondMacros.Escape;
      if (command) {
        key.event.preventDefault();
        Byond.command(command);
      }
    }
    return;
  }
  const code = keyCodeToByond(key.code);
  // Focus and modal controls can consume the release of a press already
  // forwarded to the game. Release it before applying key-down filters.
  if (key.isUp()) {
    if (!code || releasedOnBlur.delete(code)) return;
    const release = held.get(code);
    if (held.delete(code)) {
      if (release) Byond.command(release);
    } else if (
      !key.event.defaultPrevented &&
      !hotKeysAcquired.includes(key.code)
    ) {
      // A native map press can end over a browser.
      const macro = byondMacros[`${code}+UP`];
      if (macro) Byond.command(macro);
    }
    return;
  }
  if (!code || key.event.repeat || held.has(code)) return;
  releasedOnBlur.delete(code);
  const keyString = String(key);
  // In addition to F5, support reloading with Ctrl+R and Ctrl+F5
  if (keyString === 'Ctrl+F5' || keyString === 'Ctrl+R') {
    location.reload();
    return;
  }
  // Prevent passthrough on Ctrl+F
  if (keyString === 'Ctrl+F') {
    return;
  }
  const chord = [
    key.event.ctrlKey && 'CTRL',
    key.event.altKey && 'ALT',
    key.event.shiftKey && 'SHIFT',
    code.toUpperCase(),
  ].filter(Boolean).join('+');
  const modified = chord.includes('+') && !!byondMacros[chord];
  // Plain arrows belong to the browser. Explicitly bound chords can use
  // them unless a control acquired the key or consumed this event.
  const reserved = modified && key.code >= 37 && key.code <= 40 ? 1 : 0;
  if (
    key.event.defaultPrevented ||
    key.isModifierKey() ||
    hotKeysAcquired.filter((k) => k === key.code).length > reserved
  ) {
    return;
  }
  const binding = modified ? chord : code;
  const macro = byondMacros[binding];
  if (modified) key.event.preventDefault();
  const { verbParamsFn, keyDownVerb, keyUpVerb } = keyPassthroughConfig;
  held.set(
    code,
    byondMacros[`${binding}+UP`] ||
      (macro ? undefined : verbParamsFn(keyUpVerb, code)),
  );
  Byond.command(macro || verbParamsFn(keyDownVerb, code));
}

/**
 * Acquires a lock on the hotkey, which prevents it from being
 * passed through to BYOND.
 */
export function acquireHotKey(keyCode: number) {
  hotKeysAcquired.push(keyCode);
}

/**
 * Makes the hotkey available to BYOND again.
 */
export function releaseHotKey(keyCode: number) {
  const index = hotKeysAcquired.indexOf(keyCode);
  if (index >= 0) {
    hotKeysAcquired.splice(index, 1);
  }
}

export function releaseHeldKeys() {
  for (const [code, release] of held) {
    held.delete(code);
    releasedOnBlur.add(code);
    if (release) Byond.command(release);
  }
}

type ByondSkinMacro = {
  command: string;
  name: string;
};

let keyPassthroughConfig: KeyPassthroughConfig = {
  keyDownVerb: 'KeyDown',
  keyUpVerb: 'KeyUp',
  verbParamsFn: (verb, keyCode) => `${verb} "${keyCode}"`,
};

export type KeyPassthroughConfig = {
  keyUpVerb: string;
  keyDownVerb: string;
  verbParamsFn: (verb: string, keyCode: string) => string;
};

export function setupHotKeys(config?: KeyPassthroughConfig) {
  if (config) {
    keyPassthroughConfig = config;
  }
  // Read macros
  Byond.winget(null, 'macros').then((data: string) => {
    const separated = data.split(';');

    const promises: Promise<any>[] = [];
    for (const set of separated) {
      promises.push(Byond.winget(`${set}.*`));
    }

    Promise.all(promises).then((sets: Record<string, string>[]) => {
      // Group each macro by ref
      const groupedByRef: Record<string, ByondSkinMacro> = {};
      for (const set of sets) {
        for (const key of Object.keys(set)) {
          const keyPath = key.split('.');
          const ref = keyPath[1];
          const prop = keyPath[2];

          if (ref && prop) {
            // This piece of code imperatively adds each property to a
            // ByondSkinMacro object in the order we meet it, which is hard
            // to express safely in typescript.
            if (!groupedByRef[ref]) {
              groupedByRef[ref] = {} as any;
            }
            groupedByRef[ref][prop] = set[key];
          }
        }
      }

      // Insert macros
      const escapedQuotRegex = /\\"/g;

      function unEscape(str: string) {
        return str.substring(1, str.length - 1).replace(escapedQuotRegex, '"');
      }

      for (const ref of Object.keys(groupedByRef)) {
        const macro = groupedByRef[ref];
        const byondKeyName = unEscape(macro.name);
        byondMacros[byondKeyName] = unEscape(macro.command);
      }
    });
  });

  startKeyPassthrough();
}

let listening = false;

export function startKeyPassthrough() {
  if (listening) return;
  listening = true;
  globalEvents.on('key', keyEvent);
  globalEvents.on('input-focus', releaseHeldKeys);
  globalEvents.on('window-blur', releaseHeldKeys);
  // Core may defer or ignore focus changes when moving between WebViews.
  window.addEventListener('blur', releaseHeldKeys);
  window.addEventListener('pagehide', releaseHeldKeys);
}

export function stopKeyPassthrough() {
  if (!listening) return;
  listening = false;
  globalEvents.off('key', keyEvent);
  globalEvents.off('input-focus', releaseHeldKeys);
  globalEvents.off('window-blur', releaseHeldKeys);
  window.removeEventListener('blur', releaseHeldKeys);
  window.removeEventListener('pagehide', releaseHeldKeys);
  releaseHeldKeys();
}

function keyEvent(key: KeyEvent) {
  for (const keyListener of keyListeners) {
    keyListener(key);
  }
  handlePassthrough(key);
}

/**
 * Registers for any key events, such as key down or key up.
 * This should be preferred over directly connecting to keydown/keyup
 * as it lets tgui prevent the key from reaching BYOND.
 *
 * If using in a component, prefer KeyListener, which automatically handles
 * stopping listening when unmounting.
 *
 * @param callback The function to call whenever a key event occurs
 * @returns A callback to stop listening
 */
export function listenForKeyEvents(callback: (key: KeyEvent) => void) {
  keyListeners.push(callback);

  let removed = false;

  return () => {
    if (removed) {
      return;
    }

    removed = true;
    keyListeners.splice(keyListeners.indexOf(callback), 1);
  };
}
