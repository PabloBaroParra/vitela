// The stops of Previous/Next annotation, and what names each one. The
// session's annotations have ids, and so does a comment the file carries, but
// for one that can only be read: that one is named by its page (the `pageKey`:
// it follows a moved page, but turning the page changes it) and its place
// among that page's own. Pure.

import type { Annotation, CommentThread, PageRect, PageSize } from '@vitela/core';
import type { ViewerT } from '../../i18n/catalog';
import { annotationBounds, kindNameOf } from '../annotations/editGeometry';

export interface CommentEntry {
  readonly key: string;
  /** What an edit of its thread names it by, of the session or of the file; `null` when it can only be read. */
  readonly id: number | null;
  /** With its replies: they are no entries, nor stops, of their own. */
  readonly comment: CommentThread;
}

/** Somewhere Previous/Next stops, on the page as drawn. */
export interface Stop {
  readonly key: string;
  readonly pageIndex: number;
  readonly rect: PageRect;
  /** The session annotation it is; `null` for a comment the file carries. */
  readonly annotationId: number | null;
  /** What the session annotation is (it names the stop); `null` for a comment the file carries. */
  readonly kind: Annotation['kind'] | null;
}

export function sessionKey(id: number): string {
  return `session:${id}`;
}

/**
 * The core's comments, in its order, each with its key.
 *
 * The core also gives an id to a comment the file carries, yet only the ids
 * `annotations` lists can be selected and edited: any other comment is read
 * as the file's, with its `annotationId` cleared.
 */
export function commentEntries(
  comments: readonly CommentThread[],
  keyOf: (pageIndex: number) => string,
  annotations: readonly Pick<Annotation, 'id'>[],
): CommentEntry[] {
  const session = new Set(annotations.map(({ id }) => id));
  const seen = new Map<number, number>();
  return comments.map((comment) => {
    const { annotationId: id } = comment;
    if (id !== null) {
      return session.has(id) ? { key: sessionKey(id), id, comment } : { key: `file:${id}`, id, comment: { ...comment, annotationId: null } };
    }
    const place = seen.get(comment.pageIndex) ?? 0;
    seen.set(comment.pageIndex, place + 1);
    return { key: `file:${keyOf(comment.pageIndex)}:${place}`, id, comment };
  });
}

/**
 * Every stop, page by page: first the comments the page's file carries, then
 * the session's annotations in paint order — the core's order for comments.
 */
export function stopsOf(annotations: readonly Annotation[], entries: readonly CommentEntry[]): Stop[] {
  const file = entries
    .filter(({ comment }) => comment.annotationId === null)
    .map(({ key, comment }): Stop => ({ key, pageIndex: comment.pageIndex, rect: comment.rect, annotationId: null, kind: null }));
  const session = annotations.map(
    (annotation): Stop => ({
      key: sessionKey(annotation.id),
      pageIndex: annotation.pageIndex,
      rect: annotationBounds(annotation),
      annotationId: annotation.id,
      kind: annotation.kind,
    }),
  );
  // A stable sort: each page keeps the file's first, and both keep their own order.
  return [...file, ...session].sort((a, b) => a.pageIndex - b.pageIndex);
}

/** The part of `rect` on its page: a file's `/Rect` may stick out of it. */
export function onPage(rect: PageRect, { widthPt, heightPt }: Pick<PageSize, 'widthPt' | 'heightPt'>): PageRect {
  const hold = (value: number, max: number) => Math.min(Math.max(value, 0), max);
  const left = hold(rect.left, widthPt);
  const top = hold(rect.top, heightPt);
  return {
    left,
    top,
    width: hold(rect.left + rect.width, widthPt) - left,
    height: hold(rect.top + rect.height, heightPt) - top,
  };
}

/** What a stop is called to the user, with its page. */
export function stopLabel(stop: Stop, t: ViewerT): string {
  const page = stop.pageIndex + 1;
  return stop.kind ? t('annotations.onPage', { kind: kindNameOf(stop.kind, t), page }) : t('comments.commentOnPage', { page });
}

/**
 * The stop after (or before) `key`, wrapping at both ends, as the native
 * shells do. From none, or from one that is gone, forward enters at the first
 * and back at the last.
 */
export function stepStop(stops: readonly Stop[], key: string | null, forward: boolean): Stop | null {
  if (stops.length === 0) return null;
  const index = stops.findIndex((stop) => stop.key === key);
  if (index < 0) return (forward ? stops[0] : stops[stops.length - 1])!;
  return stops[(index + (forward ? 1 : stops.length - 1)) % stops.length]!;
}
