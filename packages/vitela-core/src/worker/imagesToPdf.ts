// "Images to PDF" across the worker boundary: the core's outcome
// (core/pdf-wasm/src/engine/images_to_pdf.rs) becomes the plain
// `ImagesToPdfResult` of core/types.ts, and the wasm object it came in is
// freed.

import { IMAGES_TO_PDF_INPUT_LIMIT_BYTES, type ImagesToPdfOptions, type ImagesToPdfResult } from '../core/types.js';
import type { Owned } from './pageText.js';

/** The core's outcome as core/pdf-wasm hands it over: a wasm object. */
export interface CoreImagesToPdfResult extends Owned {
  /** `undefined` (wasm-bindgen's `None`) when the PDF was made. */
  readonly unreadableIndex: number | null | undefined;
  readonly reason: string | null | undefined;
  /** The batch needs more memory than the core allows one job. */
  readonly tooLarge: boolean;
  takeBytes(): Uint8Array;
}

/** core/pdf-wasm's free function for it. */
export interface CoreImagesToPdfFunctions {
  /** Throws `UnsupportedOperation` (no images, an unknown option) and `SaveFailed`. */
  imagesToPdf(images: Uint8Array[], pageSize: string, margin: string): CoreImagesToPdfResult;
}

/** One PDF page per image, by the core; the wasm object is freed once read. */
export function imagesToPdf(
  functions: CoreImagesToPdfFunctions,
  images: readonly Uint8Array[],
  { pageSize, margin }: ImagesToPdfOptions,
): ImagesToPdfResult {
  // Refused before the copy into wasm memory, which an oversized batch could exhaust.
  const total = images.reduce((sum, image) => sum + image.byteLength, 0);
  if (total > IMAGES_TO_PDF_INPUT_LIMIT_BYTES) return { kind: 'tooLarge' };
  const outcome = functions.imagesToPdf([...images], pageSize, margin);
  try {
    if (outcome.tooLarge) return { kind: 'tooLarge' };
    const index = outcome.unreadableIndex;
    if (index === null || index === undefined) return { kind: 'created', bytes: outcome.takeBytes() };
    return { kind: 'unreadable', index, reason: outcome.reason ?? '' };
  } finally {
    outcome.free();
  }
}
