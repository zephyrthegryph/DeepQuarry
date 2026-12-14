// The live feed is usable as soon as the panel mounts, even when storage never answers.
import './../column/requireContext.testing';
import { describe, expect, it } from 'bun:test';
import { mainPage } from './atoms';
import { createMessage } from './model';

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
    // The archive can arrive after the live feed. Rebuilding the tab must
    // preserve the same oldest-to-newest order as the visible DOM.
    chatRenderer.processBatch(
      [createMessage({ type: 'info', html: '<span>earlier line</span>' })],
      { prepend: true },
    );
    chatRenderer.changePage(mainPage);
    expect(root.textContent).toMatch(/earlier line.*queued hello.*live hello/s);
  });

  it('keeps rendering after the stored options arrive, with no setting for limits, highlights or timestamps', () => {
    chatRenderer.setChatOptions(true, 10000, {}, null, false, '', {});
    const root = document.createElement('div');
    document.body.appendChild(root);
    chatRenderer.changePage(mainPage);
    chatRenderer.mount(root);
    chatMessage(
      JSON.stringify({
        sequence: 2,
        content: { type: 'info', html: '<span>after options</span>' },
      }),
    );
    expect(root.textContent).toContain('after options');
    // No timestamp is prepended and no highlight is applied.
    expect(root.textContent).not.toMatch(/\[\d\d:\d\d\]/);
    expect(root.querySelector('.Chat__highlight')).toBeNull();
  });
});
