// The character preview's frames as the window holds them.
//
// The server ships the base-64 frames only with the push that follows a new render (it marks them sent
// once every open window had that push), and the very next push, a tick later, carries none. The page used
// to copy the frames out of `data` while rendering, so when a window drained its queued messages in one go
// (a window still loading when the render landed gets both at once) React rendered only the last, frameless
// one and the frames were never kept: an empty preview. The frames are now taken from every message as it is
// stored (takePreviewFrames, from a store subscription), and a window that holds fewer frames than the
// server's version asks for them again (previewResendDue -> the `resend_preview` op).

import { createLogger } from '../../../logging';
import type { CharacterPreviewAssets } from './types';

const logger = createLogger('prefs.preview');

/// How long a window waits for the frames of a version it has seen before it asks for them again.
export const PREVIEW_RESEND_AFTER_MS = 400;
/// The least time between two asks for the same version.
export const PREVIEW_RESEND_REPEAT_MS = 3000;

type PreviewPayload = {
  character_preview_assets?: CharacterPreviewAssets | null;
  character_preview_version?: number;
};

// One frame stream per mounted character. A second embedded editor may share this document.
export const createPreviewFrames = () => {
  let frames: CharacterPreviewAssets = {};
  /// The server version of the frames held (0: none).
  let heldVersion = 0;
  /// The newest version any message announced.
  let announcedVersion = 0;
  let askedVersion = 0;
  let askedAt = 0;

  const heldPreviewFrames = (): CharacterPreviewAssets => frames;
  const heldPreviewVersion = (): number => heldVersion;

  /// Keeps the frames a message carries (and notes the version it announces). True when new frames were kept.
  const takePreviewFrames = (data: PreviewPayload | undefined): boolean => {
    if (!data) return false;
    if (typeof data.character_preview_version === 'number') {
      if (data.character_preview_version < announcedVersion) return false;
      announcedVersion = data.character_preview_version;
    }
    const assets = data.character_preview_assets;
    if (
      !assets ||
      assets === frames ||
      !(assets.south || assets.east || assets.west || assets.north)
    )
      return false;
    frames = assets;
    heldVersion = data.character_preview_version ?? announcedVersion;
    const lengths = Object.entries(assets)
      .map(([key, value]) => `${key}=${value ? value.length : 0}`)
      .join(' ');
    logger.info(
      `frames kept: version ${heldVersion}, base64 lengths ${lengths}`,
    );
    return true;
  };

  /// True when the server announced a version this window holds no frames for, and has waited long enough.
  const previewResendDue = (now: number): boolean => {
    if (announcedVersion === 0 || heldVersion === announcedVersion)
      return false;
    if (
      askedVersion === announcedVersion &&
      now - askedAt < PREVIEW_RESEND_REPEAT_MS
    ) {
      return false;
    }
    askedVersion = announcedVersion;
    askedAt = now;
    logger.info(
      `frames missing: held version ${heldVersion}, server announced ${announcedVersion}; asking for them`,
    );
    return true;
  };

  return {
    heldPreviewFrames,
    heldPreviewVersion,
    takePreviewFrames,
    previewResendDue,
  };
};

/// Logs what one frame's <img> did, so a preview that does not show says why in tgui.log.
export const reportPreviewImage = (
  key: string,
  outcome: 'loaded' | 'failed',
  img: HTMLImageElement,
  source: string,
  heldVersion: number,
) => {
  const box = img.parentElement?.getBoundingClientRect();
  logger.info(
    `frame ${key} ${outcome}: source length ${source.length}, natural ${img.naturalWidth}x${img.naturalHeight}, shown ${img.clientWidth}x${img.clientHeight}, slot ${Math.round(box?.width ?? 0)}x${Math.round(box?.height ?? 0)}, version ${heldVersion}`,
  );
};
