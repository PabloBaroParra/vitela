// The text layer over one page: search highlights, the selection, and the
// pointer input that selects text. Lives inside the page's slot, so it is
// mounted and unmounted with the page. Rects come from the engine already on
// the page as drawn; this only scales them by the zoom.
//
// A press starts a selection at once, dropping the one there was, except a
// finger's on the selected lines: that may be a long press, which opens their
// menu (`useSelectionMenu`; Android's while it is down, Windows' as it lifts),
// so it starts nothing until it travels or, still a tap, lifts.
// Nor does a Mac's Ctrl+click, which is its right click. A page that goes away
// under a drag (scrolled out) ends it.

import { memo, useEffect, useRef, type PointerEvent, type MouseEvent } from 'react';
import type { PagePoint, PageRects } from '@vitela/core';
import { isApplePlatform } from '../document/historyKeys';
import { toCssRects, toPagePoint } from './pageRects';
import { isOn, selectedLinesIn } from './selectedLines';
import type { TextInput } from './useTextSelection';

/** How far a finger on the selected lines travels before it is a drag, in CSS px. */
const TOUCH_SLOP_PX = 8;
/** A finger down this long is a long press, not a tap. */
const LONG_PRESS_MS = 500;

interface TextLayerProps {
  readonly pageIndex: number;
  /** CSS px per PDF point at the current zoom. */
  readonly scale: number;
  /** This page's search matches, one `PageRects` per match. */
  readonly hits?: readonly PageRects[];
  /** The current match, when it is on this page (one of `hits`). */
  readonly currentHit?: PageRects;
  readonly selection?: PageRects;
  /** `null` while the document withholds its text: nothing is selectable. */
  readonly input: TextInput | null;
}

export const TextLayer = memo(function TextLayer(props: TextLayerProps) {
  const { pageIndex, scale, hits, currentHit, selection, input } = props;
  const dragging = useRef(false);
  /** A finger down on the selected lines that has not travelled yet: where, on screen and on the page, and since when. */
  const held = useRef<{ readonly x: number; readonly y: number; readonly point: PagePoint; readonly since: number } | null>(null);
  /** The held finger opened a menu and is still down. */
  const longPressed = useRef(false);

  const latestInput = useRef(input);
  useEffect(() => {
    latestInput.current = input;
  });
  useEffect(
    () => () => {
      if (!dragging.current) return;
      dragging.current = false;
      latestInput.current?.finish();
    },
    [],
  );

  const pointOf = (event: PointerEvent<HTMLDivElement> | MouseEvent<HTMLDivElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    return toPagePoint(event.clientX - box.left, event.clientY - box.top, scale);
  };

  /** The held finger is a press after all: the selection starts where it landed. */
  const startHeld = () => {
    if (!held.current) return;
    input?.start(pageIndex, held.current.point);
    held.current = null;
    dragging.current = true;
  };

  const end = (event: PointerEvent<HTMLDivElement>, how: 'finish' | 'cancel') => {
    if (how === 'finish' && held.current && event.timeStamp - held.current.since < LONG_PRESS_MS) startHeld();
    held.current = null;
    if (!dragging.current) return;
    dragging.current = false;
    event.currentTarget.releasePointerCapture?.(event.pointerId);
    input?.[how]();
  };

  return (
    <div
      className="text-layer"
      data-selectable={input ? 'true' : 'false'}
      onPointerDown={(event) => {
        longPressed.current = false;
        if (!input || event.button !== 0 || !event.isPrimary) return;
        if (event.ctrlKey && isApplePlatform()) return;
        // Keep receiving moves when the pointer leaves the page mid-drag.
        event.currentTarget.setPointerCapture?.(event.pointerId);
        const { clientX: x, clientY: y } = event;
        if (event.pointerType === 'touch' && isOn(selectedLinesIn(event.currentTarget), x, y)) {
          held.current = { x, y, point: pointOf(event), since: event.timeStamp };
          return;
        }
        dragging.current = true;
        input.start(pageIndex, pointOf(event));
      }}
      onPointerMove={(event) => {
        const from = held.current;
        if (from && Math.hypot(event.clientX - from.x, event.clientY - from.y) > TOUCH_SLOP_PX) startHeld();
        if (dragging.current) input?.extend(pointOf(event));
      }}
      onPointerUp={(event) => end(event, 'finish')}
      onPointerCancel={(event) => end(event, 'cancel')}
      // The long press: the finger that lifts after it is no tap, whose
      // mouse events would take the focus from the menu, and so close it.
      onContextMenu={() => {
        longPressed.current = held.current !== null;
        held.current = null;
      }}
      onTouchEnd={(event) => {
        if (longPressed.current) event.preventDefault();
        longPressed.current = false;
      }}
      onDoubleClick={(event) => input?.selectWord(pageIndex, pointOf(event))}
    >
      {hits?.map((match, index) => (
        <Highlights
          key={index}
          rects={match}
          scale={scale}
          className={match === currentHit ? 'search-hit search-hit--current' : 'search-hit'}
        />
      ))}
      {selection && <Highlights rects={selection} scale={scale} className="text-selection" />}
    </div>
  );
});

function Highlights({ rects, scale, className }: { rects: PageRects; scale: number; className: string }) {
  return toCssRects(rects, scale).map((rect, index) => (
    <div key={index} className={className} style={{ ...rect }} aria-hidden="true" />
  ));
}
