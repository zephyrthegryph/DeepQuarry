// Thumbnail rendering shares decoded sources and bounded work across editors.
import {
  type PropsWithChildren,
  type ReactNode,
  useCallback,
  useEffect,
  useRef,
  useMemo,
  useState,
} from 'react';
import { composeLayers } from './previewPaint';
import { Button, ColorBox, ImageButton, Stack } from 'tgui-core/components';

// In-memory cache of fetched HTMLImageElement promises, keyed by URL. Without
// this, every render of a thumbnail picker re-fires the network fetch — the
// hair/marking picker re-runs ColorizedImage on every poll. Sharing the promise
// also de-duplicates concurrent fetches for the same URL.
// Per-document LRU. Include decoded pixel storage and the source key in the
// charge. Evicting a pending fetch must not let its completion replace a retry.
export class PreviewCache<T> {
  private entries = new Map<string, { value: T; bytes: number }>();
  private used = 0;
  constructor(private readonly limit: number) {}
  get(key: string) {
    const entry = this.entries.get(key);
    if (!entry) return;
    this.entries.delete(key);
    this.entries.set(key, entry);
    return entry.value;
  }
  delete(key: string) {
    const old = this.entries.get(key);
    if (old) {
      this.used -= old.bytes;
      this.entries.delete(key);
    }
  }
  set(key: string, value: T, weight: number) {
    this.delete(key);
    const bytes = 128 + key.length * 2 + weight;
    if (bytes > this.limit) return;
    while (this.used + bytes > this.limit) {
      const first = this.entries.keys().next();
      if (first.done) break;
      this.delete(first.value);
    }
    this.entries.set(key, { value, bytes });
    this.used += bytes;
  }
}
const imageCache = new PreviewCache<Promise<HTMLImageElement>>(
  16 * 1024 * 1024,
);

export const getImage = (url: string): Promise<HTMLImageElement> => {
  const cached = imageCache.get(url);
  if (cached) return cached;
  const promise = new Promise<HTMLImageElement>((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = (event) => {
      if (imageCache.get(url) === promise) imageCache.delete(url);
      reject(event);
    };
    image.src = url;
  });
  imageCache.set(url, promise, 4096);
  void promise.then(
    (image) => {
      if (imageCache.get(url) === promise)
        imageCache.set(
          url,
          promise,
          4 * image.naturalWidth * image.naturalHeight,
        );
    },
    () => {
      if (imageCache.get(url) === promise) imageCache.delete(url);
    },
  );
  return promise;
};

/// Preload an image (e.g. on hover) so the click-to-open path renders instantly.
export const preloadImage = (url: string): void => {
  void getImage(url).catch(() => undefined);
};

/// Cache of finished CanvasBackedImage data: URLs by render key. Lets the
/// picker re-mount without re-running the OffscreenCanvas pipeline for sprites
/// we've already drawn this session.
const bitmapCache = new PreviewCache<string>(8 * 1024 * 1024);
const pendingPaints = new Map<
  string,
  { listeners: number; result: Promise<string> }
>();

/// Runs at most `limit` tasks at once, the rest in arrival order: a picker's sprites must not all hit the client's
/// resource server and the canvas pipeline in the same frame.
export const makeLimiter = (limit: number) => {
  let running = 0;
  const waiting: Array<() => void> = [];
  return async <T,>(task: () => Promise<T>): Promise<T> => {
    if (running >= limit) {
      await new Promise<void>((resolve) => waiting.push(resolve));
    } else {
      running++;
    }
    try {
      return await task();
    } finally {
      const next = waiting.shift();
      if (next) next();
      else running--;
    }
  };
};
const renderLimit = makeLimiter(8);

/// Whether the element has come near the visible part of its scroller (once true, stays true).
const useNearView = <T extends Element>(enabled: boolean) => {
  const ref = useRef<T | null>(null);
  const [near, setNear] = useState(false);
  useEffect(() => {
    if (!enabled || near || !ref.current) return;
    if (typeof IntersectionObserver === 'undefined') {
      setNear(true);
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) setNear(true);
      },
      { rootMargin: '200px' },
    );
    observer.observe(ref.current);
    return () => observer.disconnect();
  }, [enabled, near]);
  return [ref, near] as const;
};

/// Renders the output of a user-supplied OffscreenCanvas draw callback into an <img>.
/// Re-renders when the render prop reference changes; caller should memoize via useCallback.
/// Pass `cacheKey` to reuse the rendered data: URL across remounts (much cheaper
/// than re-running the canvas pipeline). Without `cacheKey`, every mount runs the
/// render afresh.
export const CanvasBackedImage = (props: {
  render: (
    canvas: OffscreenCanvas,
    ctx: OffscreenCanvasRenderingContext2D,
  ) => Promise<void | boolean>;
  size?: number;
  cacheKey?: string;
}) => {
  const cached = props.cacheKey ? bitmapCache.get(props.cacheKey) : undefined;
  const [bitmap, setBitmap] = useState<string>(cached ?? '');
  const [failed, setFailed] = useState(false);
  const size = props.size ?? 64;
  const [placeholder, near] = useNearView<HTMLSpanElement>(!bitmap);

  useEffect(() => {
    setFailed(false);
    const key = props.cacheKey;
    const hit = key && bitmapCache.get(key);
    if (hit) {
      setBitmap(hit);
      return;
    }
    if (!near && !bitmap) return;
    let active = true;
    let job = key ? pendingPaints.get(key) : undefined;
    if (!job) {
      const entry = { listeners: 1, result: Promise.resolve('') };
      entry.result = renderLimit(async () => {
        if (!entry.listeners) return '';
        const canvas = new OffscreenCanvas(size, size);
        const ctx = canvas.getContext('2d');
        if (!ctx) throw new Error('Canvas unavailable');
        const complete = await props.render(canvas, ctx);
        if (!entry.listeners) return '';
        const blob = await canvas.convertToBlob();
        const url = await new Promise<string>((resolve, reject) => {
          const reader = new FileReader();
          reader.onload = () => resolve(reader.result as string);
          reader.onerror = () => reject(reader.error);
          reader.readAsDataURL(blob);
        });
        if (key && complete !== false && entry.listeners)
          bitmapCache.set(key, url, 2 * url.length);
        return url;
      }).finally(() => {
        if (key && pendingPaints.get(key) === entry) pendingPaints.delete(key);
      });
      job = entry;
      if (key) pendingPaints.set(key, job);
    } else job.listeners++;
    const subscribed = job;
    subscribed.result.then(
      (url) => {
        if (active && url) setBitmap(url);
      },
      () => {
        if (active) setFailed(true);
      },
    );
    return () => {
      active = false;
      subscribed.listeners--;
      if (!subscribed.listeners && key && pendingPaints.get(key) === subscribed)
        pendingPaints.delete(key);
    };
  }, [props.render, size, props.cacheKey, near]);

  // imageRendering: 'pixelated' — the OffscreenCanvas draws at 1 px = 1 source-px, but at
  // HiDPI scaling the <img> picks bilinear by default and DMI sprites end up blurry.
  // A missing sprite must not become a cached red square or reject the picker.
  if (failed)
    return (
      <span
        role="img"
        aria-label="Sprite unavailable"
        title="Sprite unavailable"
        style={{
          display: 'inline-grid',
          placeItems: 'center',
          width: size,
          height: size,
        }}
      >
        ?
      </span>
    );
  return bitmap ? (
    <img
      src={bitmap}
      width={size}
      height={size}
      draggable={false}
      alt=""
      style={{ imageRendering: 'pixelated' }}
    />
  ) : (
    <span
      ref={placeholder}
      style={{ display: 'inline-block', width: size, height: size }}
    />
  );
};

/// Renders an icon_state from a DMI ref, tinted with `color`. The standard pattern is:
///   draw sprite → multiply by color → mask to original alpha.
export const ColorizedImage = (props: {
  iconRef: string;
  iconState: string;
  preRender?: (ctx: OffscreenCanvasRenderingContext2D) => Promise<void>;
  postRender?: (ctx: OffscreenCanvasRenderingContext2D) => Promise<void>;
  color?: string | null;
  dir?: string;
  size?: number;
}) => {
  const { iconRef, iconState, color, dir, preRender, postRender, size } = props;

  const render = useCallback(
    async (canvas: OffscreenCanvas, ctx: OffscreenCanvasRenderingContext2D) => {
      ctx.imageSmoothingEnabled = false;
      const px = canvas.width;

      if (preRender) await preRender(ctx);

      const finalDir = dir || '2';

      const image = await getImage(
        `${iconRef}?state=${iconState}&dir=${finalDir}&frame=1`,
      );

      ctx.drawImage(image, 0, 0, px, px);

      // Multiply by color
      ctx.globalCompositeOperation = 'multiply';
      ctx.fillStyle = color || '#ffffff';
      ctx.fillRect(0, 0, px, px);

      // Mask back to original alpha
      ctx.globalCompositeOperation = 'destination-in';
      ctx.drawImage(image, 0, 0, px, px);

      if (postRender) {
        ctx.globalCompositeOperation = 'source-over';
        await postRender(ctx);
      }
    },
    [iconRef, iconState, color, preRender, postRender, dir],
  );

  // Stable cache key so repeated renders + remounts (e.g. switching tabs back
  // to the hair picker) reuse the previously-drawn data URL.
  const cacheKey =
    preRender || postRender
      ? undefined
      : JSON.stringify(['icon', iconRef, iconState, color, dir, size ?? 64]);
  if (!preRender && !postRender && (!dir || dir === '2'))
    return (
      <LayeredImage
        layers={[{ icon: iconRef, icon_state: iconState, color }]}
        size={size}
      />
    );
  return <CanvasBackedImage render={render} size={size} cacheKey={cacheKey} />;
};

const GRADIENT_THUMB_HAIR = '#5a4a42';
const GRADIENT_THUMB_TINT = '#ff9a2e';

/// A hair gradient on a hair sprite, composed the way the game does: the hair, then the gradient cut to the hair's shape.
export const HairGradientImage = (props: {
  hairRef: string;
  hairState: string;
  gradientRef: string;
  gradientState: string;
  size?: number;
}) => {
  const { hairRef, hairState, gradientRef, gradientState, size } = props;
  const render = useCallback(
    async (canvas: OffscreenCanvas, ctx: OffscreenCanvasRenderingContext2D) => {
      ctx.imageSmoothingEnabled = false;
      const px = canvas.width;
      const hair = await getImage(
        `${hairRef}?state=${hairState}&dir=2&frame=1`,
      );
      const gradient = await getImage(
        `${gradientRef}?state=${gradientState}&dir=2&frame=1`,
      );
      ctx.drawImage(hair, 0, 0, px, px);
      ctx.globalCompositeOperation = 'source-in';
      ctx.fillStyle = GRADIENT_THUMB_HAIR;
      ctx.fillRect(0, 0, px, px);
      const layer = new OffscreenCanvas(px, px);
      const layerCtx = layer.getContext('2d');
      if (!layerCtx) return;
      layerCtx.imageSmoothingEnabled = false;
      layerCtx.drawImage(gradient, 0, 0, px, px);
      layerCtx.globalCompositeOperation = 'source-in';
      layerCtx.fillStyle = GRADIENT_THUMB_TINT;
      layerCtx.fillRect(0, 0, px, px);
      layerCtx.globalCompositeOperation = 'destination-in';
      layerCtx.drawImage(hair, 0, 0, px, px);
      ctx.globalCompositeOperation = 'source-over';
      ctx.drawImage(layer, 0, 0);
    },
    [hairRef, hairState, gradientRef, gradientState],
  );
  return (
    <CanvasBackedImage
      render={render}
      size={size}
      cacheKey={`gradient|${hairRef}|${hairState}|${gradientRef}|${gradientState}|${size ?? 64}`}
    />
  );
};

/// One sprite of a LayeredImage, bottom first.
export type ImageLayer = {
  icon: string;
  icon_state: string;
  color?: string | null;
  blend?: 'multiply' | 'add';
};

/// Where each sprite of a LayeredImage lands on a `px` square: every sprite shares one scale, set by the smallest
/// sprite (the body's 32-pixel tile) filling the square, centred horizontally and standing on the bottom edge, as
/// BYOND draws an oversized sprite over its tile. A 64-pixel wing or taur overhangs the square and is clipped; the
/// body is never shrunk to make room for it.
export const layerPlacements = (
  px: number,
  sizes: ({ width: number; height: number } | null)[],
) => {
  const loaded = sizes.filter(
    (s): s is { width: number; height: number } => !!s,
  );
  const tile = Math.max(
    1,
    loaded.length
      ? Math.min(...loaded.map((s) => Math.max(s.width, s.height)))
      : 1,
  );
  const unit = px / tile;
  return sizes.map((s) => {
    if (!s) return null;
    const w = s.width * unit;
    const h = s.height * unit;
    return { x: (px - w) / 2, y: px - h, w, h };
  });
};

/// Sprites stacked into one picture, each tinted on its own: a body with a part on it, placed by layerPlacements.
/// A sprite that fails to load is left out.
export const LayeredImage = (props: {
  layers: ImageLayer[];
  size?: number;
}) => {
  const { layers, size } = props;
  const key = JSON.stringify(layers);
  const recipe = useMemo<ImageLayer[]>(() => JSON.parse(key), [key]);
  const render = useCallback(
    async (canvas: OffscreenCanvas, ctx: OffscreenCanvasRenderingContext2D) => {
      ctx.imageSmoothingEnabled = false;
      const px = canvas.width;
      const images = await Promise.all(
        recipe.map((l) =>
          getImage(`${l.icon}?state=${l.icon_state}&dir=2&frame=1`).catch(
            () => null,
          ),
        ),
      );
      if (!images.some(Boolean)) throw new Error('No sprite layer loaded');
      const placements = layerPlacements(px, images);
      const complete = images.every(Boolean);
      await composeLayers(ctx, px, images, placements, recipe);
      return complete;
    },
    [recipe],
  );
  return (
    <CanvasBackedImage
      render={render}
      size={size}
      cacheKey={`layers|${key}|${size ?? 64}`}
    />
  );
};

/// ImageButton wrapper that takes an arbitrary ReactNode as the image. Useful with
/// ColorizedImage above when the image is computed on the fly.
export const CustomImageButton = (
  props: PropsWithChildren<{
    image: ReactNode;
    tooltip?: string;
    selected?: boolean;
    onClick: () => void;
    buttons?: ReactNode;
  }>,
) => (
  <ImageButton
    dmIcon="not_a_real_icon.dmi"
    dmIconState="equally_fake_icon_state"
    dmFallback={props.image}
    onClick={props.onClick}
    tooltip={props.tooltip}
    selected={props.selected}
    buttons={props.buttons}
    verticalAlign="top"
  >
    {props.children}
  </ImageButton>
);

export const ColorizedImageButton = (
  props: PropsWithChildren<{
    iconRef: string;
    iconState: string;
    color?: string | null;
    dir?: string;
    onClick: () => void;
    preRender?: (ctx: OffscreenCanvasRenderingContext2D) => Promise<void>;
    postRender?: (ctx: OffscreenCanvasRenderingContext2D) => Promise<void>;
    selected?: boolean;
    tooltip?: string;
    buttons?: ReactNode;
  }>,
) => {
  const {
    iconRef,
    iconState,
    color,
    dir,
    onClick,
    selected,
    preRender,
    postRender,
  } = props;

  return (
    <CustomImageButton
      image={
        <ColorizedImage
          iconRef={iconRef}
          iconState={iconState}
          color={color}
          dir={dir}
          preRender={preRender}
          postRender={postRender}
        />
      }
      onClick={onClick}
      selected={selected}
      tooltip={props.tooltip}
      buttons={props.buttons}
    >
      {props.children}
    </CustomImageButton>
  );
};

export enum ColorType {
  First,
  Second,
  Third,
  Alpha,
}

export const ColorPicker = (props: {
  onClick: (type: ColorType) => void;
  color_one?: string | null;
  color_two?: string | null;
  color_three?: string | null;
  alpha?: number;
}) => {
  const { onClick, color_one, color_two, color_three, alpha } = props;
  return (
    <Stack>
      <Stack.Item>
        <Button onClick={() => onClick(ColorType.First)}>
          First Color: <ColorBox color={color_one} />
        </Button>
      </Stack.Item>
      {!!color_two && (
        <Stack.Item>
          <Button onClick={() => onClick(ColorType.Second)}>
            Second Color: <ColorBox color={color_two} />
          </Button>
        </Stack.Item>
      )}
      {!!color_three && (
        <Stack.Item>
          <Button onClick={() => onClick(ColorType.Third)}>
            Third Color: <ColorBox color={color_three} />
          </Button>
        </Stack.Item>
      )}
      {alpha !== undefined && (
        <Stack.Item>
          <Button onClick={() => onClick(ColorType.Alpha)}>
            Alpha: {alpha}
          </Button>
        </Stack.Item>
      )}
    </Stack>
  );
};
