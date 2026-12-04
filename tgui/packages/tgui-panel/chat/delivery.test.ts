// A message from the server (chatMessage) shows in the Main tab: the renderer, mounted and loaded with the Main page, puts it in the chat box.
import './../column/requireContext.testing';
import { describe, expect, it } from 'bun:test';
import { mainPage } from './atoms';

const { chatMessage } = await import('./handlers');
const { chatRenderer } = await import('./renderer');

describe('chat message delivery', () => {
  it('shows a server message in the Main tab, and one that arrived before the chat was ready', async () => {
    // Before the chat is ready the message waits in the queue.
    chatMessage(
      JSON.stringify({
        sequence: 1,
        content: { type: 'info', html: '<span>queued hello</span>' },
      }),
    );
    // The limits the chat starts with (use-chat-persistence.ts hands them over once the settings load).
    chatRenderer.setVisualChatLimits(
      2500,
      5,
      5,
      true,
      10000,
      {},
      null,
      false,
      false,
      false,
      '#909090',
      false,
      '',
      {},
    );
    const root = document.createElement('div');
    document.body.appendChild(root);
    chatRenderer.changePage(mainPage);
    chatRenderer.mount(root);
    chatRenderer.onStateLoaded();
    expect(root.textContent).toContain('queued hello');
    // Once ready it shows at once.
    chatMessage(
      JSON.stringify({
        sequence: 2,
        content: { type: 'info', html: '<span>live hello</span>' },
      }),
    );
    expect(root.textContent).toContain('live hello');
    expect(mainPage.isMain).toBe(true);
  });
});
