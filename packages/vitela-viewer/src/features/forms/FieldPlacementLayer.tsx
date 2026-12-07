// Over one page while a form field is armed (T-270): takes the pointer like
// the drawing layer does, and hands the click — where the press was let go,
// kept on the page — to the forms authoring with the page it was made on.
// Presentational.

import { memo, useRef, type PointerEvent } from 'react';
import type { PagePoint, PageSize } from '@vitela/core';
import { clampPoint } from '../annotations/drawing';
import { toPagePoint } from '../text/pageRects';

/** What the layer needs from the viewer, the same for every page it covers. */
export interface FieldPlacementInput {
  /** `place` puts a new field, `move` the armed one (on its own page only). */
  readonly mode: 'place' | 'move';
  /** The only page a move may land on; `null` for a placement. */
  readonly pageIndex: number | null;
  /** A step is running: a click now would be refused. */
  readonly busy: boolean;
  readonly onClick: (pageIndex: number, pageKey: string, point: PagePoint) => void;
}

interface FieldPlacementLayerProps {
  readonly pageIndex: number;
  readonly page: PageSize;
  readonly pageKey: string;
  /** CSS px per PDF point at the current zoom. */
  readonly scale: number;
  readonly input: FieldPlacementInput;
}

export const FieldPlacementLayer = memo(function FieldPlacementLayer({ pageIndex, page, pageKey, scale, input }: FieldPlacementLayerProps) {
  // The page at the press: a click lands on the page it began on.
  const pressed = useRef<{ readonly pointerId: number; readonly pageKey: string } | null>(null);
  const pointOf = (event: PointerEvent<HTMLDivElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    return clampPoint(toPagePoint(event.clientX - box.left, event.clientY - box.top, scale), page);
  };
  return (
    <div
      className="field-placement-layer"
      data-mode={input.mode}
      data-busy={input.busy ? 'true' : 'false'}
      aria-hidden="true"
      onPointerDown={(event) => {
        if (input.busy || event.button !== 0 || !event.isPrimary || pressed.current) return;
        event.preventDefault();
        event.currentTarget.setPointerCapture?.(event.pointerId);
        pressed.current = { pointerId: event.pointerId, pageKey };
      }}
      onPointerUp={(event) => {
        const press = pressed.current;
        if (!press || press.pointerId !== event.pointerId) return;
        pressed.current = null;
        event.currentTarget.releasePointerCapture?.(event.pointerId);
        input.onClick(pageIndex, press.pageKey, pointOf(event));
      }}
      onPointerCancel={() => {
        pressed.current = null;
      }}
      onLostPointerCapture={(event) => {
        if (pressed.current?.pointerId === event.pointerId) pressed.current = null;
      }}
    />
  );
});
