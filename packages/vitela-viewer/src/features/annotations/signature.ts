// A drawn signature as an image stamp (T-269): the pad's strokes turned into
// a PNG with a transparent background — black ink, round caps — cropped to
// the ink. Pure: the shell then stamps those bytes exactly like a picked
// image (`useStamps`), so the core places it and keeps its proportions.
//
// Drawn here, not on a canvas: the PNG is the same in every browser, and the
// whole path (crop, scale, ink, encoding) is testable without one. The
// rasterizer covers each pixel by its distance to the nearest segment, which
// is enough for a few hundred segments of hand-drawn ink.

/** A point on the signature pad, in pad pixels. */
export interface PadPoint {
  readonly x: number;
  readonly y: number;
}

/** One press-drag-release on the pad. */
export type Stroke = readonly PadPoint[];

/** Longest side of the PNG: a stamp is at most 144 pt long, so this is already ~600 DPI. */
export const SIGNATURE_MAX_SIDE_PX = 1200;

/** Slack against float error when a side is rounded up to whole pixels. */
const EPSILON = 1e-6;

/** A stroke needs two points to leave a line; a bare tap draws nothing. */
export const hasInk = (strokes: readonly Stroke[]): boolean => strokes.some((stroke) => stroke.length >= 2);

/**
 * The part of the pad the PNG covers, in pad pixels, and the scale from pad
 * pixels to PNG pixels (≤ 1: a small signature is never enlarged).
 */
export interface SignatureFrame {
  readonly left: number;
  readonly top: number;
  readonly width: number;
  readonly height: number;
  readonly scale: number;
  readonly pixelWidth: number;
  readonly pixelHeight: number;
}

/**
 * The crop around the ink, grown by half a stroke so round caps are not
 * clipped, shrunk so the long side fits `maxSide`; `null` while the pad
 * holds no line.
 */
export function signatureFrame(
  strokes: readonly Stroke[],
  strokeWidth: number,
  maxSide = SIGNATURE_MAX_SIDE_PX,
): SignatureFrame | null {
  const points = strokes.filter((stroke) => stroke.length >= 2).flat();
  if (points.length === 0) return null;
  const half = strokeWidth / 2;
  // A loop, not `Math.min(...xs)`: a long signature has more points than a call takes arguments.
  let [minX, minY, maxX, maxY] = [Infinity, Infinity, -Infinity, -Infinity];
  for (const { x, y } of points) {
    [minX, minY, maxX, maxY] = [Math.min(minX, x), Math.min(minY, y), Math.max(maxX, x), Math.max(maxY, y)];
  }
  const left = minX - half;
  const top = minY - half;
  const width = maxX + half - left;
  const height = maxY + half - top;
  const scale = Math.min(1, maxSide / Math.max(width, height, 1));
  const pixels = (side: number) => Math.max(1, Math.ceil(side * scale - EPSILON));
  return { left, top, width, height, scale, pixelWidth: pixels(width), pixelHeight: pixels(height) };
}

/** Distance from (`px`, `py`) to the segment `a`–`b`. */
function distanceToSegment(px: number, py: number, a: PadPoint, b: PadPoint): number {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const length2 = dx * dx + dy * dy;
  const t = length2 === 0 ? 0 : Math.max(0, Math.min(1, ((px - a.x) * dx + (py - a.y) * dy) / length2));
  return Math.hypot(px - (a.x + t * dx), py - (a.y + t * dy));
}

/** The ink in `frame` as RGBA pixels, rows top to bottom: black, its alpha the pixel's coverage. */
export function rasterize(strokes: readonly Stroke[], strokeWidth: number, frame: SignatureFrame) {
  const { pixelWidth: width, pixelHeight: height, scale } = frame;
  const alpha = new Uint8Array(width * height);
  // In PNG pixels; never thinner than one pixel, or a shrunk stroke would vanish.
  const radius = Math.max(0.5, (strokeWidth / 2) * scale);
  const toPixels = (point: PadPoint): PadPoint => ({ x: (point.x - frame.left) * scale, y: (point.y - frame.top) * scale });
  for (const stroke of strokes) {
    if (stroke.length < 2) continue;
    const points = stroke.map(toPixels);
    for (let index = 1; index < points.length; index++) {
      const a = points[index - 1]!;
      const b = points[index]!;
      const x0 = Math.max(0, Math.floor(Math.min(a.x, b.x) - radius - 1));
      const x1 = Math.min(width - 1, Math.ceil(Math.max(a.x, b.x) + radius + 1));
      const y0 = Math.max(0, Math.floor(Math.min(a.y, b.y) - radius - 1));
      const y1 = Math.min(height - 1, Math.ceil(Math.max(a.y, b.y) + radius + 1));
      for (let y = y0; y <= y1; y++) {
        for (let x = x0; x <= x1; x++) {
          // A pixel half a pixel inside the edge is fully covered; the edge is antialiased.
          const coverage = radius + 0.5 - distanceToSegment(x + 0.5, y + 0.5, a, b);
          if (coverage <= 0) continue;
          const value = Math.round(Math.min(1, coverage) * 255);
          const at = y * width + x;
          if (value > alpha[at]!) alpha[at] = value;
        }
      }
    }
  }
  const rgba = new Uint8Array(width * height * 4);
  for (let at = 0; at < alpha.length; at++) rgba[at * 4 + 3] = alpha[at]!;
  return { width, height, rgba };
}

const PNG_SIGNATURE = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
})();

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (const byte of bytes) crc = CRC_TABLE[(crc ^ byte) & 0xff]! ^ (crc >>> 8);
  return (crc ^ 0xffffffff) >>> 0;
}

function chunk(type: string, data: Uint8Array): Uint8Array {
  const out = new Uint8Array(12 + data.length);
  const view = new DataView(out.buffer);
  view.setUint32(0, data.length);
  for (let index = 0; index < 4; index++) out[4 + index] = type.charCodeAt(index);
  out.set(data, 8);
  view.setUint32(8 + data.length, crc32(out.subarray(4, 8 + data.length)));
  return out;
}

/** `bytes` as a zlib stream (what a PNG's IDAT holds), by the browser's own deflate. */
async function zlib(bytes: Uint8Array): Promise<Uint8Array> {
  const deflate = new CompressionStream('deflate');
  const writer = deflate.writable.getWriter();
  void writer.write(bytes as Uint8Array<ArrayBuffer>).then(() => writer.close());
  const parts: Uint8Array[] = [];
  const reader = deflate.readable.getReader();
  for (let read = await reader.read(); !read.done; read = await reader.read()) parts.push(read.value);
  return concat(parts);
}

function concat(parts: readonly Uint8Array[]): Uint8Array {
  const out = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let at = 0;
  for (const part of parts) {
    out.set(part, at);
    at += part.length;
  }
  return out;
}

/** RGBA `rgba` (`width` × `height`) as a PNG: 8 bits a channel, unfiltered rows. */
export async function encodePng(width: number, height: number, rgba: Uint8Array): Promise<Uint8Array> {
  const header = new Uint8Array(13);
  const view = new DataView(header.buffer);
  view.setUint32(0, width);
  view.setUint32(4, height);
  header[8] = 8; // bits per channel
  header[9] = 6; // truecolour with alpha; compression, filter and interlace all 0
  const row = width * 4;
  const raw = new Uint8Array(height * (row + 1));
  for (let y = 0; y < height; y++) raw.set(rgba.subarray(y * row, (y + 1) * row), y * (row + 1) + 1);
  return concat([
    Uint8Array.from(PNG_SIGNATURE),
    chunk('IHDR', header),
    chunk('IDAT', await zlib(raw)),
    chunk('IEND', new Uint8Array(0)),
  ]);
}

/** The signature as a transparent PNG cropped to its ink, or `null` when the pad holds no line. */
export async function signaturePng(strokes: readonly Stroke[], strokeWidth: number): Promise<Uint8Array | null> {
  const frame = signatureFrame(strokes, strokeWidth);
  if (!frame) return null;
  const { width, height, rgba } = rasterize(strokes, strokeWidth, frame);
  return encodePng(width, height, rgba);
}
