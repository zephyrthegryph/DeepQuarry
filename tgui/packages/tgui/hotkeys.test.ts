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
          'map.escape.name': '"ESCAPE"',
          'map.escape.command': '".escape-menu"',
          'map.down.name': '"W"',
          'map.down.command': '"KeyDown North"',
          'map.up.name': '"W+UP"',
          'map.up.command': '"KeyUp North"',
          'map.once.name': '"Z"',
          'map.once.command': '"one-shot"',
        };
  setupHotKeys();
  await new Promise((resolve) => setTimeout(resolve, 0));
  key('keydown', 27, true);
  key('keyup', 27);
  key('keydown', 27);
  key('keyup', 27);
  expect(commands.splice(0)).toEqual(['.escape-menu']);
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

it('forwards pixel shifts without also walking or sending a bare release', async () => {
  const commands: string[] = [];
  byond.command = (command: string) => commands.push(command);
  byond.winget = async (id: string | null) =>
    id === null ? 'map' : {
      'map.shift.name': '"CTRL+SHIFT+W"',
      'map.shift.command': '"shiftnorth"',
      'map.arrow.name': '"CTRL+SHIFT+NORTH"',
      'map.arrow.command': '"shiftnorth"',
    };
  setupHotKeys();
  await new Promise((resolve) => setTimeout(resolve, 0));
  for (const keyCode of [87, 38]) {
    const event = new KeyboardEvent('keydown', {
      keyCode, ctrlKey: true, shiftKey: true, cancelable: true,
    });
    globalEvents.emit('key', new KeyEvent(event, 'keydown'));
    key('keyup', keyCode);
  }
  expect(commands).toEqual(['shiftnorth', 'shiftnorth']);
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
