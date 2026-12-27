// A flattened copy across the worker boundary: the core's bytes and report
// (core/pdf-wasm/src/dto/flatten.rs) become the plain value in
// core/types.ts, and the wasm object is freed.

import type { FlattenedDocument } from '../core/types.js';
import type { Owned } from './pageText.js';

/** core/pdf-wasm's `FlattenedDocument`. */
export interface CoreFlattenedDocument extends Owned {
  readonly flattened: number;
  readonly keptWithoutAppearance: number;
  readonly keptHidden: number;
  readonly signed: boolean;
  takeBytes(): Uint8Array;
}

/** The core's flattened copy as a plain value, freeing it. */
export function flattenedDocument(copy: CoreFlattenedDocument): FlattenedDocument {
  try {
    const { flattened, keptWithoutAppearance, keptHidden, signed } = copy;
    return { bytes: copy.takeBytes(), flattened, keptWithoutAppearance, keptHidden, signed };
  } finally {
    copy.free();
  }
}
