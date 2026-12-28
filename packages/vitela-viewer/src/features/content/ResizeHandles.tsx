// The resize handles of a selected image or path in the "Edit content" mode
// (B26 T-260, T-263): `useHandleDrag` follows a handle the pointer holds and
// reports the box it is let go at; `ResizeHandles` draws the handles and the
// box being dragged, whose sides snap to the edges on the page (`snapping`)
// unless Alt is held. Presentational: which box a drag means (an image keeps
// its proportions, a rule stays flat) is the caller's `boxOf`, and what it
// records is the container's.

import type { ContentImage, ContentPath, PageRect } from '@vitela/core';
import { useEffect, useState, type PointerEvent } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { gripOf, travelOf, useDragKeys, useSnapLines, type Grip } from './dragTravel';
import { handleBox, type ImageHandle } from './images';
import { SnapGuides } from './SnapGuides';
import { NO_GUIDES, snapSize, type DragKeys, type Guides, type SnapPage } from './snapping';

/** Each handle's label. */
const HANDLE_LABELS = {
  nw: 'content.resizeNw',
  n: 'content.resizeN',
  ne: 'content.resizeNe',
  e: 'content.resizeE',
  se: 'content.resizeSe',
  s: 'content.resizeS',
  sw: 'content.resizeSw',
  w: 'content.resizeW',
} as const satisfies Record<ImageHandle, string>;

/** A handle being dragged. */
interface Grab {
  /** The item it resizes. */
  readonly item: number;
  readonly handle: ImageHandle;
  readonly pointerId: number;
  readonly grip: Grip;
}

/** The box `handle` dragged by `dx, dy` points gives, Shift held or not. */
export type BoxOf = (handle: ImageHandle, dx: number, dy: number, shift: boolean) => PageRect;

interface HandleDragInput {
  readonly item: ContentImage | ContentPath;
  readonly boxOf: BoxOf;
  /** Whether that box keeps the item's proportions. */
  readonly keeps: (handle: ImageHandle, shift: boolean) => boolean;
  /** CSS px per PDF point. */
  readonly scale: number;
  readonly onResize: (rect: PageRect) => void;
  readonly offered: readonly ImageHandle[];
  /** The page it is on, whose edges a side snaps to; absent: to nothing. */
  readonly snapTo?: SnapPage;
}

/** Follows the handle the pointer holds: the box it would give now (`preview`) and the edges that is on (`guides`), and the box it is let go at (`onResize`). Once another `item` is selected, or the handle is not `offered`, the drag is over. */
export function useHandleDrag({ item, boxOf, keeps, scale, onResize, offered, snapTo }: HandleDragInput) {
  const [held, setGrab] = useState<Grab | null>(null);
  const [shown, setPreview] = useState<{ readonly rect: PageRect; readonly guides: Guides } | null>(null);
  const grab = held?.item === item.id && offered.includes(held.handle) ? held : null;
  const preview = grab && shown;
  const cut = held !== null && grab === null;
  useEffect(() => {
    if (!cut) return;
    // For good: it must not come back with the handle.
    setGrab(null);
    setPreview(null);
  }, [cut]);
  const linesOf = useSnapLines(snapTo, item);
  /** What the held handle gives now; `null` while it is still a press. */
  const at = ({ handle, grip }: Grab, { shiftKey, altKey }: DragKeys) => {
    const travel = travelOf(grip, scale, preview !== null);
    if (!travel) return null;
    if (travel.isBack && !altKey) return { rect: item.rect, guides: NO_GUIDES };
    const rect = boxOf(handle, travel.dx, travel.dy, shiftKey);
    const lines = altKey || rect === item.rect ? null : linesOf();
    return lines ? snapSize(item.rect, rect, handle, lines, grip.reach / scale, keeps(handle, shiftKey)) : { rect, guides: NO_GUIDES };
  };
  useDragKeys((keys) => {
    const now = grab && at(grab, keys);
    if (now) setPreview(now);
    return now !== null;
  });
  const handlers = (handle: ImageHandle) => ({
    onPointerDown: (event: PointerEvent<HTMLButtonElement>) => {
      // The handle is not the page: the press neither selects nor drags the item.
      event.stopPropagation();
      event.preventDefault();
      if (event.button !== 0 || !event.isPrimary) return;
      event.currentTarget.setPointerCapture?.(event.pointerId);
      setPreview(null);
      setGrab({ item: item.id, handle, pointerId: event.pointerId, grip: gripOf(event, scale) });
    },
    onPointerMove: (event: PointerEvent<HTMLButtonElement>) => {
      event.stopPropagation();
      if (!grab || grab.pointerId !== event.pointerId) return;
      grab.grip.last = event;
      setPreview(at(grab, event));
    },
    onPointerUp: (event: PointerEvent<HTMLButtonElement>) => {
      event.stopPropagation();
      if (!grab || grab.pointerId !== event.pointerId) return;
      grab.grip.last = event;
      const ended = at(grab, event);
      setGrab(null);
      setPreview(null);
      if (ended) onResize(ended.rect);
    },
    onPointerCancel: () => {
      setGrab(null);
      setPreview(null);
    },
  });
  return { preview: preview?.rect ?? null, guides: preview?.guides ?? NO_GUIDES, handlers };
}

export type HandleDrag = ReturnType<typeof useHandleDrag>;

interface ResizeHandlesProps {
  readonly rect: PageRect;
  /** CSS px per PDF point. */
  readonly scale: number;
  readonly handles: readonly ImageHandle[];
  readonly drag: HandleDrag;
  /** Another step is still running: the box is drawn, no handle is offered. */
  readonly busy: boolean;
}

export function ResizeHandles({ rect, scale, handles, drag, busy }: ResizeHandlesProps) {
  const t = useT();
  const { preview, guides } = drag;
  return (
    <>
      {preview && (
        <div
          className="image-edit__preview"
          style={{ left: preview.left * scale, top: preview.top * scale, width: preview.width * scale, height: preview.height * scale }}
        />
      )}
      <SnapGuides guides={guides} scale={scale} />
      {!busy &&
        handles.map((handle) => (
          <button
            key={handle}
            type="button"
            // Pointer-only: the keyboard moves the item with the arrows.
            tabIndex={-1}
            className={`image-edit__handle image-edit__handle--${handle}`}
            aria-label={t(HANDLE_LABELS[handle])}
            style={handleBox(rect, handle, scale)}
            {...drag.handlers(handle)}
            onDoubleClick={(event) => event.stopPropagation()}
          />
        ))}
    </>
  );
}
