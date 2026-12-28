// Save as: the open document written to a file the user chooses, which then
// IS the document's file. Without a picker, a copy downloaded under a name the
// user gives, which changes nothing here. Container logic only.
//
// The bytes come FIRST. The browser's picker empties the file it hands back,
// so whatever can stop the save happens before it opens: the edits asked for
// land, the engine makes the bytes, the signature question is answered, and
// the document is still the one on screen. After it there is only the write.
// Edits that land meanwhile are not in the file, and stay unsaved.
//
// If the write fails the chosen file may be empty, and is not ours to delete:
// the bytes are kept, to try again or to download, until the user lets go.
// From the pick until the write ends the document counts as unsaved, edits or
// not: closing the page then would lose both.

import { useCallback, useEffect, useRef, type RefObject } from 'react';
import { EngineError, SIGNATURES_WOULD_BE_INVALIDATED, errorKind, errorMessage, type Engine } from '@vitela/core';
import type { WritableFileHandle } from '../../platform/fileHandle';
import { writeToHandle } from '../../platform/fileWrite';
import type { OpenDocument } from '../document/useDocument';
import type { Delivery } from './delivery';
import { pdfFileName } from './fileName';
import type { SaveActivity } from './useSave';

/** What Save as asks of, and tells, the document's owner. */
export interface SaveAsEvents {
  /** Whether the document is on screen: no question is asked for one that is not. Default: it is. */
  readonly shown?: (() => boolean) | undefined;
  /** `handle`'s file was chosen: what it had is gone, whoever else has it open. */
  readonly taken?: (handle: WritableFileHandle) => void;
  /** The file is written, and the document is now that file. */
  readonly saved: (handle: WritableFileHandle) => void;
}

/** What `useSave` lends: its state, shared so that one save at a time runs. */
interface SaveState {
  readonly running: RefObject<number | undefined>;
  readonly edits: RefObject<number>;
  readonly shown: RefObject<number | undefined>;
  readonly settleEdits: () => Promise<void>;
  readonly setActivity: (next: SaveActivity) => void;
  readonly holdUnsaved: () => void;
  readonly setSaved: () => void;
}

/** The bytes of a save, made and waiting for a file. */
interface Prepared {
  readonly document: OpenDocument;
  readonly bytes: Uint8Array;
  /** The edits that are in `bytes`. */
  readonly edits: number;
  /** The file chosen, once one is. */
  readonly target?: WritableFileHandle;
}

export function useSaveAs(
  engine: Engine,
  document: OpenDocument | null,
  delivery: Delivery,
  state: SaveState,
  events: SaveAsEvents | undefined,
) {
  const { running, edits, shown, settleEdits, setActivity, holdUnsaved, setSaved } = state;
  const prepared = useRef<Prepared | null>(null);
  const told = useRef(events);
  useEffect(() => {
    told.current = events;
  }, [events]);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const generation = document?.generation;
  useEffect(() => () => void (prepared.current = null), [generation]);

  /** Runs one step of a save for `of`, unless one is running. */
  const step = useCallback(
    async (of: OpenDocument, work: () => Promise<SaveActivity>) => {
      if (running.current === of.generation) return;
      running.current = of.generation;
      setActivity({ kind: 'saving' });
      let next: SaveActivity;
      try {
        next = await work();
      } catch (error) {
        next =
          errorKind(error) === SIGNATURES_WOULD_BE_INVALIDATED
            ? { kind: 'confirmSignatures', forCopy: false, saveAs: true }
            : { kind: 'failed', message: errorMessage(error) };
      } finally {
        if (running.current === of.generation) running.current = undefined;
      }
      if (!mounted.current || shown.current !== of.generation) return;
      // A question for a document that is no longer on screen would hang over another one.
      const hidden = next.kind !== 'done' && next.kind !== 'failed' && next.kind !== 'notWritten' && told.current?.shown?.() === false;
      setActivity(hidden ? { kind: 'done', outcome: { how: 'cancelled' } } : next);
    },
    [running, shown, setActivity],
  );

  /** The only step after a file is chosen. */
  const write = useCallback(
    async (save: Prepared, target: WritableFileHandle): Promise<SaveActivity> => {
      const current = () => mounted.current && shown.current === save.document.generation;
      if (current()) {
        prepared.current = { ...save, target };
        holdUnsaved();
      }
      told.current?.taken?.(target);
      if (!(await writeToHandle(target, save.bytes))) return { kind: 'notWritten', name: target.name };
      if (current()) {
        prepared.current = null;
        told.current?.saved(target);
        if (edits.current === save.edits) setSaved();
      }
      return { kind: 'done', outcome: { how: 'savedAs', name: target.name } };
    },
    [edits, shown, holdUnsaved, setSaved],
  );

  const choose = useCallback(
    async (save: Prepared): Promise<SaveActivity> => {
      const cancelled: SaveActivity = { kind: 'done', outcome: { how: 'cancelled' } };
      const open = mounted.current && shown.current === save.document.generation && told.current?.shown?.() !== false;
      if (!open || !delivery.chooseFile) return cancelled;
      prepared.current = save;
      const choice = await delivery.chooseFile(pdfFileName(save.document.name) ?? 'document.pdf', save.document.fileHandle);
      if (choice === 'needsGesture') return { kind: 'ready' };
      if (choice === 'unavailable') return { kind: 'naming' };
      if (choice !== 'cancelled') return write(save, choice);
      prepared.current = null;
      return cancelled;
    },
    [delivery, shown, write],
  );

  const prepare = useCallback(
    (invalidateSignatures: boolean) => {
      if (!document) return;
      void step(document, async () => {
        await settleEdits();
        const made = edits.current;
        // A recovery copy that already broke a signature looks unsigned-safe to the engine (see useSave).
        if (document.recovered?.breaksSignatures && !invalidateSignatures) {
          throw new EngineError(SIGNATURES_WOULD_BE_INVALIDATED, 'the recovered copy breaks a signature of the file');
        }
        const bytes = await engine.saveToBytes(document.handle, invalidateSignatures);
        return choose({ document, bytes, edits: made });
      });
    },
    [engine, document, edits, settleEdits, step, choose],
  );

  /** Goes on with the bytes already made, after a question about them. */
  const resume = useCallback(
    (work: (save: Prepared) => Promise<SaveActivity>) => {
      const save = prepared.current;
      if (save) void step(save.document, () => work(save));
    },
    [step],
  );
  const download = useCallback(
    async ({ bytes }: Prepared, name: string) => {
      await delivery.deliver({ bytes, name, destination: { kind: 'newFile' } });
      prepared.current = null;
    },
    [delivery],
  );

  const saveAs = useCallback(() => prepare(false), [prepare]);
  const saveSignedAs = useCallback(() => prepare(true), [prepare]);
  /** From a fresh click: the picker again. */
  const chooseAgain = useCallback(() => resume(choose), [resume, choose]);
  const writeAgain = useCallback(() => resume((save) => (save.target ? write(save, save.target) : choose(save))), [resume, write, choose]);
  /** Without a picker: the copy, under the name given. */
  const saveNamedCopy = useCallback(
    (name: string) =>
      resume(async (save) => {
        await download(save, name);
        return { kind: 'done', outcome: { how: 'copied', name } };
      }),
    [resume, download],
  );
  /** After a failed write: the bytes, downloaded. */
  const rescueCopy = useCallback(
    () =>
      resume(async (save) => {
        const name = pdfFileName(save.target?.name ?? save.document.name) ?? 'document.pdf';
        await download(save, name);
        return { kind: 'done', outcome: { how: 'rescued', name } };
      }),
    [resume, download],
  );
  const dismiss = useCallback(() => {
    prepared.current = null;
    setActivity({ kind: 'idle' });
  }, [setActivity]);

  return {
    /** Undefined where the delivery decides where bytes go (a host's `onSave`). */
    saveAs: delivery.chooseFile ? saveAs : undefined,
    saveSignedAs,
    chooseAgain,
    writeAgain,
    saveNamedCopy,
    rescueCopy,
    dismissSaveAs: dismiss,
  };
}
