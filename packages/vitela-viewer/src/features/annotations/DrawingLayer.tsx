// The armed tool's surface over one page: takes the pointer (pointer events,
// captured for the whole gesture), shows the stroke or box being drawn, and
// hands the finished gesture to the viewer with the page it began on. Sits
// on top of the page's other layers only while a drawing tool is armed, so
// text selection is out of reach until Select is chosen again.
//
// A gesture ends on pointerup; pointercancel or a lost pointer capture drop
// it without drawing anything.
//
// Drawn in an SVG whose units are the page's drawn points, like the
// annotation layer: the pointer is divided by the zoom (`toPagePoint`) and
// the rest is `drawing.ts`.

import { memo, useRef, useState, type PointerEvent } from 'react';
import type { PagePoint, PageSize, Rgb, StrokeStyle } from '@vitela/core';
import { commitOpenField } from '../save/commitOpenField';
import { toPagePoint } from '../text/pageRects';
import { extendStroke, finishGesture, type ArmedTool, type Gesture } from './drawing';
import { InkLine } from './InkLine';
import { DEFAULT_STROKE, lineProps, strokedBox } from './stroke';

interface DrawingLayerProps {
  readonly pageIndex: number;
  /** The page as drawn: its size in points and its turn. */
  readonly page: PageSize;
  /** What is at this position: recorded at the press, for the page-changed check. */
  readonly pageKey: string;
  /** CSS px per PDF point at the current zoom. */
  readonly scale: number;
  readonly tool: ArmedTool;
  readonly color: Rgb;
  /** The line `tool` draws; `null` when it draws none. */
  readonly stroke: StrokeStyle | null;
  /** The size of the text a box is for: it has room for it. */
  readonly textSizePt?: number;
  /** A new gesture cannot start: a step is running, or annotating is not allowed. */
  readonly busy: boolean;
  readonly onGesture: (pageIndex: number, pageKey: string, tool: ArmedTool, gesture: Gesture) => void;
}

/** The gesture under way: where the pointer has been. */
interface Trail {
  readonly pointerId: number;
  readonly pageKey: string;
  readonly points: readonly PagePoint[];
}

export const DrawingLayer = memo(function DrawingLayer(props: DrawingLayerProps) {
  const { pageIndex, page, pageKey, scale, tool, color, textSizePt, busy, onGesture } = props;
  const line = props.stroke ?? DEFAULT_STROKE;
  const [trail, setTrail] = useState<Trail | null>(null);
  // The gesture's own copy: moves in one frame must not read a stale state.
  const current = useRef<Trail | null>(null);

  const pointOf = (event: PointerEvent<HTMLDivElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    return toPagePoint(event.clientX - box.left, event.clientY - box.top, scale);
  };
  const update = (next: Trail | null) => {
    current.current = next;
    setTrail(next);
  };

  const end = (event: PointerEvent<HTMLDivElement>, keep: boolean) => {
    const drawn = current.current;
    if (!drawn || drawn.pointerId !== event.pointerId) return;
    event.currentTarget.releasePointerCapture?.(event.pointerId);
    const points = keep ? extendStroke(drawn.points, pointOf(event), page) : drawn.points;
    update(null);
    const gesture = keep ? finishGesture(tool, points, page, textSizePt) : null;
    if (gesture) onGesture(pageIndex, drawn.pageKey, tool, gesture);
  };

  // The browser took the pointer away (a system gesture, the element went
  // away): the gesture is dropped, never finished, so the next press starts.
  const lost = (event: PointerEvent<HTMLDivElement>) => {
    if (current.current?.pointerId === event.pointerId) update(null);
  };

  const preview = trail && finishGesture(tool, trail.points, page, textSizePt);
  return (
    <div
      className="drawing-layer"
      data-tool={tool}
      data-busy={busy ? 'true' : 'false'}
      onPointerDown={(event) => {
        if (busy || event.button !== 0 || !event.isPrimary || current.current) return;
        // No text selection, no focus move, no native drag while drawing.
        event.preventDefault();
        // So the size still being typed is told it was left: it is this box's.
        if (tool === 'freeText') commitOpenField();
        event.currentTarget.setPointerCapture?.(event.pointerId);
        update({ pointerId: event.pointerId, pageKey, points: extendStroke([], pointOf(event), page) });
      }}
      onPointerMove={(event) => {
        const drawn = current.current;
        if (!drawn || drawn.pointerId !== event.pointerId) return;
        update({ ...drawn, points: extendStroke(drawn.points, pointOf(event), page) });
      }}
      onPointerUp={(event) => end(event, true)}
      onPointerCancel={(event) => end(event, false)}
      onLostPointerCapture={lost}
    >
      {trail && (
        <svg
          className="drawing-layer__preview"
          viewBox={`0 0 ${page.widthPt} ${page.heightPt}`}
          preserveAspectRatio="none"
          aria-hidden="true"
        >
          {tool === 'ink' ? (
            <InkLine points={trail.points} stroke={line} color={color} />
          ) : (
            preview?.kind === 'box' &&
            (tool === 'shape' ? (
              <rect {...lineProps(line, color)} {...strokedBox(preview.rect, line.widthPt)} />
            ) : (
              <rect
                className="drawing-layer__box"
                x={preview.rect.left}
                y={preview.rect.top}
                width={preview.rect.width}
                height={preview.rect.height}
              />
            ))
          )}
        </svg>
      )}
    </div>
  );
});
