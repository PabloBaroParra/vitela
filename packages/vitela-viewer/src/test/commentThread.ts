// A comment thread as the core lists it, for tests: a note at the top left of
// page 1 with nothing but its text, unless `over` says otherwise.

import type { CommentThread } from '@vitela/core';

export function commentThread(contents: string, over: Partial<CommentThread> = {}): CommentThread {
  return {
    pageIndex: 0,
    rect: { left: 0, top: 0, width: 10, height: 10 },
    subtype: 'Text',
    contents,
    author: null,
    date: null,
    color: null,
    resolved: false,
    status: null,
    annotationId: null,
    replies: [],
    listed: [],
    ...over,
  };
}
