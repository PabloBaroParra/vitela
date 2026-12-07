/// <reference types="node" />
import { inflateSync } from 'node:zlib';
import { describe, expect, it } from 'vitest';
import { imageType } from './stamps';
import { hasInk, rasterize, SIGNATURE_MAX_SIDE_PX, signatureFrame, signaturePng, type Stroke } from './signature';

const line = (x0: number, y0: number, x1: number, y1: number): Stroke => [
  { x: x0, y: y0 },
  { x: x1, y: y1 },
];

/** The chunks of a PNG, by type. */
function chunks(png: Uint8Array) {
  const view = new DataView(png.buffer, png.byteOffset, png.byteLength);
  const found: { type: string; data: Uint8Array }[] = [];
  for (let at = 8; at < png.length; ) {
    const length = view.getUint32(at);
    const type = String.fromCharCode(...png.subarray(at + 4, at + 8));
    found.push({ type, data: png.subarray(at + 8, at + 8 + length) });
    at += 12 + length;
  }
  return found;
}

describe('hasInk', () => {
  it('needs a stroke of two points: a bare tap draws nothing', () => {
    expect(hasInk([])).toBe(false);
    expect(hasInk([[{ x: 1, y: 1 }]])).toBe(false);
    expect(hasInk([[{ x: 1, y: 1 }], line(0, 0, 5, 5)])).toBe(true);
  });
});

describe('signatureFrame', () => {
  it('is null with no line to draw', () => {
    expect(signatureFrame([], 6)).toBeNull();
    expect(signatureFrame([[{ x: 3, y: 3 }]], 6)).toBeNull();
  });

  it('crops to the ink, grown by half a stroke so round caps are kept', () => {
    const frame = signatureFrame([line(100, 50, 300, 50), line(150, 20, 150, 90), [{ x: 900, y: 900 }]], 6);
    expect(frame).toEqual({ left: 97, top: 17, width: 206, height: 76, scale: 1, pixelWidth: 206, pixelHeight: 76 });
  });

  it('shrinks the long side to the maximum and never enlarges a small signature', () => {
    const wide = signatureFrame([line(0, 0, 2396, 600)], 4)!;
    expect(wide.scale).toBeCloseTo(0.5);
    expect(wide.pixelWidth).toBe(SIGNATURE_MAX_SIDE_PX);
    expect(wide.pixelHeight).toBe(302);
    const tall = signatureFrame([line(0, 0, 10, 4000)], 0)!;
    expect(tall.pixelHeight).toBe(SIGNATURE_MAX_SIDE_PX);
    expect(tall.pixelWidth).toBe(3);
  });
});

describe('rasterize', () => {
  it('draws opaque ink on the stroke and leaves the rest transparent', () => {
    const frame = signatureFrame([line(10, 10, 50, 10)], 4)!;
    const { width, height, rgba } = rasterize([line(10, 10, 50, 10)], 4, frame);
    expect([width, height]).toEqual([44, 4]);
    const alpha = (x: number, y: number) => rgba[(y * width + x) * 4 + 3]!;
    // On the line (y = 10 is between rows 1 and 2), far from its ends.
    expect(alpha(20, 1)).toBe(255);
    expect(alpha(20, 2)).toBe(255);
    // The ink is black.
    expect([...rgba.subarray(0, 3)]).toEqual([0, 0, 0]);
    // A diagonal: the corner away from it stays clear.
    const diagonal = [line(0, 0, 40, 40)];
    const box = signatureFrame(diagonal, 2)!;
    const drawn = rasterize(diagonal, 2, box);
    expect(drawn.rgba[(0 * drawn.width + (drawn.width - 1)) * 4 + 3]).toBe(0);
    expect(drawn.rgba[(20 * drawn.width + 20) * 4 + 3]).toBe(255);
  });
});

describe('signaturePng', () => {
  it('is null for an empty pad', async () => {
    expect(await signaturePng([], 6)).toBeNull();
    expect(await signaturePng([[{ x: 4, y: 4 }]], 6)).toBeNull();
  });

  it('is a transparent RGBA PNG of the cropped ink', async () => {
    const strokes = [line(100, 100, 300, 160)];
    const png = (await signaturePng(strokes, 6))!;
    expect(imageType(png)).toBe('image/png');
    const [header, ...rest] = chunks(png);
    expect(header!.type).toBe('IHDR');
    const ihdr = new DataView(header!.data.buffer, header!.data.byteOffset);
    expect([ihdr.getUint32(0), ihdr.getUint32(4)]).toEqual([206, 66]);
    // 8 bits per channel, RGBA.
    expect([header!.data[8], header!.data[9]]).toEqual([8, 6]);
    expect(rest.at(-1)!.type).toBe('IEND');
    const pixels = inflateSync(Buffer.concat(rest.filter((c) => c.type === 'IDAT').map((c) => c.data)));
    // One filter byte then four bytes a pixel, each row.
    expect(pixels.length).toBe(66 * (1 + 206 * 4));
    const frame = signatureFrame(strokes, 6)!;
    const { rgba } = rasterize(strokes, 6, frame);
    const rows = Array.from({ length: 66 }, (_, y) => pixels.subarray(y * 825 + 1, (y + 1) * 825));
    expect(Buffer.concat(rows).equals(Buffer.from(rgba))).toBe(true);
  });
});
