// Cropping an image already on a page, across the worker boundary: how it is
// cropped, doing it, which also answers what the image is called after it,
// and the page drawn with the whole of it.
//
// Every rule is the core's (core/pdf-wasm/src/model/crop.rs), which side is
// "left" on a turned page or of a turned image too: the lengths cross as they
// are, only the corners go through the page's frame. This moves the values
// across and frees what it read.

import type { ContentMembers, CropEdit, CropOffer, CropRefusal, PagePoint, RenderedPage } from '../core/types.js';
import type { PageFrame } from './annotations.js';
import type { Owned } from './pageText.js';
import { members, type CoreContentMembers } from './textStyle.js';

/** core/pdf-wasm's `CropOfferEntry`. */
export interface CoreCropOffer extends Owned {
  readonly refusal: string | undefined;
  /** `left, top, right, bottom`. */
  readonly hidden: Float64Array;
  /** `x, y, …` in PDF space, from the corner drawn at the top left on clockwise. */
  readonly corners: Float64Array | undefined;
  readonly least: number;
}

/** core/pdf-wasm's `RenderedPage`. */
export interface CoreRenderedPage extends Owned {
  readonly width: number;
  readonly height: number;
  takeRgba(): Uint8Array;
}

/** The `Engine` methods this surface uses. */
export interface CoreCrops {
  cropOffer(doc: number, page: number, imageId: number): CoreCropOffer;
  cropImage(doc: number, page: number, imageId: number, left: number, top: number, right: number, bottom: number): CoreContentMembers;
  renderUncropped(doc: number, page: number, imageId: number, dpi: number, hideAnnotations?: boolean): CoreRenderedPage;
}

/** Copies an offer into plain values, its corners on the page as drawn, and frees it. */
export function cropOffer(offer: CoreCropOffer, frame: PageFrame): CropOffer {
  try {
    const [left, top, right, bottom] = offer.hidden;
    return {
      // The core's names are the type's (`crop_refusal_name` in error.rs).
      refusal: (offer.refusal ?? null) as CropRefusal | null,
      hidden: { left: left!, top: top!, right: right!, bottom: bottom! },
      corners: offer.corners ? (frame.pointsFromPdf(offer.corners) as unknown as readonly [PagePoint, PagePoint, PagePoint, PagePoint]) : null,
      least: offer.least,
    };
  } finally {
    offer.free();
  }
}

/** Records `edit` on `document` and answers what its image is called now. */
export function cropImage(core: CoreCrops, document: number, { page, imageId, hidden }: CropEdit): ContentMembers | null {
  return members(core.cropImage(document, page, imageId, hidden.left, hidden.top, hidden.right, hidden.bottom));
}

/** Moves a page's pixels out of the core, and frees it. */
export function renderedPage(page: CoreRenderedPage): RenderedPage {
  try {
    const rgba = page.takeRgba();
    return {
      width: page.width,
      height: page.height,
      rgba: new Uint8ClampedArray(rgba.buffer, rgba.byteOffset, rgba.byteLength),
    };
  } finally {
    page.free();
  }
}
