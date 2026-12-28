// What the "Edit content" mode lays over an image being cropped: the whole of
// it, what would be hidden shaded, a handle on each side and corner, and
// Apply and Cancel beside it. Presentational but for `WholeImage`, which asks
// for the hidden part's pixels.
//
// Each handle's target is 44 px, for a finger, and they never overlap: on a
// small image they go outwards, and a side with no room between its corners
// has none (`cropHandles`). They are pointer-only: the fields in the tools
// panel do the same from the keyboard. A press on the image does nothing, so
// that a handle missed by a little neither moves it nor lets it go.

import { useEffect, useRef, useState, type PointerEvent, type SyntheticEvent } from 'react';
import type { PagePoint, RenderedPage } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { paintPage } from '../render/paint';
import { boxOf, cropHandles, shownPart, TARGET_PX, turnOf, type CropHandle, type Quad } from './cropBox';
import { ItemToolbar } from './ItemToolbar';
import { isDrag } from './textRuns';
import type { ContentCrop, CropFrame } from './useContentCrop';

const LABELS = {
  nw: 'content.cropHandleNw',
  n: 'content.cropHandleN',
  ne: 'content.cropHandleNe',
  e: 'content.cropHandleE',
  se: 'content.cropHandleSe',
  s: 'content.cropHandleS',
  sw: 'content.cropHandleSw',
  w: 'content.cropHandleW',
} as const satisfies Record<CropHandle, string>;

interface CropOverlayProps {
  readonly crop: ContentCrop;
  readonly frame: CropFrame;
  /** CSS px per PDF point. */
  readonly scale: number;
  /** Draws the page with the whole image in sight. */
  readonly renderWhole: (pageIndex: number, imageId: number) => Promise<RenderedPage>;
}

const stop = (event: SyntheticEvent) => event.stopPropagation();

export function CropOverlay({ crop, frame, scale, renderWhole }: CropOverlayProps) {
  const t = useT();
  const { whole, hidden, signature } = frame;
  const px = (quad: readonly PagePoint[]) => quad.map(({ x, y }) => `${x * scale},${y * scale}`);
  const outline = px(whole);
  const part = px(shownPart(whole, hidden));
  const handles = cropHandles(whole, hidden, scale, frame.held);
  const drag = useCropDrag(crop, signature, scale);
  // The toolbar keeps clear of the handles.
  const { left, top, width, height } = boxOf(whole);
  const room = TARGET_PX / scale;
  const clear = { left, top: top - room, width, height: height + 2 * room };
  return (
    <>
      {frame.partly && <WholeImage key={signature} frame={frame} scale={scale} render={renderWhole} />}
      <svg className="crop-frame" aria-hidden="true">
        <polygon className="crop-cover" points={outline.join(' ')} onPointerDown={stopPress} onPointerMove={stop} onPointerUp={stop} onDoubleClick={stop} />
        <path className="crop-shade" fillRule="evenodd" d={`M${outline.join('L')}ZM${part.join('L')}Z`} />
        <polygon className="crop-edge" points={part.join(' ')} />
        {handles.map(({ handle, dot }) => (
          <rect key={handle} className="crop-dot" x={dot.x - 5} y={dot.y - 5} width={10} height={10} transform={`rotate(${turnOf(whole)} ${dot.x} ${dot.y})`} />
        ))}
      </svg>
      {handles.map(({ handle, x, y }) => (
        <button
          key={handle}
          type="button"
          tabIndex={-1}
          className="crop-handle"
          aria-label={t(LABELS[handle])}
          style={{ left: x - TARGET_PX / 2, top: y - TARGET_PX / 2, transform: `rotate(${turnOf(whole)}deg)`, cursor: cursorOf(handle, whole) }}
          {...drag(handle)}
          onDoubleClick={stop}
        />
      ))}
      <ItemToolbar label={t('content.cropGroup')} rect={clear} scale={scale}>
        <button type="button" onMouseDown={keepFocus} onClick={crop.beside.apply}>
          {t('content.applyCrop')}
        </button>
        <button type="button" onMouseDown={keepFocus} onClick={crop.beside.cancel}>
          {t('common.cancel')}
        </button>
      </ItemToolbar>
    </>
  );
}

/** A press on the image itself: not the page's, and it takes the focus nowhere. */
function stopPress(event: PointerEvent) {
  event.stopPropagation();
  event.preventDefault();
}

/** Leaves the focus in a field being typed in: applying the crop takes what it says, or puts it back. */
const keepFocus = (event: SyntheticEvent) => event.preventDefault();

/** The cursor of the way `handle` goes over the page. */
function cursorOf(handle: CropHandle, whole: Quad): string {
  const ways = ['ew-resize', 'nwse-resize', 'ns-resize', 'nesw-resize'] as const;
  const way = { e: 0, se: 1, s: 2, sw: 3, w: 4, nw: 5, n: 6, ne: 7 }[handle];
  return ways[(way + Math.round(turnOf(whole) / 45) + 8) % 4]!;
}

/** Follows the handle the pointer holds. Of another image, or another crop, it is over. */
function useCropDrag(crop: ContentCrop, signature: string, scale: number) {
  const held = useRef<{ readonly signature: string; readonly handle: CropHandle; readonly pointerId: number; readonly x: number; readonly y: number; moved: boolean } | null>(null);
  // Gone from the screen with its page, a handle hears no release.
  const { letGo } = crop;
  const release = useRef(letGo);
  useEffect(() => {
    release.current = letGo;
  });
  useEffect(() => () => release.current(), []);
  const follow = (event: PointerEvent, handle: CropHandle) => {
    const grab = held.current;
    if (!grab || grab.pointerId !== event.pointerId || grab.handle !== handle || grab.signature !== signature) return false;
    const [dx, dy] = [event.clientX - grab.x, event.clientY - grab.y];
    grab.moved ||= isDrag(dx, dy);
    if (grab.moved) crop.drag(dx / scale, dy / scale);
    return true;
  };
  return (handle: CropHandle) => ({
    onPointerDown: (event: PointerEvent<HTMLButtonElement>) => {
      stopPress(event);
      if (event.button !== 0 || !event.isPrimary || !crop.grab(handle)) return;
      event.currentTarget.setPointerCapture?.(event.pointerId);
      held.current = { signature, handle, pointerId: event.pointerId, x: event.clientX, y: event.clientY, moved: false };
    },
    onPointerMove: (event: PointerEvent<HTMLButtonElement>) => {
      event.stopPropagation();
      follow(event, handle);
    },
    onPointerUp: (event: PointerEvent<HTMLButtonElement>) => {
      event.stopPropagation();
      if (!follow(event, handle)) return;
      held.current = null;
      crop.letGo();
    },
    onPointerCancel: (event: PointerEvent<HTMLButtonElement>) => {
      if (held.current?.pointerId !== event.pointerId) return;
      held.current = null;
      crop.letGo(true);
    },
  });
}

/** The image with nothing hidden, over the page as it is. Without it only the shade says what is hidden. */
function WholeImage({ frame: { pageIndex, imageId, whole }, scale, render }: { readonly frame: CropFrame; readonly scale: number; readonly render: CropOverlayProps['renderWhole'] }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [painted, setPainted] = useState(false);
  useEffect(() => {
    let live = true;
    render(pageIndex, imageId).then(
      (page) => {
        if (!live || !canvas.current) return;
        paintPage(canvas.current, page);
        setPainted(true);
      },
      // It cannot be drawn without saving first: the crop can still be changed.
      () => {},
    );
    return () => {
      live = false;
    };
  }, [render, pageIndex, imageId]);
  const clip = whole.map(({ x, y }) => `${x * scale}px ${y * scale}px`).join(', ');
  return <canvas ref={canvas} className="crop-whole" aria-hidden="true" data-painted={painted} style={{ clipPath: `polygon(${clip})` }} />;
}
