// What the page menu does to a page: Organize's own steps (the same edits, the
// same rules, asked again by the core), one undo step each, in the viewer's
// queue. The page is named by its id from the press on: a step still running
// may move it, turn it or take it away, so where it is is looked up when the
// step's turn comes, and one that is gone is refused with the reason. A step
// goes in even if the viewer goes away first (a trip to Organize), as a pasted
// picture does. Container logic only.

import { useCallback, useContext, useEffect, useRef, useState, type RefObject } from 'react';
import { UNSAVED_PAGE_EDITS, errorKind, errorMessage } from '@vitela/core';
import type { DocumentHandle, DocumentInfo, DuplicateNote, EditedDocument, Engine, PageEdit } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import type { Session, useAnnotationEdits } from '../annotations/useAnnotationEdits';
import { refusedWith } from '../content/contentEdits';
import type { PageRun } from '../organize/selection';
import { OutlivingStepsContext } from '../save/outlivingSteps';

interface PageStepsInput {
  readonly engine: Engine;
  readonly handle: DocumentHandle;
  readonly info: DocumentInfo;
  /** The viewer's queue. */
  readonly queue: Pick<ReturnType<typeof useAnnotationEdits>, 'run' | 'notify'>;
  /** What was asked for before and is not in the queue yet, or `null` (see `usePastePicture`): a step goes behind it. */
  readonly waiting: RefObject<Promise<unknown> | null>;
  /** Takes what is typed or picked and not in yet: it comes before the step. Answers why that was refused, once known, or `null`. */
  readonly commit: () => Promise<string | null>;
  /** Brings a page back into view if it is not. */
  readonly keepInView: (pageIndex: number) => void;
}

/** What the last step did, while the document is as it left it. */
interface Said {
  /** Tells two steps in the same words apart, so that both are read out. */
  readonly key: number;
  readonly info: DocumentInfo;
  readonly done: string;
  /** What a copy does not have, if anything. */
  readonly lacks: string | null;
}

export function usePageSteps({ engine, handle, info, queue, waiting, commit, keepInView }: PageStepsInput) {
  const { run, notify } = queue;
  const t = useT();
  const outliving = useContext(OutlivingStepsContext);
  const [said, setSaid] = useState<Said | null>(null);
  const say = useCallback((next: Omit<Said, 'key'>) => setSaid((last) => ({ ...next, key: (last?.key ?? 0) + 1 })), []);
  /** The page to keep in view once `info` is on screen. */
  const following = useRef<{ readonly info: DocumentInfo; readonly pageId: number } | null>(null);
  useEffect(() => {
    const kept = following.current;
    if (!kept || kept.info !== info) return;
    following.current = null;
    const at = info.pageIds.indexOf(kept.pageId);
    if (at >= 0) keepInView(at);
  }, [info, keepInView]);

  /** Runs `act` on where page `pageId` is by its turn; `null`: it changes nothing. */
  const step = useCallback(
    (pageId: number, act: (at: number, info: Session['info']) => Promise<EditedDocument> | null, gone?: string) => {
      const refused = commit();
      const ended = run(
        async (session) => {
          const at = session.info.pageIds.indexOf(pageId);
          if (at < 0) throw new Error(t('pageMenu.gone'));
          return act(at, session.info);
        },
        (error) =>
          gone ??
          t('organize.changeFailed', {
            reason: errorKind(error) === UNSAVED_PAGE_EDITS ? t('organize.duplicateUnsaved') : errorMessage(error),
          }),
        waiting.current,
      );
      outliving.add(handle, ended.then(refusedWith));
      // The step hid why what was typed before it did not go in.
      void Promise.all([refused, ended]).then(([earlier, outcome]) => {
        if (earlier) notify([earlier, refusedWith(outcome)].filter((why) => why !== null).join(' '));
      });
    },
    [commit, run, waiting, notify, outliving, handle, t],
  );
  const edit = useCallback(
    async (change: PageEdit, done: string, followed?: (edited: DocumentInfo) => number | undefined): Promise<EditedDocument> => {
      const edited = await engine.applyEdit(handle, change);
      const pageId = followed?.(edited.info);
      following.current = pageId === undefined ? null : { info: edited.info, pageId };
      say({ info: edited.info, done, lacks: null });
      return edited;
    },
    [engine, handle, say],
  );

  const rotate = (pageId: number, degrees: number) =>
    step(pageId, (from) => edit({ kind: 'rotate', from, count: 1, degrees }, t('pageMenu.rotated', { page: from + 1 }), () => pageId));
  /** The page after it takes its place, or the new last one. */
  const remove = (pageId: number) =>
    step(pageId, (from, { pageIds }) => {
      if (pageIds.length <= 1) throw new Error(t('pageMenu.lastPage'));
      return edit({ kind: 'remove', from, count: 1 }, t('pageMenu.deleted', { page: from + 1 }), ({ pageIds }) => pageIds[Math.min(from, pageIds.length - 1)]);
    });
  /** A blank A4, as Organize's, standing as the page does. */
  const insertBlank = (pageId: number, side: 'before' | 'after') =>
    step(pageId, (from, { pages }) => {
      const { widthPt, heightPt } = pages[from]!;
      const blank = { kind: 'insertBlank', orientation: widthPt > heightPt ? 'landscape' : 'portrait' } as const;
      return side === 'before'
        ? edit({ ...blank, at: from }, t('pageMenu.insertedBefore', { page: from + 1 }))
        : edit({ ...blank, at: from + 1 }, t('pageMenu.insertedAfter', { page: from + 1 }));
    });
  const duplicate = (pageId: number) =>
    step(pageId, async (from) => {
      const edited = await engine.duplicatePages(handle, from, 1);
      const notes = edited.notes.map((note: DuplicateNote) => t(`organize.duplicateNote.${note}`)).join('; ');
      following.current = null;
      say({
        info: edited.info,
        done: t('pageMenu.duplicated', { page: from + 1 }),
        lacks: notes ? t('organize.duplicateNotes', { notes }) : null,
      });
      return edited;
    });
  /** Not a step: it only has to know where the page is once those before it are in. */
  const extract = (pageId: number, open: (pages: PageRun) => void) =>
    step(pageId, (from) => {
      open({ from, count: 1 });
      return null;
    }, t('extract.pageGone'));

  return { rotate, remove, insertBlank, duplicate, extract, said: said?.info === info ? said : null };
}

export type PageSteps = ReturnType<typeof usePageSteps>;
