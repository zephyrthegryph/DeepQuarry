import { beforeEach, describe, expect, it } from 'bun:test';
import { gameDataAtom, store } from 'tgui/events/store';
import { createPreviewFrames, PREVIEW_RESEND_REPEAT_MS } from './previewFrames';

let stream = createPreviewFrames();
beforeEach(() => {
  stream = createPreviewFrames();
});

describe('preview frames', () => {
  it('keeps the frames of a message and the version they came with', () => {
    expect(
      stream.takePreviewFrames({
        character_preview_version: 4,
        character_preview_assets: { south: 'abc', bg: 'def' },
      }),
    ).toBe(true);
    expect(stream.heldPreviewFrames().south).toBe('abc');
    expect(stream.heldPreviewVersion()).toBe(4);
  });

  it('keeps the frames when a frameless message follows before any render', () => {
    // The two messages a window drains at once: the render only ever sees the last one.
    const unsubscribe = store.sub(gameDataAtom, () =>
      stream.takePreviewFrames(store.get(gameDataAtom)),
    );
    store.set(gameDataAtom, {
      character_preview_version: 2,
      character_preview_assets: { south: 'abc' },
    });
    store.set(gameDataAtom, { character_preview_version: 2 });
    unsubscribe();
    expect(stream.heldPreviewFrames().south).toBe('abc');
    expect(stream.previewResendDue(Date.now())).toBe(false);
  });

  it('asks again for a version it never received, once per interval', () => {
    stream.takePreviewFrames({ character_preview_version: 3 });
    expect(stream.previewResendDue(1000)).toBe(true);
    expect(stream.previewResendDue(1500)).toBe(false);
    expect(stream.previewResendDue(1000 + PREVIEW_RESEND_REPEAT_MS)).toBe(true);
    stream.takePreviewFrames({
      character_preview_version: 3,
      character_preview_assets: { south: 'x' },
    });
    expect(stream.previewResendDue(99999)).toBe(false);
  });
  it('isolates owners, ignores stale renders and holds the last good preview while missing frames are retried', () => {
    const second = createPreviewFrames();
    stream.takePreviewFrames({
      character_preview_version: 5,
      character_preview_assets: { south: 'latest' },
    });
    stream.takePreviewFrames({
      character_preview_version: 6,
      character_preview_assets: {},
    });
    stream.takePreviewFrames({
      character_preview_version: 4,
      character_preview_assets: { south: 'stale' },
    });
    expect(stream.heldPreviewFrames().south).toBe('latest');
    expect(stream.previewResendDue(1200)).toBe(true);
    expect(second.heldPreviewFrames().south).toBeUndefined();
    expect(second.previewResendDue(1200)).toBe(false);
  });
});
