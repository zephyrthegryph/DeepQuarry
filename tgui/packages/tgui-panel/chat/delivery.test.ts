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
        sequence: 0,
        content: { html: '<span class="notice">queued hello</span>' },
      }),
    );
    // No options handed over: with the chat settings gone (fonts, limits, highlights, timestamps), the renderer's own defaults carry it.
    const root = document.createElement('div');
    document.body.appendChild(root);
    // A new profile has no stored page to migrate and has not clicked a tab.
    chatRenderer.mount(root);
    chatRenderer.onStateLoaded();
    expect(root.textContent).toContain('queued hello');
    // Once ready it shows at once.
    chatMessage(
      JSON.stringify({
        sequence: 1,
        content: { type: 'info', html: '<span>live hello</span>' },
      }),
    );
    expect(root.textContent).toContain('live hello');
    expect(mainPage.isMain).toBe(true);
  });

  it('keeps rendering after the stored options arrive, with no setting for limits, highlights or timestamps', () => {
    chatRenderer.setChatOptions(true, 10000, {}, null, false, '', {});
    const root = document.createElement('div');
    document.body.appendChild(root);
    chatRenderer.changePage(mainPage);
    chatRenderer.mount(root);
    chatMessage(
      JSON.stringify({
        sequence: 3,
        content: { type: 'info', html: '<span>after options</span>' },
      }),
    );
    expect(root.textContent).toContain('after options');
    // No timestamp is prepended and no highlight is applied.
    expect(root.textContent).not.toMatch(/\[\d\d:\d\d\]/);
    expect(root.querySelector('.Chat__highlight')).toBeNull();
  });
});
