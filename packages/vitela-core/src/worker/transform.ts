// Mirroring and turning the images and shapes already on a page, across the
// worker boundary: whether a selection can be, how one image lies, and doing
// it, which also answers what the selection is called after it.
//
// Every rule is the core's (core/pdf-wasm/src/model/transform.rs), what
// "horizontal" and "clockwise" are on a turned page too: neither goes through
// the page's frame here. This only moves the values across and frees what it
// read.

import type { ContentMembers, TransformEdit, TransformOffer, TransformRefusal } from '../core/types.js';
import { memberIds } from './content.js';
import type { Owned } from './pageText.js';
import { members, type CoreContentMembers } from './textStyle.js';

/** core/pdf-wasm's `TransformOfferEntry`. */
export interface CoreTransformOffer extends Owned {
  readonly refusal: string | undefined;
  readonly angle: number | undefined;
  readonly oblique: boolean;
}

/** The `Engine` methods this surface uses. */
export interface CoreTransforms {
  transformOffer(
    doc: number,
    page: number,
    runIds: Float64Array,
    imageIds: Float64Array,
    pathIds: Float64Array,
  ): CoreTransformOffer;
  mirrorContent(
    doc: number,
    page: number,
    runIds: Float64Array,
    imageIds: Float64Array,
    pathIds: Float64Array,
    horizontal: boolean,
  ): CoreContentMembers;
  turnContent(
    doc: number,
    page: number,
    runIds: Float64Array,
    imageIds: Float64Array,
    pathIds: Float64Array,
    degrees: number,
  ): CoreContentMembers;
}

/** Copies an offer into plain values, and frees it. */
export function transformOffer(offer: CoreTransformOffer): TransformOffer {
  try {
    // The core's names are the type's (`transform_block_name` in error.rs).
    return { refusal: (offer.refusal ?? null) as TransformRefusal | null, angle: offer.angle ?? null, oblique: offer.oblique };
  } finally {
    offer.free();
  }
}

/** Records `edit` on `document` and answers what its members are called now. */
export function transformContent(core: CoreTransforms, document: number, { page, members: of, change }: TransformEdit): ContentMembers | null {
  const ids = memberIds(of);
  return members(
    'mirror' in change ? core.mirrorContent(document, page, ...ids, change.mirror === 'horizontal') : core.turnContent(document, page, ...ids, change.turn),
  );
}
