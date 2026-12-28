// The core's comment threads as plain values on the page as drawn: what the
// comments panel and a review summary list. Pure but for freeing what the core handed over.

import type { CommentThread, ReviewStatus } from '../core/types.js';
import { unpackRgb, type CoreComment, type PageFrame } from './annotations.js';
import type { Owned } from './pageText.js';

/** core/pdf-wasm's `CommentReplyEntry`. An absent value is `undefined`, typed `string` by wasm-bindgen. */
export interface CoreCommentReply extends Owned {
  readonly contents: string;
  readonly author: string | null | undefined;
  readonly date: string | null | undefined;
  readonly fileDate: string | null | undefined;
}

/** core/pdf-wasm's `CommentThreadEntry`. */
export interface CoreCommentThread extends CoreCommentReply {
  readonly page: number;
  readonly rect: Float64Array;
  readonly subtype: string;
  readonly color: number | undefined;
  readonly resolved: boolean;
  readonly status: string | undefined;
  readonly annotationId: number | undefined;
  readonly frozen: string | undefined;
  readonly textEditable: boolean;
  /** Copies, each to be freed on its own. */
  readonly replies: CoreCommentReply[];
  /** Rows of the flat list; copies too. */
  readonly listed: CoreComment[];
}

/** Copies the core's threads into plain ones on the page as drawn and frees them. */
export function commentThreads(entries: CoreCommentThread[], frameOf: (page: number) => PageFrame | undefined): CommentThread[] {
  const decoded: CommentThread[] = [];
  for (const entry of entries) {
    try {
      const frame = frameOf(entry.page);
      if (!frame || entry.rect.length !== 4) continue;
      decoded.push({
        pageIndex: entry.page,
        rect: frame.rectFromPdf(entry.rect),
        subtype: entry.subtype,
        ...written(entry),
        color: entry.color === undefined ? null : unpackRgb(entry.color),
        resolved: entry.resolved,
        // One of these names, or none: the core's `status`.
        status: (entry.status as ReviewStatus | undefined) ?? null,
        annotationId: entry.annotationId ?? null,
        // As `status`: one of the core's names.
        frozen: (entry.frozen as CommentThread['frozen']) ?? null,
        textEditable: entry.textEditable,
        replies: entry.replies.map(freed(written)),
        listed: entry.listed.map(freed(({ contents, author }: CoreComment) => ({ contents, author: author ?? null }))),
      });
    } finally {
      entry.free();
    }
  }
  return decoded;
}

/** `read`, then the entry given back. */
function freed<C extends Owned, T>(read: (entry: C) => T): (entry: C) => T {
  return (entry) => {
    try {
      return read(entry);
    } finally {
      entry.free();
    }
  };
}

function written({ contents, author, date, fileDate }: CoreCommentReply) {
  return { contents, author: author ?? null, date: date ?? null, fileDate: fileDate ?? null };
}
