import { beforeEach, describe, expect, it } from 'bun:test';
import { gameDataAtom, store } from 'tgui/events/store';
import {
  heldPreviewFrames,
  heldPreviewVersion,
  PREVIEW_RESEND_REPEAT_MS,
  previewResendDue,
  resetPreviewFrames,
  takePreviewFrames,
} from './previewFrames';

beforeEach(() => resetPreviewFrames());

describe('preview frames', () => {
  it('keeps the frames of a message and the version they came with', () => {
    expect(
      takePreviewFrames({
        character_preview_version: 4,
        character_preview_assets: { south: 'abc', bg: 'def' },
      }),
    ).toBe(true);
    expect(heldPreviewFrames().south).toBe('abc');
    expect(heldPreviewVersion()).toBe(4);
  });

  it('keeps the frames when a frameless message follows before any render', () => {
    // The two messages a window drains at once: the render only ever sees the last one.
    const unsubscribe = store.sub(gameDataAtom, () =>
      takePreviewFrames(store.get(gameDataAtom)),
    );
    store.set(gameDataAtom, {
      character_preview_version: 2,
      character_preview_assets: { south: 'abc' },
    });
    store.set(gameDataAtom, { character_preview_version: 2 });
    unsubscribe();
    expect(heldPreviewFrames().south).toBe('abc');
    expect(previewResendDue(Date.now())).toBe(false);
  });

  it('asks again for a version it never received, once per interval', () => {
    takePreviewFrames({ character_preview_version: 3 });
    expect(previewResendDue(1000)).toBe(true);
    expect(previewResendDue(1500)).toBe(false);
    expect(previewResendDue(1000 + PREVIEW_RESEND_REPEAT_MS)).toBe(true);
    takePreviewFrames({
      character_preview_version: 3,
      character_preview_assets: { south: 'x' },
    });
    expect(previewResendDue(99999)).toBe(false);
  });
});
