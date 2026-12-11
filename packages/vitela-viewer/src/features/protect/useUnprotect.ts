// Remove password: the inverse of Protect, in Protect's order. Both
// questions (does it need the permissions password typed — refused when there
// is no password to remove — and would a signature break) are asked as the
// dialog opens, so the dialog can say why, or ask, before anything runs.
//
// Only the owner may lift the protection. A document opened with its
// permissions password removes it with one confirmation; one opened with its
// open password, or with none (an empty open password), asks for the
// permissions password, and the core checks it against the document's own
// encryption. A missing or wrong one keeps the dialog open, with what was
// typed still in it; an empty field is sent as none, so the core asks for it
// rather than calling it wrong. The password lives only in the dialog's field and in
// the one call that removes the protection: never in this state.
//
// Refusals are shown as whole localized sentences chosen by the core's
// error kind (`unprotectRefusalText`); anything else keeps the core's words.
//
// Like a protected copy, the copy without a password is a download: the open
// document, its protection, its pending edits and its undo history stay
// exactly as they were. Container logic only, no markup.

import { useCallback, useEffect, useRef, useState } from 'react';
import { EDIT_NOT_PERMITTED, WRONG_PASSWORD, errorKind, errorMessage, type Engine } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import type { OpenDocument } from '../document/useDocument';
import type { Delivery } from '../save/delivery';
import type { SaveOutcome } from '../save/outcome';
import { unprotectRefusalText, unprotectedName } from './protectText';

export type UnprotectActivity =
  | { readonly kind: 'idle' }
  /** Asking the questions before the dialog opens. */
  | { readonly kind: 'checking' }
  /** The dialog is open. */
  | {
      readonly kind: 'choosing';
      /** Why it cannot run, as a sentence; `null` when it can. */
      readonly refusal: string | null;
      /** The document was not opened with its permissions password: the dialog asks for it. */
      readonly needsPassword: boolean;
      /** Confirming is the user's yes to breaking the file's signature. */
      readonly signaturesWillBreak: boolean;
      /** The core's refusal of the last permissions password sent, as a sentence. */
      readonly error: string | null;
      /** The core is writing the copy: the dialog waits. */
      readonly running: boolean;
    }
  /** The copy is on its way to the delivery. */
  | { readonly kind: 'delivering' }
  | { readonly kind: 'done'; readonly outcome: SaveOutcome }
  | { readonly kind: 'failed'; readonly message: string };

const IDLE: UnprotectActivity = { kind: 'idle' };

/** From the click until the copy is delivered: Remove password cannot be started again. */
export function unprotectBusy(activity: UnprotectActivity): boolean {
  return activity.kind === 'checking' || activity.kind === 'choosing' || activity.kind === 'delivering';
}

/** The core refused the permissions password typed (missing or wrong): the dialog stays for another try. */
function passwordRefused(error: unknown): boolean {
  const kind = errorKind(error);
  return kind === WRONG_PASSWORD || kind === EDIT_NOT_PERMITTED;
}

export type UnprotectSession = ReturnType<typeof useUnprotect>;

export function useUnprotect(
  engine: Engine,
  document: OpenDocument | null,
  delivery: Delivery,
  /** Settles once the edits the editing screen has asked for so far have ended. */
  settleEdits?: () => Promise<unknown>,
) {
  const t = useT();
  const generation = document?.generation;
  const [activity, setActivity] = useState<UnprotectActivity>(IDLE);
  const [forGeneration, setForGeneration] = useState(generation);
  /** The document on screen: an answer for an old document changes nothing. */
  const shown = useRef(generation);
  /** True from the click until the dialog closes: one at a time. */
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
    const asking = document.generation;
    setActivity({ kind: 'checking' });
    let refusal: string | null = null;
    let needsPassword = false;
    let signaturesWillBreak = false;
    try {
      needsPassword = await engine.unprotectionNeedsPermissionsPassword(document.handle);
      // A failed question refuses rather than guessing "unsigned": a guess
      // could hand over a copy whose signature silently broke.
      signaturesWillBreak = await engine.unprotectionInvalidatesSignatures(document.handle);
    } catch (error) {
      refusal = unprotectRefusalText(t, error);
    }
    if (shown.current !== asking) return;
    setActivity({ kind: 'choosing', refusal, needsPassword, signaturesWillBreak, error: null, running: false });
  }, [engine, document, t]);

  const cancel = useCallback(() => {
    setActivity((a) => (a.kind === 'choosing' && !a.running ? IDLE : a));
    busy.current = false;
  }, []);

  const unprotect = useCallback(
    async (permissionsPassword: string | null) => {
      if (!document || activity.kind !== 'choosing' || activity.refusal !== null || activity.running) return;
      const { signaturesWillBreak, needsPassword } = activity;
      const running = document.generation;
      const current = () => shown.current === running;
      setActivity({ ...activity, error: null, running: true });
      let bytes: Uint8Array;
      try {
        // The edits asked for before the click go in.
        await settleEdits?.();
        // The dialog showed the signature warning and its button said so:
        // confirming it is the acknowledgement, never a second prompt.
        bytes = await engine.unprotectToBytes(
          document.handle,
          needsPassword ? permissionsPassword || null : null,
          signaturesWillBreak,
        );
      } catch (error) {
        if (!current()) return;
        if (needsPassword && passwordRefused(error)) {
          // The dialog stays, with what was typed, so it can be corrected.
          setActivity({ ...activity, error: unprotectRefusalText(t, error), running: false });
        } else {
          setActivity({ kind: 'failed', message: errorMessage(error) });
          busy.current = false;
        }
        return;
      }
      if (!current()) return;
      // The bytes are ready: the dialog (and the password in its field) goes.
      setActivity({ kind: 'delivering' });
      try {
        const outcome = await delivery.deliver({ bytes, name: unprotectedName(document.name), destination: { kind: 'newFile' } });
        if (!current()) return;
        // A new file is never compared with the disk, so this cannot happen; say nothing was written if it does.
        setActivity({ kind: 'done', outcome: outcome.how === 'changedOnDisk' ? { how: 'cancelled' } : outcome });
      } catch (error) {
        if (current()) setActivity({ kind: 'failed', message: errorMessage(error) });
      } finally {
        if (current()) busy.current = false;
      }
    },
    [engine, document, delivery, settleEdits, activity, t],
  );

  return { activity, open, cancel, unprotect };
}
