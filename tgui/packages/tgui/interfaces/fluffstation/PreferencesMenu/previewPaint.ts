import type { ImageLayer } from './helper_components';

type Position = { x: number; y: number; w: number; h: number } | null;
type Source = HTMLImageElement | ImageBitmap | null;

// Keep this function self-contained. Both paths use the same drawing order,
// straight-alpha mask and offsets. No player input is embedded in worker code.
function paint(
  px: number,
  images: Source[],
  positions: Position[],
  layers: ImageLayer[],
) {
  const canvas = new OffscreenCanvas(px, px);
  const scratch = new OffscreenCanvas(px, px);
  const output = canvas.getContext('2d');
  const ctx = scratch.getContext('2d');
  if (!ctx || !output) throw new Error('Preview canvas unavailable');
  ctx.imageSmoothingEnabled = false;
  for (let i = 0; i < images.length; i++) {
    const image = images[i];
    const placement = positions[i];
    if (!image || !placement) continue;
    const { x, y, w, h } = placement;
    ctx.globalCompositeOperation = 'source-over';
    ctx.clearRect(0, 0, px, px);
    ctx.drawImage(image, x, y, w, h);
    const color = layers[i].color;
    if (color) {
      ctx.globalCompositeOperation =
        layers[i].blend === 'add' ? 'lighter' : 'multiply';
      ctx.fillStyle = '#ffffff';
      ctx.fillStyle = color;
      ctx.fillRect(0, 0, px, px);
      ctx.globalCompositeOperation = 'destination-in';
      ctx.drawImage(image, x, y, w, h);
    }
    output.drawImage(scratch, 0, 0);
  }
  return canvas;
}

// One worker per browser document. A separate reply port prevents overlapping
// thumbnails from consuming one another's answers. Input bitmaps are copies.
let worker: Worker | null | undefined;
function paintWorker() {
  if (worker !== undefined) return worker;
  if (typeof Worker === 'undefined' || typeof createImageBitmap === 'undefined')
    return null;
  const source =
    'const paint=' +
    paint.toString() +
    ';onmessage=({data,ports})=>{try{const out=paint(...data).transferToImageBitmap();ports[0].postMessage(out,[out]);}catch{ports[0].postMessage(null);}finally{for(const image of data[1])image?.close();ports[0].close();}}';
  const url = URL.createObjectURL(
    new Blob([source], { type: 'text/javascript' }),
  );
  try {
    worker = new Worker(url);
    worker.onerror = () => {
      worker?.terminate();
      worker = null;
    };
    return worker;
  } catch {
    worker = null;
    return null;
  } finally {
    URL.revokeObjectURL(url);
  }
}

export async function composeLayers(
  ctx: OffscreenCanvasRenderingContext2D,
  px: number,
  images: (HTMLImageElement | null)[],
  positions: Position[],
  layers: ImageLayer[],
) {
  const target = paintWorker();
  if (target) {
    const copies = await Promise.all(
      images.map((image) =>
        image ? createImageBitmap(image).catch(() => null) : null,
      ),
    );
    const transfer = copies.filter((image): image is ImageBitmap => !!image);
    if (transfer.length === images.filter(Boolean).length) {
      const { port1, port2 } = new MessageChannel();
      try {
        const bitmap = await new Promise<ImageBitmap | null>((resolve) => {
          const timer = setTimeout(() => resolve(null), 1500);
          port1.onmessage = (event) => {
            clearTimeout(timer);
            resolve(event.data);
          };
          try {
            target.postMessage(
              [px, copies, positions, layers],
              [port2, ...transfer],
            );
          } catch {
            clearTimeout(timer);
            resolve(null);
          }
        });
        if (bitmap) {
          try {
            ctx.drawImage(bitmap, 0, 0);
          } finally {
            bitmap.close();
          }
          return;
        }
        if (worker === target) {
          target.terminate();
          worker = null;
        }
      } finally {
        port1.close();
        port2.close();
        for (const image of transfer) image.close();
      }
    } else for (const image of transfer) image.close();
  }
  ctx.drawImage(paint(px, images, positions, layers), 0, 0);
}
