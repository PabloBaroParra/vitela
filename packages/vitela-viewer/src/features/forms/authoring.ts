// Form authoring's rules on the page as drawn (T-270): which kinds a field can
// be, the box each is placed with, and where a move or a resize puts it.
// Pure.
//
// Like the drawing tools (`drawing.ts`), everything is in points on the page
// as drawn, and the core turns it into PDF space whatever the page's
// `/Rotate`. Sizes are the native shells' (Windows' form placement). A
// field's box is its own frame, like a text box's: on a quarter-turned page
// it is drawn sideways (`drawnSize`), so the text pdfium paints in it runs
// with the page's own.

import type { FormFieldKind, PagePoint, PageRect, PageSize } from '@vitela/core';
import type { ViewerMessages } from '../../i18n/catalog';
import { clickRect, drawnSize, fitOnPage, type Size } from '../annotations/drawing';

/**
 * The kinds a field can be placed as, in the order the panel offers them:
 * the button's label, and the status while it is armed (a whole sentence per
 * kind, for the article Spanish needs).
 */
export const FIELD_KINDS = [
  { kind: 'text', label: 'forms.kindText', armed: 'forms.armedText' },
  { kind: 'checkbox', label: 'forms.kindCheckbox', armed: 'forms.armedCheckbox' },
  { kind: 'radio', label: 'forms.kindRadio', armed: 'forms.armedRadio' },
  { kind: 'dropdown', label: 'forms.kindDropdown', armed: 'forms.armedDropdown' },
] as const satisfies readonly {
  readonly kind: FormFieldKind;
  readonly label: keyof ViewerMessages;
  readonly armed: keyof ViewerMessages;
}[];

/** Each kind's box when placed with a click, in the field's own frame. */
const FIELD_SIZES: Readonly<Record<FormFieldKind, Size>> = {
  text: { width: 144, height: 36 },
  checkbox: { width: 18, height: 18 },
  radio: { width: 144, height: 48 },
  dropdown: { width: 144, height: 36 },
};

/** The status while `kind` is armed. */
export function armedKey(kind: FormFieldKind): (typeof FIELD_KINDS)[number]['armed'] {
  return FIELD_KINDS.find((entry) => entry.kind === kind)!.armed;
}

/** The box a field of `kind` takes when placed at `point`: its top-left corner there, on the page. */
export function placedRect(kind: FormFieldKind, point: PagePoint, page: PageSize): PageRect {
  return clickRect(point, drawnSize(FIELD_SIZES[kind], page.rotationDegrees), page);
}

/** `rect` moved so its top-left corner is at `point`, its size kept, on the page. */
export function movedRect(rect: PageRect, point: PagePoint, page: PageSize): PageRect {
  return clickRect(point, rect, page);
}

/** `rect` given `size` with its top-left corner kept (Android's resize), slid back onto the page if it runs off. */
export function resizedRect(rect: PageRect, size: Size, page: PageSize): PageRect {
  return fitOnPage({ left: rect.left, top: rect.top, width: size.width, height: size.height }, page);
}

/** A typed width and height in points, or `null` unless both are finite and positive. */
export function parseSize(width: string, height: string): Size | null {
  const w = Number(width.trim() === '' ? Number.NaN : width);
  const h = Number(height.trim() === '' ? Number.NaN : height);
  return Number.isFinite(w) && Number.isFinite(h) && w > 0 && h > 0 ? { width: w, height: h } : null;
}

/** A length in points as the panel shows it: at most one decimal. */
export function formatPt(value: number): string {
  return String(Math.round(value * 10) / 10);
}
