// Signing with a .pfx/.p12 certificate (T-277): the dialog unlocks the
// certificate, a click on a page places the visible signature, and the
// signed file goes where Save puts it — over the opened file when the
// browser allows it, else a download — and is reopened in place, clean, as
// the native shells reopen what they sign.
//
// The order is pdf-ffi's: the document's gate (`signingRefusal`) is asked as
// the dialog opens; the certificate is unlocked by the core, which keeps it
// in the engine's worker (its private key never reaches this page); signing
// saves the pending edits first and appends the signature. Nothing here
// keeps the password: it goes from the dialog's field straight into the one
// call that unlocks, and the certificate itself is dropped once the file is
// signed, or the placement is cancelled, or another document opens.
// Container logic only, no markup.

import { useCallback, useEffect, useRef, useState } from 'react';
import { WRONG_PASSWORD, errorKind, errorMessage, type Engine, type PageRect } from '@vitela/core';
import { useLocale, useT } from '../../i18n/LocaleContext';
import type { WritableFileHandle } from '../../platform/fileHandle';
import { pageKey } from '../annotations/useAnnotationEdits';
import type { OpenDocument } from '../document/useDocument';
import type { Delivery, Placement } from '../save/delivery';
import type { SaveOutcome } from '../save/outcome';
import type { OutlivingSteps } from '../save/outlivingSteps';
import { sentence } from '../../ui/text';
import { signatureLines } from './certificateText';

export type CertificateActivity =
  | { readonly kind: 'idle' }
  /** Asking the document's gate before the dialog opens. */
  | { readonly kind: 'checking' }
  /** The dialog is open. */
  | {
      readonly kind: 'unlocking';
      /** Why the document cannot be signed, as a sentence; `null` when it can. */
      readonly refusal: string | null;
      /** Why the last unlock failed, as a sentence. */
      readonly error: string | null;
      /** The certificate is with the core: the dialog waits. */
      readonly running: boolean;
    }
  /** Unlocked: the next click on a page places the signature. */
  | { readonly kind: 'placing'; readonly signerName: string }
  /** The signed file is being made and delivered. */
  | { readonly kind: 'signing' }
  | { readonly kind: 'done'; readonly outcome: SaveOutcome }
  | { readonly kind: 'failed'; readonly message: string };

/** What the dialog sends: the password is read from its field at the click and not kept. */
export interface CertificateRequest {
  readonly file: File | null;
  readonly password: string;
  readonly reason: string;
  readonly location: string;
}

const IDLE: CertificateActivity = { kind: 'idle' };

/** From the click until the signed file is delivered: signing cannot be started again. */
export function certificateBusy(activity: CertificateActivity): boolean {
  return (
    activity.kind === 'checking' || activity.kind === 'unlocking' || activity.kind === 'placing' || activity.kind === 'signing'
  );
}

/** The unlocked certificate, held for one placement on one document. */
interface Held {
  readonly id: number;
  readonly identityId: string;
  readonly signerName: string;
  readonly reason: string;
  readonly location: string;
  readonly generation: number;
}

export type CertificateSession = ReturnType<typeof useCertificateSigning>;

export function useCertificateSigning(
  engine: Engine,
  document: OpenDocument | null,
  delivery: Delivery,
  options: {
    /** Settles once the edits the editing screens have asked for so far have ended. */
    readonly settleEdits?: () => Promise<unknown>;
    /** The steps that may move pages, and the pages as the last one left them. */
    readonly steps?: Pick<OutlivingSteps, 'pending' | 'landed'>;
    /** Opens the signed bytes in place of the document, with the file they were written over (if they were). */
    readonly reopen: (name: string, bytes: Uint8Array, fileHandle?: WritableFileHandle) => void;
  },
) {
  const t = useT();
  const locale = useLocale();
  const { settleEdits, steps, reopen } = options;
  const generation = document?.generation;
  const [activity, setActivity] = useState<CertificateActivity>(IDLE);
  const [forGeneration, setForGeneration] = useState(generation);
  /** The document on screen: an answer for an old document changes nothing. */
  const shown = useRef(generation);
  /** True from the click until the signed file is delivered (or the dialog closes): one at a time. */
  const busy = useRef(false);
  const held = useRef<Held | null>(null);
  /** The next document is the signed one this hook reopened: its status line stays. */
  const reopening = useRef(false);

  const release = useCallback(() => {
    const certificate = held.current;
    held.current = null;
    if (certificate) void engine.closeSigningCertificate(certificate.id).catch(() => {});
  }, [engine]);

  // A new document starts clean (adjusting state while rendering), except the
  // signed one this hook reopened, which keeps saying what was done.
  if (forGeneration !== generation) {
    setForGeneration(generation);
    if (!reopening.current) setActivity(IDLE);
  }
  useEffect(() => {
    shown.current = generation;
    reopening.current = false;
    busy.current = false;
    // A certificate unlocked for another document goes.
    if (held.current && held.current.generation !== generation) release();
  }, [generation, release]);
  // Nor does it outlive the workspace.
  useEffect(() => release, [release]);

  const open = useCallback(async () => {
    if (!document || busy.current) return;
    busy.current = true;
    const asking = document.generation;
    setActivity({ kind: 'checking' });
    let refusal: string | null = null;
    try {
      const refused = await engine.signingRefusal(document.handle);
      if (refused) refusal = sentence(refused);
    } catch (error) {
      refusal = sentence(errorMessage(error));
    }
    if (shown.current !== asking) return;
    setActivity({ kind: 'unlocking', refusal, error: null, running: false });
  }, [engine, document]);

  const cancel = useCallback(() => {
    setActivity((a) => (a.kind === 'unlocking' && !a.running ? IDLE : a));
    if (!held.current) busy.current = false;
  }, []);

  const unlock = useCallback(
    async ({ file, password, reason, location }: CertificateRequest) => {
      if (!document || activity.kind !== 'unlocking' || activity.refusal !== null || activity.running) return;
      const unlocking = document.generation;
      const current = () => shown.current === unlocking;
      const refuse = (error: string) => {
        if (current()) setActivity({ kind: 'unlocking', refusal: null, error, running: false });
      };
      if (!file) return refuse(t('certificate.noFile'));
      setActivity({ kind: 'unlocking', refusal: null, error: null, running: true });
      let bytes: Uint8Array;
      try {
        bytes = new Uint8Array(await file.arrayBuffer());
      } catch (error) {
        return refuse(t('certificate.readFailed', { reason: errorMessage(error) }));
      }
      try {
        const certificate = await engine.openSigningCertificate(bytes, password);
        const identity = certificate.identities[0];
        if (!current() || !identity) {
          void engine.closeSigningCertificate(certificate.id).catch(() => {});
          return refuse(t('certificate.noIdentities'));
        }
        held.current = {
          id: certificate.id,
          identityId: identity.id,
          signerName: identity.signerName || identity.displayName,
          reason,
          location,
          generation: unlocking,
        };
        setActivity({ kind: 'placing', signerName: held.current.signerName });
      } catch (error) {
        refuse(errorKind(error) === WRONG_PASSWORD ? t('certificate.wrongPassword') : sentence(errorMessage(error)));
      }
    },
    [engine, document, activity, t],
  );

  /** Lets the unlocked certificate go without signing: Cancel, or Escape on the pages. */
  const cancelPlacing = useCallback(() => {
    if (activity.kind !== 'placing') return;
    release();
    busy.current = false;
    setActivity({ kind: 'done', outcome: { how: 'cancelled' } });
  }, [activity.kind, release]);

  /**
   * Signs with the box `rect` on the page as drawn that was `key` (see `pageKey`) at the click, wherever
   * it is by then: there is no undo. Refused if it went, or was turned. Call it from the click: Save's prompt needs it.
   */
  const place = useCallback(
    async (key: string, rect: PageRect) => {
      const certificate = held.current;
      if (!document || activity.kind !== 'placing' || !certificate || certificate.generation !== document.generation) return;
      const signing = document.generation;
      const current = () => shown.current === signing;
      setActivity({ kind: 'signing' });
      try {
        // First, while the click is fresh: the write-permission prompt, as Save asks it.
        const prepared = await delivery.prepare('overwrite', document);
        if (!prepared) {
          release();
          if (current()) setActivity({ kind: 'done', outcome: { how: 'cancelled' } });
          return;
        }
        // A file changed on disk since it was opened is not written over: the signed file is downloaded.
        let destination: Placement = prepared.kind === 'changedOnDisk' ? { kind: 'unverified' } : prepared;
        // The edits asked for before the click go in.
        await settleEdits?.();
        // And any that may move pages asked for since: from here to the core nothing comes between.
        for (let left = steps?.pending(document.handle); left; left = steps?.pending(document.handle)) await left;
        const info = steps?.landed(document.handle)?.info ?? document.info;
        const pageIndex = info.pageIds.findIndex((_, index) => pageKey(info, index) === key);
        if (pageIndex < 0) throw new Error(t('certificate.pageChanged'));
        const lines = signatureLines(t, locale, {
          signerName: certificate.signerName,
          signedAt: new Date(),
          reason: certificate.reason,
          location: certificate.location,
        });
        let bytes: Uint8Array;
        try {
          bytes = await engine.signToBytes(document.handle, certificate.id, certificate.identityId, {
            pageIndex,
            rect,
            lines,
            reason: certificate.reason.trim() || null,
            location: certificate.location.trim() || null,
          });
        } finally {
          release();
        }
        if (!current()) return;
        // Kept apart from what the delivery is handed, for the reopen.
        const signed = bytes.slice();
        let outcome = await delivery.deliver({ bytes, name: document.name, destination });
        if (outcome.how === 'changedOnDisk') {
          destination = { kind: 'unverified' };
          outcome = await delivery.deliver({ bytes, name: document.name, destination });
        }
        if (!current() || outcome.how === 'changedOnDisk') return;
        setActivity({ kind: 'done', outcome });
        // The signed file is the document now: reopened clean, with the file
        // it was written over (a download has none to write over again).
        reopening.current = true;
        reopen(document.name, signed, outcome.how === 'wrote' ? document.fileHandle : undefined);
      } catch (error) {
        release();
        if (current()) setActivity({ kind: 'failed', message: sentence(errorMessage(error)) });
      } finally {
        if (current()) busy.current = false;
      }
    },
    [engine, document, delivery, settleEdits, steps, reopen, activity.kind, release, t, locale],
  );

  return { activity, open, cancel, unlock, cancelPlacing, place };
}
