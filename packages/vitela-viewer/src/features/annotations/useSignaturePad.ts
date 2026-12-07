// The signature pad's ink while it is drawn: pointer events (mouse, pen or
// touch alike) turned into strokes in pad pixels, and the strokes painted on
// the pad's canvas. Local UI state of the signature dialog.
//
// The canvas keeps a fixed backing size (`PAD_WIDTH` × `PAD_HEIGHT`) and the
// stylesheet scales it to fit: strokes are in those pixels whatever the
// screen, so a signature makes the same PNG on a phone and a desktop. The
// pointer is captured on press, so a stroke that leaves the pad keeps
// drawing until it is released.

import { useCallback, useLayoutEffect, useRef, useState, type PointerEvent, type RefObject } from 'react';
import { hasInk, type PadPoint, type Stroke } from './signature';

/** The pad's backing size, in pad pixels (5:2, a signature line). */
export const PAD_WIDTH = 1000;
export const PAD_HEIGHT = 400;

/** The point of `event` on `canvas`, in pad pixels. */
function padPoint(canvas: HTMLCanvasElement, event: PointerEvent<HTMLCanvasElement>): PadPoint {
  const rect = canvas.getBoundingClientRect();
  // jsdom lays nothing out: a pad of no size is taken at its backing size.
  const sx = rect.width > 0 ? canvas.width / rect.width : 1;
  const sy = rect.height > 0 ? canvas.height / rect.height : 1;
  return { x: (event.clientX - rect.left) * sx, y: (event.clientY - rect.top) * sy };
}

function paint(canvas: HTMLCanvasElement, strokes: readonly Stroke[], width: number) {
  const context = canvas.getContext('2d');
  if (!context) return;
  context.clearRect(0, 0, canvas.width, canvas.height);
  // The ink is the page's black whatever the theme: the pad's own background is white.
  context.strokeStyle = '#000';
  context.fillStyle = '#000';
  context.lineWidth = width;
  context.lineCap = 'round';
  context.lineJoin = 'round';
  for (const stroke of strokes) {
    const [first, ...rest] = stroke;
    if (!first) continue;
    context.beginPath();
    if (rest.length === 0) {
      // A dot while the press has not moved yet (it is no ink until it does).
      context.arc(first.x, first.y, width / 2, 0, Math.PI * 2);
      context.fill();
      continue;
    }
    context.moveTo(first.x, first.y);
    for (const point of rest) context.lineTo(point.x, point.y);
    context.stroke();
  }
}

export interface SignaturePad {
  readonly canvas: RefObject<HTMLCanvasElement | null>;
  readonly strokes: readonly Stroke[];
  /** Whether a line has been drawn (a bare tap is not one). */
  readonly inked: boolean;
  readonly clear: () => void;
  readonly handlers: {
    readonly onPointerDown: (event: PointerEvent<HTMLCanvasElement>) => void;
    readonly onPointerMove: (event: PointerEvent<HTMLCanvasElement>) => void;
    readonly onPointerUp: (event: PointerEvent<HTMLCanvasElement>) => void;
    readonly onPointerCancel: (event: PointerEvent<HTMLCanvasElement>) => void;
  };
}

export function useSignaturePad(strokeWidth: number, enabled: boolean): SignaturePad {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [strokes, setStrokes] = useState<readonly Stroke[]>([]);
  /** The pointer drawing the current stroke, if any. */
  const drawing = useRef<number | null>(null);

  useLayoutEffect(() => {
    if (canvas.current) paint(canvas.current, strokes, strokeWidth);
  }, [strokes, strokeWidth]);

  const onPointerDown = useCallback(
    (event: PointerEvent<HTMLCanvasElement>) => {
      // The main button (or a touch or pen contact): a right-click draws nothing.
      if (!enabled || event.button !== 0 || drawing.current !== null) return;
      event.preventDefault();
      const target = event.currentTarget;
      target.setPointerCapture?.(event.pointerId);
      drawing.current = event.pointerId;
      const point = padPoint(target, event);
      setStrokes((drawn) => [...drawn, [point]]);
    },
    [enabled],
  );

  const onPointerMove = useCallback((event: PointerEvent<HTMLCanvasElement>) => {
    if (drawing.current !== event.pointerId) return;
    const point = padPoint(event.currentTarget, event);
    setStrokes((drawn) => [...drawn.slice(0, -1), [...(drawn.at(-1) ?? []), point]]);
  }, []);

  const onPointerUp = useCallback((event: PointerEvent<HTMLCanvasElement>) => {
    if (drawing.current !== event.pointerId) return;
    drawing.current = null;
    // A bare tap leaves no ink: drop it rather than keep a dot that is no line.
    setStrokes((drawn) => ((drawn.at(-1)?.length ?? 0) < 2 ? drawn.slice(0, -1) : drawn));
  }, []);

  const clear = useCallback(() => {
    drawing.current = null;
    setStrokes([]);
  }, []);

  return {
    canvas,
    strokes,
    inked: hasInk(strokes),
    clear,
    handlers: { onPointerDown, onPointerMove, onPointerUp, onPointerCancel: onPointerUp },
  };
}
