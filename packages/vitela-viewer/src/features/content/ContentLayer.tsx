// One page's layer of the "Edit content" mode (B26 T-258b..T-262): over
// everything else on the page while the mode is on, it takes the pointer,
// outlines the item under it and what is selected — one item, or a group of
// several, each in its kind's style, the group inside a dashed box — and
// reports a press (with SHIFT or CTRL/⌘: a toggle), a double-click, a
// marquee dragged from where nothing is, and a drag of the selected run,
// image, path or group (its outlines follow the pointer until it is let go,
// snapping to what is on the page: `snapping`). SHIFT with a press on what is
// selected is a toggle only if no drag follows. What
// else the selected item has — its toolbar, its editor — comes in as
// `children`. Presentational: what is under a point, and what a drag
// records, is the container's to decide.
//
// On a touch screen a finger pans the page (the layer lets the browser
// scroll both ways), so a touch selects only when it is lifted without the
// browser having taken it for a scroll (a tap), draws no marquee, and only
// the selection's box (`.content-grab`, which keeps the browser out) takes
// the finger for a drag, as an annotation does and the Android app does.

import type { ContentItem, PagePoint, PageRect, PageSize } from '@vitela/core';
import { useRef, useState, type MouseEvent, type PointerEvent, type ReactNode } from 'react';
import { toPagePoint } from '../text/pageRects';
import { gripOf, travelOf, useDragKeys, useSnapLines, type Grip } from './dragTravel';
import { HIT_SLOP_PT, hits, itemAt, type PageContentState } from './contentModel';
import { pressWaits } from './pendingPress';
import { boundsOf, marqueeRect } from './selection';
import { SnapGuides } from './SnapGuides';
import { NO_GUIDES, snapMove, type DragKeys, type Guides, type Place } from './snapping';
import { isDrag } from './textRuns';

/** What the content layer needs from the viewer, the same for every page. */
export interface ContentInput {
  readonly onHover: (pageIndex: number, point: PagePoint | null) => void;
  readonly onSelect: (pageIndex: number, point: PagePoint) => void;
  /** A press with SHIFT or CTRL/⌘: the item there joins the selection, or leaves it. */
  readonly onToggle: (pageIndex: number, point: PagePoint) => void;
  /** A marquee let go over `area` (drawn points); `additive` with SHIFT or CTRL/⌘ held. */
  readonly onGather: (pageIndex: number, area: PageRect, additive: boolean) => void;
  /** A double-click: select what is there and open it. */
  readonly onOpen: (pageIndex: number, point: PagePoint) => void;
  /** The selected run, image, path or group was dragged by `dx, dy` points on the page as drawn and let go, shown at `to`: there it goes, also if something else changes its box first. */
  readonly onDrag: (pageIndex: number, dx: number, dy: number, to?: Place | null) => void;
}

interface ContentLayerProps {
  readonly pageIndex: number;
  /** Its sides as drawn. */
  readonly page: Pick<PageSize, 'widthPt' | 'heightPt'>;
  /** CSS px per PDF point. */
  readonly scale: number;
  /** This page's parse; absent before it is asked for. */
  readonly state: PageContentState | undefined;
  readonly hovered: ContentItem | null;
  readonly selected: ContentItem | null;
  /** The several items selected on this page, or `null`. */
  readonly group?: readonly ContentItem[] | null;
  readonly input: ContentInput;
  /** Whether the next press is for something else than what lies there: it is reported as a press, and nothing is dragged, gathered or outlined under the pointer. */
  readonly armed?: boolean;
  /** Drawn over the outlines: the selected run's toolbar and editor. */
  readonly children?: ReactNode;
}

/**
 * A press on what is selected, which a drag may follow, or on nothing, which a marquee may;
 * or a finger anywhere else, which is a press only if it is lifted where it landed;
 * or, `armed`, any press, which counts where it began.
 */
interface Press {
  readonly kind: 'drag' | 'marquee' | 'tap' | 'armed';
  readonly pointerId: number;
  readonly x: number;
  readonly y: number;
  readonly grip: Grip;
  readonly point: PagePoint;
  readonly additive: boolean;
  /** Whether it began while `armed`: let go of since, it is no press. */
  readonly armed: boolean;
}

/** Where a drag has what is selected, in points from where it was. */
interface Dragged {
  readonly dx: number;
  readonly dy: number;
  readonly guides: Guides;
  /** The place it is at; `null` for no more than how far. */
  readonly to: Place | null;
}

export function ContentLayer({ pageIndex, page, scale, state, hovered, selected, group = null, input, armed = false, children }: ContentLayerProps) {
  const pointOf = (event: MouseEvent<HTMLDivElement>): PagePoint => {
    const box = event.currentTarget.getBoundingClientRect();
    return toPagePoint(event.clientX - box.left, event.clientY - box.top, scale);
  };
  const press = useRef<Press | null>(null);
  // What a drag had begun with is not let go of as one.
  if (armed && (press.current?.kind === 'drag' || press.current?.kind === 'marquee')) press.current = null;
  /** How far the selection is dragged; `null` while it is not. */
  const [dragged, setDragged] = useState<Dragged | null>(null);
  if (armed && dragged) setDragged(null);
  /** The same for its outlines, in CSS px. */
  const offset = dragged && { x: dragged.dx * scale, y: dragged.dy * scale };
  /** The marquee being dragged, in drawn points; `null` while there is none. */
  const [marquee, setMarquee] = useState<PageRect | null>(null);
  const groupBox = group && group.length > 0 ? boundsOf(group) : null;
  const dragBox = groupBox ?? selected?.rect ?? null;
  const linesOf = useSnapLines({ content: state?.status === 'ready' ? state.content : null, ...page }, group ?? selected);
  /** Where the drag from `grip` has the selection now; `null` while it is still a press. */
  const dragOf = (grip: Grip, keys: DragKeys): Dragged | null => {
    const travel = travelOf(grip, scale, dragged !== null);
    if (!travel) return null;
    // Back where it was pressed, no line takes it from its place.
    if (travel.isBack && !keys.altKey) return { dx: 0, dy: 0, guides: NO_GUIDES, to: null };
    const { dx, dy } = travel;
    const lines = linesOf();
    return dragBox && lines ? snapMove(dragBox, lines, dx, dy, grip.reach / scale, keys) : { dx, dy, guides: NO_GUIDES, to: null };
  };
  useDragKeys((keys) => {
    const now = press.current?.kind === 'drag' ? dragOf(press.current.grip, keys) : null;
    if (now) setDragged(now);
    return now !== null;
  });
  /** Whether the item at `point` is selected. */
  const onSelected = (point: PagePoint): boolean => {
    const item = state?.status === 'ready' ? itemAt(state.content, point) : null;
    return !!item && (group?.some((member) => sameBox(item, member)) ?? sameBox(item, selected));
  };
  /** Whether a press at `point` is on what a drag would move: the group's box, or the selected item (a path as it is hit). */
  const onDraggable = (point: PagePoint) =>
    groupBox ? holds(groupBox, point) : selected ? (selected.kind === 'path' ? hits(selected, point) : holds(selected.rect, point)) : false;
  /** Where a finger drags the selection instead of panning the page: what a press would drag from. */
  const grabRect = groupBox ?? (selected ? (selected.kind === 'path' ? inflate(selected.rect, HIT_SLOP_PT) : selected.rect) : null);
  /** A press at `point` that drags nothing: a toggle, or a select; whether it was on an item. */
  const pressAt = (point: PagePoint, additive: boolean): boolean => {
    const onItem = state?.status === 'ready' && itemAt(state.content, point) !== null;
    if (additive && onItem) {
      input.onToggle(pageIndex, point);
      return true;
    }
    // No read shows here: the page is not read yet, or an edit runs (no page reads as ready
    // then). The toggle goes to the container, which holds it for an unread page and drops
    // it while an edit runs; a drag from it is still a marquee.
    if (additive && pressWaits(state)) input.onToggle(pageIndex, point);
    // A press where nothing is still lets go of the selection.
    if (!additive) input.onSelect(pageIndex, point);
    return onItem;
  };
  const moved = (event: PointerEvent<HTMLDivElement>, pressed: Press) => ({ x: event.clientX - pressed.x, y: event.clientY - pressed.y });
  return (
    <div
      className="content-layer"
      data-state={state?.status ?? 'waiting'}
      data-armed={armed ? 'true' : undefined}
      data-dragging={offset ? 'true' : undefined}
      data-marquee={marquee ? 'true' : undefined}
      onPointerMove={(event) => {
        const pressed = press.current;
        if (pressed && pressed.pointerId === event.pointerId) {
          pressed.grip.last = event;
          const { x, y } = moved(event, pressed);
          if (pressed.kind === 'tap' || pressed.kind === 'armed') return;
          if (pressed.kind === 'drag') {
            setDragged(dragOf(pressed.grip, event));
          } else if (marquee || isDrag(x, y)) {
            setMarquee(marqueeRect(pressed.point, pointOf(event)));
          }
          return;
        }
        input.onHover(pageIndex, pointOf(event));
      }}
      onPointerLeave={() => input.onHover(pageIndex, null)}
      onPointerDown={(event) => {
        if (event.button !== 0 || !event.isPrimary) return;
        // The press is the mode's: no text selection starts under it.
        event.preventDefault();
        const point = pointOf(event);
        const additive = event.shiftKey || event.ctrlKey || event.metaKey;
        const begin = (kind: Press['kind']) => {
          press.current = { kind, pointerId: event.pointerId, x: event.clientX, y: event.clientY, grip: gripOf(event, scale), point, additive, armed };
        };
        const start = (kind: Press['kind']) => {
          begin(kind);
          event.currentTarget.setPointerCapture?.(event.pointerId);
        };
        if (armed && event.pointerType !== 'touch') return start('armed');
        if (!armed && !additive && onDraggable(point)) return start('drag');
        // SHIFT on what is selected: a straight drag, or the toggle once it is let go. CTRL/⌘ is
        // a toggle at once (and on a Mac, CTRL is no press at all: it opens the menu).
        if (!armed && event.shiftKey && !event.ctrlKey && !event.metaKey && onSelected(point)) return start('drag');
        // A finger here may be the start of a scroll: it waits to be lifted (the browser
        // cancels it if it pans), and is not captured, so the page scrolls under it.
        if (event.pointerType === 'touch') {
          begin('tap');
          return;
        }
        // From where nothing is, a drag is a marquee.
        if (!pressAt(point, additive)) start('marquee');
      }}
      onPointerUp={(event) => {
        const pressed = press.current;
        if (!pressed || pressed.pointerId !== event.pointerId) return;
        press.current = null;
        if (pressed.armed && !armed) return;
        const { x, y } = moved(event, pressed);
        if (armed) {
          // A slip of the mouse counts for where it began; a finger that moved was a scroll.
          if (pressed.kind === 'armed' || !isDrag(x, y)) input.onSelect(pageIndex, pressed.point);
          return;
        }
        if (pressed.kind === 'tap') {
          if (!isDrag(x, y)) pressAt(pressed.point, pressed.additive);
          return;
        }
        if (pressed.kind === 'marquee') {
          setMarquee(null);
          if (marquee || isDrag(x, y)) input.onGather(pageIndex, marqueeRect(pressed.point, pointOf(event)), pressed.additive);
          return;
        }
        pressed.grip.last = event;
        const ended = dragOf(pressed.grip, event);
        setDragged(null);
        if (ended) input.onDrag(pageIndex, ended.dx, ended.dy, ended.to);
        else if (pressed.additive) pressAt(pressed.point, true);
        else input.onSelect(pageIndex, pressed.point);
      }}
      onPointerCancel={() => {
        press.current = null;
        setDragged(null);
        setMarquee(null);
      }}
      onDoubleClick={(event) => input.onOpen(pageIndex, pointOf(event))}
    >
      {grabRect && !armed && <Box rect={grabRect} scale={scale} className="content-grab" />}
      {hovered && !armed && !offset && !marquee && !sameBox(hovered, selected) && !group?.some((item) => sameBox(hovered, item)) && (
        <Outline item={hovered} scale={scale} state="hover" />
      )}
      {selected && <Outline item={selected} scale={scale} state="selected" offset={offset} />}
      {group?.map((item) => <Outline key={`${item.kind}:${item.id}`} item={item} scale={scale} state="selected" offset={offset} />)}
      {groupBox && <Box rect={groupBox} scale={scale} className="content-group" offset={offset} />}
      {dragged && dragBox && <SnapGuides guides={dragged.guides} scale={scale} />}
      {marquee && <Box rect={marquee} scale={scale} className="content-marquee" />}
      {!offset && !armed && children}
    </div>
  );
}

function Outline({
  item,
  scale,
  state,
  offset = null,
}: {
  item: ContentItem;
  scale: number;
  state: 'hover' | 'selected';
  offset?: { x: number; y: number } | null;
}) {
  const { left, top, width, height } = item.rect;
  return (
    <div
      className={`content-outline content-outline--${item.kind} content-outline--${state}`}
      data-kind={item.kind}
      data-state={state}
      style={{
        left: left * scale,
        top: top * scale,
        width: width * scale,
        height: height * scale,
        transform: offset ? `translate(${offset.x}px, ${offset.y}px)` : undefined,
      }}
    />
  );
}

function Box({ rect, scale, className, offset = null }: { rect: PageRect; scale: number; className: string; offset?: { x: number; y: number } | null }) {
  return (
    <div
      className={className}
      style={{
        left: rect.left * scale,
        top: rect.top * scale,
        width: rect.width * scale,
        height: rect.height * scale,
        transform: offset ? `translate(${offset.x}px, ${offset.y}px)` : undefined,
      }}
    />
  );
}

function inflate({ left, top, width, height }: PageRect, by: number): PageRect {
  return { left: left - by, top: top - by, width: width + 2 * by, height: height + 2 * by };
}

function holds(rect: PageRect, point: PagePoint): boolean {
  const { left, top, width, height } = rect;
  return point.x >= left && point.x <= left + width && point.y >= top && point.y <= top + height;
}

function sameBox(a: ContentItem, b: ContentItem | null): boolean {
  return !!b && a.kind === b.kind && a.id === b.id;
}
