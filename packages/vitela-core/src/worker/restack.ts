// What is painted over what on a page, across the worker boundary: which ways
// a selection can go, and sending it there, which also answers what the
// selection is called after it.
//
// Every rule is the core's (core/pdf-wasm/src/model/restack.rs). This only
// moves the values across and frees what it read.

import type { ContentMembers, RestackEdit, RestackOffer, RestackRefusal, RestackTo } from '../core/types.js';
import { memberIds } from './content.js';
import type { Owned } from './pageText.js';
import { members, type CoreContentMembers } from './textStyle.js';

/** core/pdf-wasm's `RestackOfferEntry`: the name of each refusal, `undefined` where it can go. */
export type CoreRestackOffer = Owned & Readonly<Record<RestackTo, string | undefined>>;

/** The `Engine` methods this surface uses. */
export interface CoreRestacks {
  /** `undefined` (wasm-bindgen's `None`) when the page cannot say without trying. */
  restackOffer(
    doc: number,
    page: number,
    runIds: Float64Array,
    imageIds: Float64Array,
    pathIds: Float64Array,
  ): CoreRestackOffer | null | undefined;
  restackContent(
    doc: number,
    page: number,
    runIds: Float64Array,
    imageIds: Float64Array,
    pathIds: Float64Array,
    to: RestackTo,
  ): CoreContentMembers;
}

/** Copies an offer into plain values, and frees it. */
export function restackOffer(offer: CoreRestackOffer | null | undefined): RestackOffer | null {
  if (!offer) return null;
  try {
    // The core's names are the type's (`restack_refusal_name` in error.rs).
    const refusal = (to: RestackTo) => (offer[to] ?? null) as RestackRefusal | null;
    return { forward: refusal('forward'), backward: refusal('backward'), toFront: refusal('toFront'), toBack: refusal('toBack') };
  } finally {
    offer.free();
  }
}

/** Records `edit` on `document` and answers what its members are called now. */
export function restackContent(core: CoreRestacks, document: number, edit: RestackEdit): ContentMembers | null {
  return members(core.restackContent(document, edit.page, ...memberIds(edit.members), edit.to));
}
