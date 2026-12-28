// What each way of editing an annotation asks of the core, as a function of
// the annotation as it is when the edit's turn in the queue comes
// (`useAnnotationEdits.change`): a key pressed twice builds its second move
// from where the first one left the annotation. `null` asks for nothing, so
// nothing is recorded: a drag back to where it began, a nudge against the
// page's edge, the colour, line or text it already has, or an edit the kind does
// not take (the core refuses those). Pure.

import type { Annotation, AnnotationEdit, FreeTextStyle, PageRect, PageSize, Rgb, StrokeStyle } from '@vitela/core';
import {
  annotationBounds,
  canResize,
  canRetext,
  clampMove,
  colorOf,
  cornerPoint,
  keepsProportions,
  resizedBy,
  resizedRect,
  resizeFloor,
  type Corner,
} from './editGeometry';
import { sameColor } from './geometry';

/** Builds an edit of `current` on `page` (its page as drawn); `null` for nothing to do. */
export type EditBuild = (current: Annotation, page: PageSize) => AnnotationEdit | null;

/** Less than this, in points, is rounding and not a change. */
const NEGLIGIBLE_PT = 0.001;
const negligible = (...lengths: number[]) => lengths.every((length) => Math.abs(length) < NEGLIGIBLE_PT);

function moveEdit(id: number, dx: number, dy: number): AnnotationEdit | null {
  return negligible(dx, dy) ? null : { kind: 'moveAnnotation', id, dx, dy };
}

export function moveBy(dx: number, dy: number): EditBuild {
  return (current, page) => {
    const move = clampMove(annotationBounds(current), dx, dy, page);
    return moveEdit(current.id, move.dx, move.dy);
  };
}

/** How far a copy lands from its original, right and down as drawn: the Linux shell's step (`DUPLICATE_STEP_PT`). */
export const DUPLICATE_STEP_PT = 10;

/** A copy one step right and down, slid back onto the page: at its bottom-right corner copies pile up. */
export const duplicate: EditBuild = (current, page) => ({
  kind: 'duplicateAnnotation',
  id: current.id,
  ...clampMove(annotationBounds(current), DUPLICATE_STEP_PT, DUPLICATE_STEP_PT, page),
});

/** Puts the top-left corner at (`left`, `top`). */
export function moveTo(left: number, top: number): EditBuild {
  return (current) => {
    const bounds = annotationBounds(current);
    return moveEdit(current.id, left - bounds.left, top - bounds.top);
  };
}

function resizeEdit(current: Annotation, rectOf: (rect: PageRect) => PageRect) {
  if (!canResize(current)) return null;
  const before = annotationBounds(current);
  const rect = rectOf(before);
  const same = negligible(
    rect.left - before.left,
    rect.top - before.top,
    rect.width - before.width,
    rect.height - before.height,
  );
  return same ? null : ({ kind: 'resizeAnnotation', id: current.id, rect } as const);
}

/** Grows the box by `dw` × `dh` points at `corner` (negative shrinks), the opposite corner kept. */
export function resizeBy(corner: Corner, dw: number, dh: number): EditBuild {
  return (current, page) =>
    resizeEdit(current, (rect) =>
      resizedBy(rect, corner, dw, dh, resizeFloor(current, page.rotationDegrees), page, keepsProportions(current)),
    );
}

/** Gives the box a size, its top-left corner kept. */
export function resizeTo(width: number, height: number): EditBuild {
  return (current) => resizeEdit(current, ({ left, top }) => ({ left, top, width, height }));
}

/** A drag by (`dx`, `dy`): of the annotation itself, or of one of its corners. */
export function dragBuild(corner: Corner | null, dx: number, dy: number): EditBuild {
  if (!corner) return moveBy(dx, dy);
  return (current, page) =>
    resizeEdit(current, (rect) => {
      const from = cornerPoint(rect, corner);
      const floor = resizeFloor(current, page.rotationDegrees);
      return resizedRect(rect, corner, { x: from.x + dx, y: from.y + dy }, floor, page, keepsProportions(current));
    });
}

/** Leaves the box where a drag of `corner` showed it, `shown`, or as near as the text it has by then allows. */
export function resizeAsShown(corner: Corner, shown: PageRect): EditBuild {
  return (current, page) => {
    const floor = resizeFloor(current, page.rotationDegrees);
    return resizeEdit(current, () => resizedRect(shown, corner, cornerPoint(shown, corner), floor, page, false));
  };
}

export function recolor(color: Rgb): EditBuild {
  return (current, page) => {
    if (current.kind === 'freeText') return restyleText({ color })(current, page);
    const before = colorOf(current);
    if (!before || sameColor(before, color)) return null;
    return { kind: 'recolorAnnotation', id: current.id, color };
  };
}

/** Changes what `change` names of the line of a shape or ink. */
export function restroke(change: Partial<StrokeStyle>): EditBuild {
  return (current) => {
    if (!('stroke' in current)) return null;
    const next = { ...current.stroke, ...change };
    const { widthPt, opacityPercent, dash } = current.stroke;
    if (next.widthPt === widthPt && next.opacityPercent === opacityPercent && next.dash === dash) return null;
    return { kind: 'restrokeAnnotation', id: current.id, stroke: change };
  };
}

/** Changes what `change` names of the look of a text box's text. */
export function restyleText(change: Partial<FreeTextStyle>): EditBuild {
  return (current) => {
    if (current.kind !== 'freeText') return null;
    const { font, sizePt, color } = { ...current.style, ...change };
    if (font === current.style.font && sizePt === current.style.sizePt && sameColor(color, current.style.color)) return null;
    return { kind: 'restyleFreeText', id: current.id, style: change };
  };
}

export function retext(contents: string): EditBuild {
  return (current) => {
    if (!canRetext(current) || !('contents' in current) || current.contents === contents) return null;
    return { kind: 'retextAnnotation', id: current.id, contents };
  };
}

export const remove: EditBuild = (current) => ({ kind: 'removeAnnotation', id: current.id });
