import { afterEach, expect, it } from 'bun:test';
import { globalEvents, KeyEvent } from 'tgui-core/events';
import {
  acquireHotKey,
  releaseHotKey,
  setupHotKeys,
  startKeyPassthrough,
  stopKeyPassthrough,
} from './hotkeys';

const byond = Byond as any;
const saved = { command: byond.command, winget: byond.winget };
afterEach(() => {
  stopKeyPassthrough();
  Object.assign(byond, saved);
});

function key(type: 'keydown' | 'keyup', code: number, prevented = false) {
  const event = new KeyboardEvent(type, { keyCode: code, cancelable: true });
  if (prevented) event.preventDefault();
  globalEvents.emit('key', new KeyEvent(event, type));
}

it('releases macro commands once on focus loss, even without a browser keyup', async () => {
  const commands: string[] = [];
  byond.command = (command: string) => commands.push(command);
  byond.winget = async (id: string | null) =>
    id === null
      ? 'map'
      : {
          'map.down.name': '"W"',
          'map.down.command': '"KeyDown North"',
          'map.up.name': '"W+UP"',
          'map.up.command': '"KeyUp North"',
          'map.once.name': '"Z"',
          'map.once.command': '"one-shot"',
        };
  setupHotKeys();
  await new Promise((resolve) => setTimeout(resolve, 0));
  key('keydown', 87);
  key('keydown', 87);
  key('keydown', 90);
  globalEvents.emit('input-focus');
  window.dispatchEvent(new Event('blur'));
  key('keyup', 87);
  expect(commands).toEqual(['KeyDown North', 'one-shot', 'KeyUp North']);
  key('keydown', 87);
  window.dispatchEvent(new Event('blur'));
  expect(commands.slice(-2)).toEqual(['KeyDown North', 'KeyUp North']);
});

it('a locked key or consumed release cannot strand a forwarded press', () => {
  const commands: string[] = [];
  byond.command = (command: string) => commands.push(command);
  startKeyPassthrough();
  key('keydown', 65);
  acquireHotKey(65);
  try {
    key('keyup', 65, true);
  } finally {
    releaseHotKey(65);
  }
  key('keydown', 68);
  stopKeyPassthrough();
  expect(commands).toEqual([
    'KeyDown "A"',
    'KeyUp "A"',
    'KeyDown "D"',
    'KeyUp "D"',
  ]);
});
