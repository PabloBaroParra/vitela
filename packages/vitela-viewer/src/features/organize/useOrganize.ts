// The Organize screen's edits: sends one page edit, undo or redo at a time to
// the engine, and reports the edited document. Container logic only.
//
// The rules are the core's: whether the document permits page assembly is
// known at open (`documentAssemblyAllowed`) and is asked again by the core
// on every edit (`EditNotPermitted`), exactly as `TextExtractionDenied`
// works for text. The engine refreshes its preview inside the edit, so the
// next render already shows it.
//
// The report (`onEdited`) is made even if the screen went away while the
// edit ran: the core has the edit either way, so the workspace must learn
// the new page list. It is the workspace that drops an answer for a document
// no longer on screen.
//
// A page edit asked for while another is in flight is dropped (a double
// click must not send two). An import is not: it is the end of a pick the
// user may have typed passwords for, so it waits for the edit in flight and
// then runs, after the pages that edit left.
//
// A step asked for in the viewer that is still to go in (a picture just pasted:
// `OutlivingSteps`) goes first, and why it was refused is said here. An undo
// pressed meanwhile is for it: refused, there is nothing of it to take back.
// It may move pages: an edit is asked for by the positions on screen, and goes
// in for the pages that were there (`editNow`), or is refused when they are
// not. The steps asked for here are held there too, for the viewer.

import { useCallback, useContext, useEffect, useRef, useState } from 'react';
import { EDIT_NOT_PERMITTED, UNSAVED_PAGE_EDITS, errorKind, errorMessage } from '@vitela/core';
import type { DuplicateNote, DuplicatedDocument, EditedDocument, Engine, ImportedDocument, PageEdit } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import type { OpenDocument } from '../document/useDocument';
import { useSaveWaitsFor } from '../save/MarkDirtyContext';
import { OutlivingStepsContext, lastRefusal, type Refusals } from '../save/outlivingSteps';
import { editNow, pagesOf, runNow } from './followPages';
import type { PageRun } from './selection';

const NO_NOTES: readonly DuplicateNote[] = [];

export type OrganizeSession = ReturnType<typeof useOrganize>;

export function useOrganize(engine: Engine, document: OpenDocument, onEdited: (edited: EditedDocument) => void) {
  const t = useT();
  const [pending, setPending] = useState(false);
  /** What was refused last: the reason an edit of the pages was, or, `whole`, all there is to say of something else. */
  const [failed, setFailed] = useState<{ readonly said: string; readonly whole: boolean } | null>(null);
  /** What the pages just duplicated do not have, until the next step. */
  const [notes, setNotes] = useState<readonly DuplicateNote[]>(NO_NOTES);
  const [denied, setDenied] = useState(false);
  /** Synchronous twin of `pending`: two clicks in one frame must not send two edits. */
  const busy = useRef(false);
  /** Settles once the step in flight has ended, whatever its outcome. */
  const settled = useRef<Promise<unknown>>(Promise.resolve());
  /** Steps waiting their turn behind the one in flight (`runInTurn`). */
  const waiting = useRef(0);
  // Save and the tools that write a copy (Compress, Protect, Export, Extract,
  // Split) wait for the step in flight, as they wait for the viewer's edits,
  // and for the steps queued behind it (an import waiting its turn): each
  // ended step may have handed over to the next.
  const settledNow = useCallback(async () => {
    while (busy.current || waiting.current > 0) await settled.current;
  }, []);
  useSaveWaitsFor(settledNow);
  const { handle, info } = document;
  const outliving = useContext(OutlivingStepsContext);
  useEffect(() => {
    let live = true;
    void outliving.pending(handle)?.then((ended) => {
      const refusal = lastRefusal(ended);
      if (live && refusal !== null) setFailed({ said: refusal, whole: true });
    });
    return () => {
      live = false;
    };
  }, [outliving, handle]);
  const allowed = document.info.documentAssemblyAllowed && !denied;

  /** The page count as of the last render or edit: an import appends after the pages there are now. */
  const pageCount = useRef(info.pageCount);
  pageCount.current = info.pageCount;
  /** The document's pages by the time a step runs; the ones on screen are `info`. */
  const infoNow = useCallback(() => outliving.landed(handle)?.info ?? info, [outliving, handle, info]);

  /**
   * Runs `step` unless another is in flight. `clearFailure` is false for a
   * step that waited its turn: the failure of the one it waited for stays on
   * show, as the user has not seen it yet. `runsBehind` tells, with how the
   * viewer's last steps ended, whether it still has anything to do.
   */
  const run = useCallback(
    <Edited extends EditedDocument>(step: () => Promise<Edited>, clearFailure = true, runsBehind: (ended: Refusals) => boolean = () => true): Promise<Edited | null> => {
      if (busy.current) return Promise.resolve(null);
      busy.current = true;
      setPending(true);
      if (clearFailure) setFailed(null);
      setNotes(NO_NOTES);
      let refused: string | null = null;
      const running = (async () => {
        try {
          const before = outliving.pending(handle);
          if (before && !runsBehind(await before)) return null;
          const edited = await step();
          // The next step may start before a render brings the new page list.
          pageCount.current = edited.info.pageCount;
          onEdited(edited);
          return edited;
        } catch (error) {
          if (errorKind(error) === EDIT_NOT_PERMITTED) setDenied(true);
          const reason = errorKind(error) === UNSAVED_PAGE_EDITS ? t('organize.duplicateUnsaved') : errorMessage(error);
          refused = t('organize.changeFailed', { reason });
          setFailed({ said: reason, whole: false });
          return null;
        } finally {
          busy.current = false;
          setPending(false);
        }
      })();
      settled.current = running;
      outliving.add(handle, running.then(() => refused));
      return running;
    },
    [onEdited, outliving, handle, t],
  );

  /** Runs `step` once the step in flight, if any, has ended: never dropped. */
  const runInTurn = useCallback(
    async <Edited extends EditedDocument>(step: () => Promise<Edited>): Promise<Edited | null> => {
      let waited = false;
      waiting.current++;
      try {
        while (busy.current) {
          waited = true;
          await settled.current;
        }
      } finally {
        waiting.current--;
      }
      return run(step, !waited);
    },
    [run],
  );

  const apply = useCallback(
    (edit: PageEdit) =>
      run(async () => {
        const now = editNow(edit, info, infoNow());
        if (!now) throw new Error(t('organize.pagesGone'));
        return engine.applyEdit(handle, now);
      }),
    [run, engine, handle, info, infoNow, t],
  );
  /**
   * Adds the prepared import sources `ids` after the last page, as one step;
   * after the edit in flight, if there is one.
   */
  const importPrepared = useCallback(
    (ids: readonly number[]): Promise<ImportedDocument | null> =>
      runInTurn(() => engine.importPrepared(handle, ids, outliving.landed(handle)?.info.pageCount ?? pageCount.current)),
    [runInTurn, engine, handle, outliving],
  );
  /** Puts a copy of `pages` right after them, as one step. */
  const duplicate = useCallback(
    async (pages: PageRun): Promise<DuplicatedDocument | null> => {
      const duplicated = await run(async () => {
        const now = runNow(pagesOf(info, pages), infoNow());
        if (!now) throw new Error(t('organize.pagesGone'));
        return engine.duplicatePages(handle, now.from, now.count);
      });
      if (duplicated) setNotes(duplicated.notes);
      return duplicated;
    },
    [run, engine, handle, info, infoNow, t],
  );
  /** Hands Extract `pages` where they are once the steps asked for before are in. */
  const extract = useCallback(
    async (pages: PageRun, open: (pages: PageRun) => void) => {
      setFailed(null);
      const before = outliving.pending(handle);
      if (!before) return open(pages);
      await before;
      const now = runNow(pagesOf(info, pages), infoNow());
      if (now) open(now);
      else setFailed({ said: t('extract.pagesGone'), whole: true });
    },
    [outliving, handle, info, infoNow, t],
  );
  const canUndo = !!document.canUndo;
  const canRedo = !!document.canRedo;
  /** What there is to undo and redo by the time a step runs. */
  const historyNow = useCallback(() => outliving.landed(handle) ?? { canUndo, canRedo }, [outliving, handle, canUndo, canRedo]);
  const undo = useCallback(
    () => (canUndo || outliving.pending(handle) ? run(() => engine.undo(handle), true, (ended) => ended.at(-1) === null && historyNow().canUndo) : Promise.resolve(null)),
    [run, engine, handle, canUndo, outliving, historyNow],
  );
  const redo = useCallback(
    // A change that goes in before it leaves nothing to redo; an undo, that very step.
    () => (canRedo || outliving.pending(handle) ? run(() => engine.redo(handle), true, () => historyNow().canRedo) : Promise.resolve(null)),
    [run, engine, handle, canRedo, outliving, historyNow],
  );

  return { allowed, pending, failure: failed?.said ?? null, failureWhole: failed?.whole ?? false, notes, canUndo, canRedo, apply, importPrepared, duplicate, extract, undo, redo };
}
