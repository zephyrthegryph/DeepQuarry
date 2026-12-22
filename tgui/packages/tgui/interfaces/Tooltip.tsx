// In-game atom hover tooltip â€” TGUI.
//
// Hosted in the hidden mapwindow.tooltip BROWSER skin element. We SIZE THE
// BROWSER ELEMENT TO THE TOOLTIP BOX and park it at the cursor via Byond.winset,
// the way the legacy tooltip.html did. That's the only approach that doesn't
// block map clicks: a BROWSER control covering the map intercepts all mouse
// input at the control level (CSS pointer-events can't pass clicks through), so
// a full-map overlay eats every click. A box-sized element only covers the
// tooltip (which follows the pointer and hides on MouseExited).
//
// We render a bare <div>, not a tgui <Window> (its Layout chrome paints opaque
// theme backgrounds). TOOLTIP_RESET_CSS zeroes the page so only the box paints.

import { useEffect, useRef } from 'react';
import { useBackend } from 'tgui/backend';
import type { BooleanLike } from 'tgui-core/react';
import { HtmlRenderer } from './common/HtmlRenderer';
import { parseTooltipCursor, tooltipBounds } from './common/tooltipCursor';
import type { TooltipActions } from './generated/Tooltip';

const TOOLTIP_RESET_CSS = `
html, body, #react-root, .TooltipRoot,
div[class^="theme-"], .Layout, .Layout__content, .Window {
  background: transparent !important;
  background-image: none !important;
  margin: 0 !important;
  padding: 0 !important;
  border: 0 !important;
  overflow: visible !important;
}
html, body, #react-root, .TooltipRoot {
  position: fixed !important;
  inset: 0 !important;
}
`;

// Extra pointer clearance in CSS pixels, scaled with the native window.
const PAD = 10;

type Data = {
  visible: BooleanLike;
  // Explicit skin element id ("mapwindow.tooltip"). We winset this rather than
  // Byond.windowId, which may not resolve to the element for this child window.
  control: string;
  title: string;
  content: string;
  theme: string;
  cursor_params: string;
  screen_loc: string;
  view_w: number;
  view_h: number;
  tile_size: number;
  revision: number;
};

const themeStyles: Record<string, React.CSSProperties> = {
  midnight: {
    color: '#6087a0',
    borderColor: '#2b2b33',
    backgroundColor: '#36363c',
  },
  plasmafire: {
    color: '#ffa800',
    borderColor: '#21213d',
    backgroundColor: '#1d1d36',
  },
  retro: {
    color: '#003366',
    borderColor: '#005e00',
    backgroundColor: '#00bd00',
  },
  slimecore: {
    color: '#6ea161',
    borderColor: '#11450b',
    backgroundColor: '#354e35',
  },
  operative: {
    color: '#b01232',
    borderColor: '#13121b',
    backgroundColor: '#282831',
  },
  clockwork: {
    color: '#b18b25',
    borderColor: '#000000',
    backgroundColor: '#5f380e',
  },
  default: {
    color: '#ffffff',
    borderColor: '#0033cc',
    backgroundColor: '#005cb8',
  },
};

// The map control's size and rendered size, asked of the client through
// Byond.winget (a round trip each). They change only when the window is
// resized, so a hover within METRICS_TTL_MS of the last read reuses it and the
// popup appears on the first frame instead of after two round trips.
const METRICS_TTL_MS = 250;
let metricsAt = 0;
let metricsCache: Promise<any[]> | null = null;

const readMapMetrics = (): Promise<any[]> => {
  const now = Date.now();
  if (metricsCache && now - metricsAt < METRICS_TTL_MS) {
    return metricsCache;
  }
  metricsAt = now;
  const pending = Promise.all([
    Byond.winget('mapwindow.map', 'size'),
    Byond.winget('mapwindow.map', 'view-size'),
  ]);
  metricsCache = pending;
  // A failed read must not be reused.
  pending.catch(() => {
    if (metricsCache === pending) {
      metricsCache = null;
    }
  });
  return pending;
};

export const Tooltip = () => {
  const { act, data } = useBackend<Data, TooltipActions>();
  const boxRef = useRef<HTMLDivElement>(null);

  // Cancel stale placements on every motion, but hide the control only on
  // exit or teardown. Hiding between pointer samples causes flicker.
  useEffect(() => {
    const id = data.control || Byond.windowId;
    return () => {
      Byond.winset(id, { 'is-visible': false });
    };
  }, [data.control, data.revision]);

  useEffect(() => {
    const winId = data.control || Byond.windowId;

    if (!data.visible) {
      Byond.winset(winId, { 'is-visible': false });
      return;
    }

    let cancelled = false;
    // A dropped exit or dead server must not leave a native browser over the map.
    const hide = () => {
      cancelled = true;
      Byond.winset(winId, { 'is-visible': false });
    };
    const expiry = window.setTimeout(() => {
      hide();
      act('dismiss', { revision: data.revision });
    }, 3000);
    window.addEventListener('pagehide', hide);

    // Byond.winget returns {x, y} objects (not "WxH" strings):
    //   size      = the map control's pixel dimensions
    //   view-size = the rendered map content's pixel size (letterboxed inside
    //               the control when aspect ratios differ)
    readMapMetrics()
      .then(([rawSize, rawViewSize]: any[]) => {
        if (cancelled) return;

        const mapPxW = Number(rawSize?.x) || 0;
        const mapPxH = Number(rawSize?.y) || 0;
        const renderedW = Number(rawViewSize?.x) || 0;
        const renderedH = Number(rawViewSize?.y) || 0;
        const tilesShownX = data.view_w;
        const tilesShownY = data.view_h;
        // Bail (leave hidden) on missing metrics â€” legacy returned false here.
        if (
          !mapPxW ||
          !mapPxH ||
          !renderedW ||
          !renderedH ||
          !tilesShownX ||
          !tilesShownY
        ) {
          hide();
          return;
        }

        const cursor = parseTooltipCursor(data.cursor_params);
        if (!cursor || !data.tile_size) {
          hide();
          return;
        }
        const map = {
          w: mapPxW, h: mapPxH, renderedW, renderedH,
          cols: tilesShownX, rows: tilesShownY, tile: data.tile_size,
        };

        // Convert the measured (CSS-px) box to BYOND device px exactly like the
        // legacy: +2 width "dumb hack", then floor(x * devicePixelRatio).
        const pixelRatio = window.devicePixelRatio || 1;
        const toDeviceW = (cssW: number) => Math.floor((cssW + 2) * pixelRatio);
        const toDeviceH = (cssH: number) => Math.floor(cssH * pixelRatio);

        const placeAndShow = (w: number, h: number) => {
          const bounds = tooltipBounds(cursor, map, w, h, PAD * pixelRatio);
          if (!bounds) {
            hide();
            return;
          }
          Byond.winset(winId, {
            pos: `${bounds.x},${bounds.y}`,
            size: `${bounds.w}x${bounds.h}`,
            'is-visible': true,
          });
        };

        const box = boxRef.current;
        const rawW = box?.offsetWidth || 0;
        const rawH = box?.offsetHeight || 0;
        if (rawW > 0 && rawH > 0) {
          // Measured while hidden â€” appear already positioned and sized.
          placeAndShow(toDeviceW(rawW), toDeviceH(rawH));
        } else {
          // Keep the native browser small while measuring. It intercepts map input.
          placeAndShow(toDeviceW(80), toDeviceH(24));
          requestAnimationFrame(() => {
            if (cancelled) return;
            const b = boxRef.current;
            placeAndShow(
              toDeviceW(b?.offsetWidth || 80),
              toDeviceH(b?.offsetHeight || 24),
            );
          });
        }
      })
      .catch(() => {
        if (!cancelled) hide();
      });

    return () => {
      window.clearTimeout(expiry);
      window.removeEventListener('pagehide', hide);
      cancelled = true;
    };
  }, [
    data.visible,
    data.control,
    data.title,
    data.cursor_params,
    data.screen_loc,
    data.view_w,
    data.view_h,
    data.tile_size,
    data.revision,
  ]);

  const themeStyle = themeStyles[data.theme] ?? themeStyles.default;

  // The box is always rendered flush at the element's top-left; the effect sizes
  // the element to it. width: max-content keeps its measured size independent of
  // the element viewport.
  return (
    <div className="TooltipRoot" onMouseMove={(event) => {
      // Repositioning a native browser can synthesize an enter under a stationary pointer.
      if (!data.visible || (!event.movementX && !event.movementY)) return;
      Byond.winset(data.control || Byond.windowId, { 'is-visible': false });
      act('dismiss', { revision: data.revision });
    }}>
      <style>{TOOLTIP_RESET_CSS}</style>
      <div
        ref={boxRef}
        style={{
          position: 'fixed',
          top: 0,
          left: 0,
          width: 'max-content',
          maxWidth: 298,
          padding: 8,
          border: `2px solid ${themeStyle.borderColor}`,
          color: themeStyle.color,
          backgroundColor: themeStyle.backgroundColor,
          font: 'bold 12px Arial, "Helvetica Neue", Helvetica, sans-serif',
          boxSizing: 'border-box',
        }}
      >
        <HtmlRenderer html={data.title} />
      </div>
    </div>
  );
};
