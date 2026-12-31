// Draws the marked parts of a document as PNG images. The copy made by
// mark-layer.js is drawn through an SVG image, where scripts and requests never
// run, so the copy of an untrusted preview is safe to handle here too.
const tileHeight = 1000;
const tileOverlap = 80;
const imageLimit = 16;
const byteLimit = 8 * 1024 * 1024;
const maxWidth = 1568; // models shrink anything larger
const maxMarkup = 12e6;

const escapeXML = text => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
// A single character that XML does not allow would lose the whole image.
const validXML = text => text.replace(/[\x00-\x08\x0b\x0c\x0e-\x1f\ufffe\uffff]/g, "");

async function dataURL(blob) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
}

// A preview can only show embedded images. Documents also use project images.
async function loadImage(address, trusted) {
  if (/^data:image\//i.test(address)) return address;
  try {
    const url = new URL(address, location.href);
    if (!trusted || url.origin !== location.origin || !/^\/api\/projects\/[^/]+\/image$/.test(url.pathname)) return "data:,";
    const response = await fetch(url, { signal: AbortSignal.timeout(3000) });
    const blob = await response.blob();
    return response.ok && blob.type.startsWith("image/") ? await dataURL(blob) : "data:,";
  } catch { return "data:,"; }
}

async function decodeSVG(markup) {
  const image = new Image();
  // WebKit does not allow reading back a canvas drawn from a blob address.
  image.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(markup);
  await image.decode();
  return image;
}

// Positions in image pixels, for the marks visible in this image only.
function locate(marks, top, height, scale, canvas) {
  const fit = (n, max) => Math.round(Math.min(Math.max(n * scale, 0), max));
  return marks.flatMap(({ number, kind, a, b }) => {
    if (kind === "arrow") {
      return b.y < top || b.y > top + height ? [] : [{ number, x: fit(b.x, canvas.width), y: fit(b.y - top, canvas.height) }];
    }
    const y1 = Math.min(a.y, b.y) - top, y2 = Math.max(a.y, b.y) - top;
    if (y2 < 0 || y1 > height) return [];
    const x = fit(Math.min(a.x, b.x), canvas.width), y = fit(y1, canvas.height);
    return [{ number, x, y, width: fit(Math.max(a.x, b.x), canvas.width) - x, height: fit(y2, canvas.height) - y }];
  });
}

export async function drawMarkImages(snapshot, trusted) {
  const { markup, view, origin } = snapshot;
  const sizes = [view.width, view.height, ...snapshot.regions.flatMap(r => [r.width, r.height])];
  if (typeof markup !== "string" || markup.length > maxMarkup || !sizes.every(n => n > 0 && n < 1e5)) return [];
  const images = await Promise.all(snapshot.images.slice(0, 60).map(address => loadImage(address, trusted)));
  const body = validXML(markup).replace(/"vibe-image:(\d+)"/g, (_, i) => `"${escapeXML(images[i] || "data:,")}"`);
  // Inside the SVG, :root would match the svg element instead of the document.
  const css = escapeXML(validXML(snapshot.styles).replace(/:root\b/g, "html"));
  const tile = Math.min(tileHeight, view.height);
  const overlap = Math.min(tileOverlap, tile / 4);
  const step = tile - overlap;
  const result = [];
  let bytes = 0;
  for (const region of snapshot.regions) {
    const count = region.height <= tile ? 1 : Math.ceil((region.height - overlap) / step);
    for (let i = 0; i < count; i++) {
      if (result.length >= imageLimit) return result;
      const top = i * step;
      const height = Math.min(tile, region.height - top);
      // Keep the real window size so that vh units and media queries still match.
      const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${view.width}" height="${view.height}" style="font-size:${escapeXML(snapshot.rootFont)}">` +
        `<foreignObject width="${view.width}" height="${view.height}"><div xmlns="http://www.w3.org/1999/xhtml" ` +
        `style="all:initial!important;display:block!important;position:relative!important;overflow:hidden!important;width:${view.width}px!important;height:${view.height}px!important;` +
        `background:${escapeXML(snapshot.background)}!important"><style>${css}</style>` +
        `<div style="all:unset!important;display:block!important;position:absolute!important;left:${origin.x - region.x}px!important;top:${origin.y - region.y - top}px!important;` +
        `width:${origin.width}px!important;height:${origin.height}px!important">${body}</div></div></foreignObject></svg>`;
      // WebKit paints HTML over the shapes that follow it, so draw them apart.
      const shapes = `<svg xmlns="http://www.w3.org/2000/svg" width="${view.width}" height="${view.height}">` +
        `<svg y="${-top}" width="${region.width}" height="${region.height}">${validXML(region.shapes)}</svg></svg>`;
      const layers = [await decodeSVG(svg), await decodeSVG(shapes)];
      const scale = Math.min(1, maxWidth / region.width);
      const canvas = document.createElement("canvas");
      canvas.width = Math.round(region.width * scale);
      canvas.height = Math.round(height * scale);
      const paint = canvas.getContext("2d");
      paint.fillStyle = "white";
      paint.fillRect(0, 0, canvas.width, canvas.height);
      for (const layer of layers) paint.drawImage(layer, 0, 0, view.width * scale, view.height * scale);
      const blob = await new Promise(resolve => canvas.toBlob(resolve, "image/png"));
      const marks = locate(region.marks, top, height, scale, canvas);
      if (!blob || !marks.length) continue;
      bytes += blob.size;
      if (bytes > byteLimit) return result;
      result.push({ data: (await dataURL(blob)).split(",")[1], width: canvas.width, height: canvas.height, marks });
    }
  }
  return result;
}
