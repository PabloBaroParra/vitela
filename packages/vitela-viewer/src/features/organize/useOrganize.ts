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

import { useCallback, useContext, useEffect, useRef, useState } from 'react';
import { EDIT_NOT_PERMITTED, UNSAVED_PAGE_EDITS, errorKind, errorMessage } from '@vitela/core';
import type { DuplicateNote, DuplicatedDocument, EditedDocument, Engine, ImportedDocument, PageEdit } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import type { OpenDocument } from '../document/useDocument';
import { useSaveWaitsFor } from '../save/MarkDirtyContext';
import { OutlivingStepsContext, lastRefusal, type Refusals } from '../save/outlivingSteps';
import type { PageRun } from './selection';

const NO_NOTES: readonly DuplicateNote[] = [];

export type OrganizeSession = ReturnType<typeof useOrganize>;

export function useOrganize(engine: Engine, document: OpenDocument, onEdited: (edited: EditedDocument) => void) {
  const t = useT();
  const [pending, setPending] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);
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
  const { handle } = document;
  const outliving = useContext(OutlivingStepsContext);
  useEffect(() => {
    let live = true;
    void outliving.pending(handle)?.then((ended) => {
      const refusal = lastRefusal(ended);
      if (live && refusal !== null) setFailure(refusal);
    });
    return () => {
      live = false;
    };
  }, [outliving, handle]);
  const allowed = document.info.documentAssemblyAllowed && !denied;

  /** The page count as of the last render: an import appends after the pages there are now. */
  const pageCount = useRef(document.info.pageCount);
  pageCount.current = document.info.pageCount;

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
      if (clearFailure) setFailure(null);
      setNotes(NO_NOTES);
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
          setFailure(errorKind(error) === UNSAVED_PAGE_EDITS ? t('organize.duplicateUnsaved') : errorMessage(error));
          return null;
        } finally {
          busy.current = false;
          setPending(false);
        }
      })();
      settled.current = running;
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

  const apply = useCallback((edit: PageEdit) => run(() => engine.applyEdit(handle, edit)), [run, engine, handle]);
  /**
   * Adds the prepared import sources `ids` after the last page, as one step;
   * after the edit in flight, if there is one.
   */
  const importPrepared = useCallback(
    (ids: readonly number[]): Promise<ImportedDocument | null> =>
      runInTurn(() => engine.importPrepared(handle, ids, pageCount.current)),
    [runInTurn, engine, handle],
  );
  /** Puts a copy of `pages` right after them, as one step. */
  const duplicate = useCallback(
    async (pages: PageRun): Promise<DuplicatedDocument | null> => {
      const duplicated = await run(() => engine.duplicatePages(handle, pages.from, pages.count));
      if (duplicated) setNotes(duplicated.notes);
      return duplicated;
    },
    [run, engine, handle],
  );
  const canUndo = !!document.canUndo;
  const canRedo = !!document.canRedo;
  const undo = useCallback(
    () => (canUndo || outliving.pending(handle) ? run(() => engine.undo(handle), true, (ended) => ended.at(-1) === null) : Promise.resolve(null)),
    [run, engine, handle, canUndo, outliving],
  );
  const redo = useCallback(
    () => // What goes in before it leaves nothing to redo.
      canRedo ? run(() => engine.redo(handle), true, (ended) => !ended.includes(null)) : Promise.resolve(null),
    [run, engine, handle, canRedo],
  );

  return { allowed, pending, failure, notes, canUndo, canRedo, apply, importPrepared, duplicate, undo, redo };
}
