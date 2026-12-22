// A single image keeps the existing intrinsic-size, zoom and loading lifecycle.
// Only pixel data and bounded integers reach SVG. Never interpolate DM markup.
export function previewImage(data: string) {
  const marker = data.indexOf(',layers:');
  if (marker < 0) return `data:image/png;base64,${data}`;
  const [sx, sy] = data.slice(0, marker).split(',').map(Number);
  if (data.length > 49000) return '';
  let recipe: unknown;
  try {
    recipe = JSON.parse(data.slice(marker + 8));
  } catch {
    return '';
  }
  if (!Array.isArray(recipe) || recipe.length !== 3) return '';
  const [width, height, layers] = recipe;
  const valid = (n: number) => Number.isInteger(n) && n >= 0 && n <= 256;
  if (
    !width ||
    !height ||
    !valid(width) ||
    !valid(height) ||
    !Array.isArray(layers) ||
    layers.length > 64 ||
    !(sx > 0 && sx <= 32 && sy > 0 && sy <= 32)
  )
    return '';
  const w = Math.max(1, Math.floor(width * sx));
  const h = Math.max(1, Math.floor(height * sy));
  let svg = `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="${w}" height="${h}" viewBox="0 0 ${width} ${height}" preserveAspectRatio="none">`;
  for (const layer of layers) {
    if (!Array.isArray(layer) || layer.length !== 5) return '';
    const [x, y, lw, lh, png] = layer;
    if (
      !lw ||
      !lh ||
      typeof png !== 'string' ||
      x + lw > width ||
      y + lh > height
    )
      return '';
    if (![x, y, lw, lh].every(valid) || !/^[a-zA-Z0-9+/]+=*$/.test(png))
      return '';
    svg += `<image x="${x}" y="${height - lh - y}" width="${lw}" height="${lh}" image-rendering="pixelated" xlink:href="data:image/png;base64,${png}"/>`;
  }
  return `data:image/svg+xml;base64,${btoa(`${svg}</svg>`)}`;
}
