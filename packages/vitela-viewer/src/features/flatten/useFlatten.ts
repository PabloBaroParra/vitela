// Flatten annotations: a copy of the document whose annotations are part of
// its pages, as on the Linux shell. Both questions (may it be flattened, is
// it signed) are asked as the dialog opens, so the dialog can say why not, or
// that the signature will not verify, before anything runs.
//
// The core makes the copy from the session as it is now, after the queued
// edits (as Save waits for them), whether or not the pages show the
// annotations. It is delivered as a new file, like a compressed copy, even
// when there was nothing to flatten: only the core knows, once it has read
// every page. Nothing about the open document changes. Container logic
// only, no markup.

import { useCallback, useEffect, useRef, useState } from 'react';
import { errorMessage, type Engine } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { sentence } from '../../ui/text';
import type { OpenDocument } from '../document/useDocument';
import type { Delivery } from '../save/delivery';
import { flattenedName, flattenStatus } from './flattenText';

export type FlattenActivity =
  | { readonly kind: 'idle' }
  /** Asking the questions before the dialog opens. */
  | { readonly kind: 'checking' }
  /** The dialog is open. */
  | {
      readonly kind: 'choosing';
      /** Why it cannot run, as a sentence; `null` when it can. */
      readonly refusal: string | null;
      readonly signed: boolean;
    }
  /** The core is making the copy, or it is on its way to the delivery. */
  | { readonly kind: 'flattening' }
  | { readonly kind: 'done'; readonly message: string }
  | { readonly kind: 'failed'; readonly message: string };

const IDLE: FlattenActivity = { kind: 'idle' };

/** From the click until the dialog closes or the copy is delivered: Flatten cannot be started again. */
export function flattenBusy({ kind }: FlattenActivity): boolean {
  return kind === 'checking' || kind === 'choosing' || kind === 'flattening';
}

export type FlattenSession = ReturnType<typeof useFlatten>;

export function useFlatten(
  engine: Engine,
  document: OpenDocument | null,
  delivery: Delivery,
  /** Settles once the edits the editing screen has asked for so far have ended. */
  settleEdits?: () => Promise<unknown>,
) {
  const t = useT();
  const generation = document?.generation;
  const [activity, setActivity] = useState<FlattenActivity>(IDLE);
  const [forGeneration, setForGeneration] = useState(generation);
  /** The document on screen: an answer for an old document changes nothing. */
  const shown = useRef(generation);
  /** True from the click until the dialog closes or the run ends: one at a time. */
  const busy = useRef(false);

  // A new document starts clean (adjusting state while rendering).
  if (forGeneration !== generation) {
    setForGeneration(generation);
    setActivity(IDLE);
  }
  useEffect(() => {
    shown.current = generation;
    busy.current = false;
  }, [generation]);

  const open = useCallback(async () => {
    if (!document || busy.current) return;
    busy.current = true;
    setActivity({ kind: 'checking' });
    let refusal: string | null = null;
    let signed = false;
    try {
      const refused = await engine.flattenRefusal(document.handle);
      if (refused) refusal = sentence(refused);
      // A failed question refuses rather than guessing "unsigned".
      else signed = await engine.extractSourceIsSigned(document.handle);
    } catch (error) {
      refusal = sentence(errorMessage(error));
    }
    if (shown.current === document.generation) setActivity({ kind: 'choosing', refusal, signed });
  }, [engine, document]);

  const cancel = useCallback(() => {
    setActivity((a) => (a.kind === 'choosing' ? IDLE : a));
    busy.current = false;
  }, []);

  const flatten = useCallback(async () => {
    if (!document || activity.kind !== 'choosing' || activity.refusal !== null) return;
    const current = () => shown.current === document.generation;
    setActivity({ kind: 'flattening' });
    try {
      // The edits asked for before the click go in.
      await settleEdits?.();
      const { bytes, ...report } = await engine.flattenToBytes(document.handle);
      if (!current()) return;
      const outcome = await delivery.deliver({ bytes, name: flattenedName(t, document.name), destination: { kind: 'newFile' } });
      if (!current()) return;
      // A new file is never compared with the disk, so this cannot happen; say nothing was written if it does.
      const said = outcome.how === 'changedOnDisk' ? ({ how: 'cancelled' } as const) : outcome;
      setActivity({ kind: 'done', message: flattenStatus(t, said, report) });
    } catch (error) {
      if (current()) setActivity({ kind: 'failed', message: sentence(errorMessage(error)) });
    } finally {
      if (current()) busy.current = false;
    }
  }, [engine, document, delivery, settleEdits, activity, t]);

  return { activity, open, cancel, flatten };
}
