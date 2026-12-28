// Dragging an annotation on one page, by its body or by a corner handle: the
// pointer gesture, what the page shows on the way, and the one change it
// asks for when it ends. Nothing goes to the engine until the pointer is let
// go, and a press that does not travel asks for nothing. Escape, a cancelled
// pointer or a lost capture drop the drag. Container logic only.
//
// The drag keeps the annotation and the page it began on: the queue drops
// it (and says so) if either is no longer as it was when the drag lands.
// Only a text box that grows with its text meanwhile, as the size typed
// before the press lands, is dragged on as it is then.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type PointerEvent } from 'react';
import type { Annotation, PagePoint, PageSize } from '@vitela/core';
import { toPagePoint } from '../text/pageRects';
import { dragBuild, resizeAsShown, type EditBuild } from './editBuilds';
import { grewWithText, previewEdit, type Corner } from './editGeometry';
import type { AnnotationInput } from './useAnnotationEditing';

/** How far the pointer must travel, in CSS px, for a press to be a drag. */
export const DRAG_SLOP_PX = 3;

interface Grab {
  readonly pointerId: number;
  readonly element: HTMLElement;
  readonly annotation: Annotation;
  readonly corner: Corner | null;
  readonly pageKey: string;
  readonly from: PagePoint;
  /** The change the drag makes if it ends now; `null` until it has travelled. */
  readonly build: EditBuild | null;
  /** `AnnotationInput.noticed` before the press took what was being typed. */
  readonly noticedBefore: number | undefined;
  /** Tells the editing it is over (`AnnotationInput.hold`). */
  readonly release: () => void;
}

export interface AnnotationDrag {
  /** A press on `annotation`, or on one of its corners. */
  readonly start: (event: PointerEvent<HTMLElement>, annotation: Annotation, corner: Corner | null) => void;
  readonly move: (event: PointerEvent<HTMLElement>) => void;
  readonly finish: (event: PointerEvent<HTMLElement>) => void;
  /** The browser took the pointer away. */
  readonly drop: (event: PointerEvent<HTMLElement>) => void;
  /** Gives the drag up; `false` when there is none. */
  readonly cancel: () => boolean;
}

export function useAnnotationDrag(
  annotations: readonly Annotation[],
  page: PageSize,
  pageKey: string,
  scale: number,
  input: AnnotationInput | null,
): { readonly shown: readonly Annotation[]; readonly drag: AnnotationDrag } {
  // The gesture's own copy: moves in one frame must not read a stale state.
  const grab = useRef<Grab | null>(null);
  /** Where the drag has the annotation, shown in place of the snapshot's. */
  const [preview, setPreview] = useState<Annotation | null>(null);
  /** Where a finished drag left it, until its change has landed; the next drag starts from here. */
  const [landing, setLanding] = useState<Annotation | null>(null);

  const pointOf = useCallback(
    (event: PointerEvent<HTMLElement>) => {
      // Within the page, so a scroll mid-drag is part of the way travelled.
      const layer = event.currentTarget.closest('.annotation-edit-layer') ?? event.currentTarget;
      const box = layer.getBoundingClientRect();
      return toPagePoint(event.clientX - box.left, event.clientY - box.top, scale);
    },
    [scale],
  );

  const follow = useCallback(
    (held: Grab, event: PointerEvent<HTMLElement>): Grab => {
      const point = pointOf(event);
      const [dx, dy] = [point.x - held.from.x, point.y - held.from.y];
      if (!held.build && Math.hypot(dx, dy) * scale < DRAG_SLOP_PX) return held;
      return { ...held, build: dragBuild(held.corner, dx, dy) };
    },
    [pointOf, scale],
  );

  const start = useCallback<AnnotationDrag['start']>(
    (event, annotation, corner) => {
      if (event.button !== 0 || !event.isPrimary) return;
      // No text selection and no native drag; the focus is moved by hand, without scrolling.
      event.preventDefault();
      const noticedBefore = input?.noticed();
      event.currentTarget.focus({ preventScroll: true });
      event.currentTarget.setPointerCapture?.(event.pointerId);
      grab.current?.release();
      grab.current = {
        pointerId: event.pointerId,
        element: event.currentTarget,
        annotation,
        corner,
        pageKey,
        from: pointOf(event),
        build: null,
        noticedBefore,
        release: input?.hold(annotation.id) ?? (() => {}),
      };
      setPreview(null);
    },
    [pageKey, pointOf, input],
  );

  const show = useCallback(
    ({ build, annotation }: Grab) => {
      if (!build) return setPreview(null);
      const edit = build(annotation, page);
      setPreview(edit ? previewEdit(annotation, edit) : annotation);
    },
    [page],
  );
  useLayoutEffect(() => {
    const held = grab.current;
    const now = held && annotations.find(({ id }) => id === held.annotation.id);
    if (!now || !grewWithText(held.annotation, now)) return;
    grab.current = { ...held, annotation: now };
    show(grab.current);
  }, [annotations, show]);

  const move = useCallback<AnnotationDrag['move']>(
    (event) => {
      const held = grab.current;
      if (!held || held.pointerId !== event.pointerId) return;
      // The primary button went up while another is still down: no pointerup says so.
      const next = event.buttons & 1 ? follow(held, event) : null;
      grab.current = next;
      if (next) return show(next);
      held.release();
      setPreview(null);
    },
    [follow, show],
  );

  const finish = useCallback<AnnotationDrag['finish']>(
    (event) => {
      const held = grab.current;
      if (!held || held.pointerId !== event.pointerId) return;
      grab.current = null;
      held.release();
      setPreview(null);
      if (event.button !== 0) return;
      event.currentTarget.releasePointerCapture?.(event.pointerId);
      const { annotation, build, corner, noticedBefore, pageKey: key } = follow(held, event);
      const edit = build?.(annotation, page);
      if (!build || !edit || !input) return;
      const left = previewEdit(annotation, edit);
      setLanding(left);
      const landed = () => setLanding((shown) => (shown === left ? null : shown));
      // A corner lands where it was shown even if the box is taller by then.
      const asShown = corner && edit.kind === 'resizeAnnotation' ? resizeAsShown(corner, edit.rect) : build;
      void input.change(annotation, key, asShown, { grabbed: annotation, noticedBefore }).then(landed, landed);
    },
    [follow, input, page],
  );

  const cancel = useCallback(() => {
    const held = grab.current;
    grab.current = null;
    held?.release();
    if (held) setPreview(null);
    return !!held;
  }, []);
  // The page itself went away (scrolled far off): nothing is held any more.
  useEffect(() => () => grab.current?.release(), []);
  // What was pressed left the page (an undo, an armed tool, a deselect): the
  // browser tells the lost capture to the document, where React never sees it.
  useLayoutEffect(() => {
    if (grab.current && !grab.current.element.isConnected) cancel();
  });
  const drop = useCallback<AnnotationDrag['drop']>(
    (event) => {
      if (grab.current?.pointerId === event.pointerId) cancel();
    },
    [cancel],
  );

  const shown = useMemo(() => {
    if (!preview && !landing) return annotations;
    return annotations.map((annotation) => [preview, landing].find((moved) => moved?.id === annotation.id) ?? annotation);
  }, [annotations, preview, landing]);
  const drag = useMemo(() => ({ start, move, finish, drop, cancel }), [start, move, finish, drop, cancel]);
  return { shown, drag };
}
