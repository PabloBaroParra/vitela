// Export summary: the document's comments as a Markdown or CSV file, in the
// order of the Linux shell (apps/linux-gtk/src/app/comments/export.rs):
// which comments (when the panel's search or filter hides some, a question;
// otherwise all of them), then the file.
//
// The comments are asked of the core on the click, with their replies, after
// the queued edits (as Save waits for them). The file goes where every other
// new file goes: a download, or the host's `onSave`. Nothing about the open
// document changes. Container logic only, no markup.

import { useCallback, useEffect, useRef, useState } from 'react';
import { errorMessage, type CommentThread, type Engine } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { sentence } from '../../ui/text';
import type { OpenDocument } from '../document/useDocument';
import type { Delivery } from '../save/delivery';
import { readingOrder, shownThreads, summaryFileName, type Narrowing, type SummaryFormat } from './summary';
import { summaryCsv } from './summaryCsv';
import { summaryMarkdown } from './summaryMarkdown';

export type CommentExportActivity =
  | { readonly kind: 'idle' }
  /** Reading the comments, or handing the file over. */
  | { readonly kind: 'exporting' }
  /** Which comments? */
  | {
      readonly kind: 'asking';
      readonly format: SummaryFormat;
      readonly all: readonly CommentThread[];
      readonly shown: readonly CommentThread[];
    }
  | { readonly kind: 'done'; readonly message: string }
  | { readonly kind: 'failed'; readonly message: string };

const IDLE: CommentExportActivity = { kind: 'idle' };

/** From the click until the file is delivered: Export summary cannot be started again. */
export function commentExportBusy({ kind }: CommentExportActivity): boolean {
  return kind === 'exporting' || kind === 'asking';
}

const MEDIA_TYPES: Readonly<Record<SummaryFormat, string>> = { markdown: 'text/markdown', csv: 'text/csv' };

export type CommentExportSession = ReturnType<typeof useCommentExport>;

export function useCommentExport(
  engine: Engine,
  document: OpenDocument | null,
  delivery: Delivery,
  /** Settles once the edits the editing screen has asked for so far have ended. */
  settleEdits?: () => Promise<unknown>,
) {
  const t = useT();
  const generation = document?.generation;
  const [activity, setActivity] = useState<CommentExportActivity>(IDLE);
  const [forGeneration, setForGeneration] = useState(generation);
  /** The document on screen: an answer for an old document changes nothing. */
  const current = useRef(generation);
  /** True from the click until the export ends: one at a time. */
  const busy = useRef(false);

  // A new document starts clean (adjusting state while rendering).
  if (forGeneration !== generation) {
    setForGeneration(generation);
    setActivity(IDLE);
  }
  useEffect(() => {
    current.current = generation;
    busy.current = false;
  }, [generation]);

  const end = useCallback((activity: CommentExportActivity) => {
    busy.current = false;
    setActivity(activity);
  }, []);

  const write = useCallback(
    async (of: OpenDocument, format: SummaryFormat, threads: readonly CommentThread[], total: number) => {
      setActivity({ kind: 'exporting' });
      try {
        const text = (format === 'markdown' ? summaryMarkdown : summaryCsv)(t, { document: of.name, threads, total });
        const outcome = await delivery.deliver({
          bytes: new TextEncoder().encode(text),
          name: summaryFileName(t, of.name, format),
          type: MEDIA_TYPES[format],
          destination: { kind: 'newFile' },
        });
        if (current.current !== of.generation) return;
        // A new file is neither cancelled nor compared with the disk; say nothing was written if it ever is.
        if (outcome.how === 'cancelled' || outcome.how === 'changedOnDisk') {
          end({ kind: 'done', message: t('comments.exportCancelled') });
          return;
        }
        const saved = outcome.how === 'delivered' || outcome.how === 'wrote';
        end({
          kind: 'done',
          message: t(saved ? 'comments.exportSaved' : 'comments.exportDownloaded', { name: outcome.name, count: threads.length }),
        });
      } catch (error) {
        if (current.current === of.generation) end({ kind: 'failed', message: sentence(errorMessage(error)) });
      }
    },
    [delivery, end, t],
  );

  /** `narrowing`: the panel's search and filter, when they may hide comments. */
  const start = useCallback(
    async (format: SummaryFormat, narrowing: Narrowing | null) => {
      if (!document || busy.current) return;
      busy.current = true;
      setActivity({ kind: 'exporting' });
      let all: CommentThread[];
      let shown: CommentThread[];
      try {
        await settleEdits?.();
        all = readingOrder(await engine.commentThreads(document.handle));
        shown = narrowing ? shownThreads(all, narrowing) : all;
      } catch (error) {
        if (current.current === document.generation) end({ kind: 'failed', message: sentence(errorMessage(error)) });
        return;
      }
      if (current.current !== document.generation) return;
      if (all.length === 0) {
        end({ kind: 'done', message: t('comments.exportNone') });
        return;
      }
      if (shown.length < all.length) setActivity({ kind: 'asking', format, all, shown });
      else await write(document, format, all, all.length);
    },
    [engine, document, settleEdits, write, end, t],
  );

  const answer = useCallback(
    (which: 'all' | 'shown') => {
      if (!document || activity.kind !== 'asking') return;
      void write(document, activity.format, activity[which], activity.all.length);
    },
    [document, activity, write],
  );

  const cancel = useCallback(() => end({ kind: 'done', message: t('comments.exportCancelled') }), [end, t]);

  return { activity, start, answer, cancel };
}
