// Opening a document: reads the picked file, hands its bytes to the engine,
// asks for a password when the core says one is needed, and tracks what the
// UI should show. Container logic only, no markup.

import { useCallback, useEffect, useRef, useState } from 'react';
import { PASSWORD_REQUIRED, WRONG_PASSWORD, errorKind, errorMessage } from '@vitela/core';
import type { Annotation, DocumentHandle, DocumentInfo, EditedDocument, Engine, FormField } from '@vitela/core';
import type { WritableFileHandle } from '../../platform/fileHandle';
import { recordFileStamp, type FileStamp } from '../../platform/fileStamp';

/**
 * What a document opens from: a picked or dropped `File`, or bytes the host
 * page handed over (fetched from a URL, or already in memory). Read afresh on
 * every attempt (a password retry), because the engine takes the bytes by
 * transfer; a read that fails is a failed open, with its message.
 */
export interface PdfSource {
  readonly name: string;
  arrayBuffer(): Promise<ArrayBuffer>;
}

/**
 * What a host says of a document it reopens from a crash-recovery copy (the
 * bytes a save would have written when the app went away): it has edits the
 * file it came from does not have, so it opens with unsaved changes.
 */
export interface RecoveredDocument {
  /**
   * Whether those bytes already broke a signature the file carries (the copy
   * was taken with the user's edits applied). Save then asks before writing
   * over the signed file, as it would have before the copy was taken.
   */
  readonly breaksSignatures: boolean;
}

export interface OpenDocument {
  readonly name: string;
  readonly info: DocumentInfo;
  /** The engine's handle: every render of this document names it. */
  readonly handle: DocumentHandle;
  /** Bumps on every successful open, so views reset for a same-named file. */
  readonly generation: number;
  /**
   * The handle to save back over the opened file, when the browser gave one
   * (Chromium's picker or drop). Without it, saving downloads.
   */
  readonly fileHandle?: WritableFileHandle;
  /** Set when the document was reopened from a crash-recovery copy (see `RecoveredDocument`). */
  readonly recovered?: RecoveredDocument;
  /**
   * Where the edit history stands, as the last edit, undo or redo reported it
   * (unset until the first one: a freshly opened document has no history).
   */
  readonly canUndo?: boolean;
  readonly canRedo?: boolean;
  /**
   * The session's annotations as the last edit, undo or redo reported them
   * (the engine's snapshot, on the pages as drawn). Unset until then: a
   * freshly opened document has none (the file's own are in pdfium's bitmap).
   */
  readonly annotations?: readonly Annotation[];
  /**
   * The form fields as the last edit, undo or redo reported them. Unset until
   * then: the open does not list them, the viewer asks the engine.
   */
  readonly formFields?: readonly FormField[];
  /**
   * The engine's repaint of the pages in place as the last edit, undo or
   * redo reported it (a watermark; see `EditedDocument.paintRevision`). Unset
   * (0) until then: the pixels are the file's.
   */
  readonly paintRevision?: number;
  /**
   * The engine's in-memory base the page-content reads are valid against, as
   * the last edit, undo or redo reported it (see
   * `EditedDocument.contentBaseGeneration`). Unset (0) until then.
   */
  readonly contentBaseGeneration?: number;
  /**
   * The file each PDF added to this document came from, by the block source
   * id the import reported (the engine never sees a file name). Unset until
   * the first import.
   */
  readonly sourceNames?: ReadonlyMap<number, string>;
  /**
   * The image of each stamp added to this document, by annotation id, as a
   * URL to draw (the engine never hands a stamp's image back). Kept across
   * undo and redo: a redone stamp comes back with its id, and ids are never
   * reused. Unset until the first stamp.
   */
  readonly stampImages?: ReadonlyMap<number, string>;
}

/** What is happening besides showing the open document, if any. */
export type Activity =
  | { readonly kind: 'idle' }
  | { readonly kind: 'opening'; readonly name: string }
  | {
      readonly kind: 'password';
      readonly name: string;
      /** The last password tried did not open the document. */
      readonly wrong: boolean;
      /** A password is being checked right now. */
      readonly checking: boolean;
    }
  | { readonly kind: 'failed'; readonly name: string; readonly message: string };

export interface DocumentState {
  /**
   * The document on screen. A failed or cancelled open leaves it in place;
   * it is closed in the engine only once a new one has opened.
   */
  readonly document: OpenDocument | null;
  readonly activity: Activity;
}

const IDLE: Activity = { kind: 'idle' };

export function useDocument(engine: Engine) {
  const [state, setState] = useState<DocumentState>({ document: null, activity: IDLE });
  const latest = useRef(0);
  /** The file waiting for a password; `null` when no prompt is open. */
  const locked = useRef<{ file: PdfSource; fileHandle?: WritableFileHandle; attempt: number; recovered?: RecoveredDocument } | null>(
    null,
  );
  /** The handle of the document on screen, the one engine document kept. */
  const shown = useRef<DocumentHandle | null>(null);
  /** The page count of the document on screen as of its last edit, set before any render shows it. */
  const pageCount = useRef(0);
  /** The last edit's answer, and its document: ahead of the render that shows it. */
  const lastEdit = useRef<{ readonly handle: DocumentHandle; readonly edited: EditedDocument } | null>(null);
  const release = useCallback(
    // Nothing to recover if a close fails: the handle is never used again.
    (handle: DocumentHandle) => void engine.close(handle).catch(() => {}),
    [engine],
  );

  // The document on screen goes with the editor: a host that keeps its engine
  // (and mounts the editor again later) must not keep every document opened.
  // Only on unmount, with the engine as it is then.
  const releaseNow = useRef(release);
  useEffect(() => {
    releaseNow.current = release;
  }, [release]);
  // An open still in flight when the editor goes is handed back as it lands
  // (`current()` turns false). A flag, not a bump of `latest`: StrictMode runs
  // this cleanup once on mount, and the editor's first open must survive it.
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      if (shown.current !== null) releaseNow.current(shown.current);
      shown.current = null;
    };
  }, []);

  const attempt = useCallback(
    (
      file: PdfSource,
      fileHandle: WritableFileHandle | undefined,
      attemptId: number,
      password: string | undefined,
      recovered: RecoveredDocument | undefined,
    ) => {
      const current = () => mounted.current && attemptId === latest.current;
      // Read afresh each time: the engine takes the bytes by transfer.
      file
        .arrayBuffer()
        .then((buffer) => engine.open(new Uint8Array(buffer), password))
        .then(
          ({ handle, info }) => {
            // Superseded or cancelled while the engine was opening it: the
            // engine still holds it, so hand it back rather than drop it.
            if (!current()) return release(handle);
            locked.current = null;
            const previous = shown.current;
            shown.current = handle;
            pageCount.current = info.pageCount;
            const document: OpenDocument = { name: file.name, info, handle, generation: attemptId, fileHandle };
            setState({ document: recovered ? { ...document, recovered } : document, activity: IDLE });
            if (previous !== null) release(previous);
          },
          (error: unknown) => {
            if (!current()) return;
            const kind = errorKind(error);
            if (kind === PASSWORD_REQUIRED || kind === WRONG_PASSWORD) {
              locked.current = { file, fileHandle, attempt: attemptId, recovered };
              const wrong = password !== undefined;
              setState((s) => ({ ...s, activity: { kind: 'password', name: file.name, wrong, checking: false } }));
            } else {
              locked.current = null;
              setState((s) => ({ ...s, activity: { kind: 'failed', name: file.name, message: errorMessage(error) } }));
            }
          },
        );
    },
    [engine, release],
  );

  const open = useCallback(
    (file: PdfSource, fileHandle?: WritableFileHandle, opened?: FileStamp, recovered?: RecoveredDocument) => {
      const attemptId = ++latest.current;
      locked.current = null;
      // The file as the user opened it, to notice a change made behind our back before a save.
      if (fileHandle) recordFileStamp(fileHandle, opened);
      setState((s) => ({ ...s, activity: { kind: 'opening', name: file.name } }));
      attempt(file, fileHandle, attemptId, undefined, recovered);
    },
    [attempt],
  );

  const submitPassword = useCallback(
    (password: string) => {
      const pending = locked.current;
      if (!pending || pending.attempt !== latest.current) return;
      setState((s) =>
        s.activity.kind === 'password' ? { ...s, activity: { ...s.activity, checking: true } } : s,
      );
      attempt(pending.file, pending.fileHandle, pending.attempt, password, pending.recovered);
    },
    [attempt],
  );

  const cancelPassword = useCallback(() => {
    // Invalidates any password check still in flight.
    latest.current++;
    locked.current = null;
    setState((s) => ({ ...s, activity: IDLE }));
  }, []);

  /**
   * Closes the document on screen (its edits not saved are lost: the host
   * asks first) and drops any open still in flight or waiting for a password.
   */
  const close = useCallback(() => {
    latest.current++;
    locked.current = null;
    const previous = shown.current;
    shown.current = null;
    pageCount.current = 0;
    setState({ document: null, activity: IDLE });
    if (previous !== null) release(previous);
  }, [release]);

  /**
   * The document after an edit, undo or redo (`info` changes with it: page
   * count, sizes, ids; and the annotation snapshot). An answer for a document no longer on screen is
   * dropped; the result says whether it was taken.
   */
  const revise = useCallback((handle: DocumentHandle, edited: EditedDocument): boolean => {
    if (shown.current !== handle) return false;
    pageCount.current = edited.info.pageCount;
    lastEdit.current = { handle, edited };
    setState((s) =>
      s.document?.handle === handle
        ? {
            ...s,
            document: {
              ...s.document,
              info: edited.info,
              canUndo: edited.canUndo,
              canRedo: edited.canRedo,
              annotations: edited.annotations,
              formFields: edited.formFields,
              paintRevision: edited.paintRevision ?? 0,
              contentBaseGeneration: edited.contentBaseGeneration ?? 0,
            },
          }
        : s,
    );
    return true;
  }, []);

  /** The document on screen is now the file `fileHandle` (Save as): its name, and where Save writes. */
  const becomeFile = useCallback((handle: DocumentHandle, fileHandle: WritableFileHandle) => {
    setState((s) =>
      s.document?.handle === handle ? { ...s, document: { ...s.document, name: fileHandle.name, fileHandle } } : s,
    );
  }, []);

  /** Records which file each imported PDF came from, for the document still on screen. */
  const nameSources = useCallback((handle: DocumentHandle, names: readonly (readonly [number, string])[]) => {
    setState((s) =>
      s.document?.handle === handle
        ? { ...s, document: { ...s.document, sourceNames: new Map([...(s.document.sourceNames ?? []), ...names]) } }
        : s,
    );
  }, []);

  /** Keeps stamp `id`'s image for the document still on screen. */
  const keepStampImage = useCallback((handle: DocumentHandle, id: number, href: string) => {
    setState((s) =>
      s.document?.handle === handle
        ? { ...s, document: { ...s.document, stampImages: new Map([...(s.document.stampImages ?? []), [id, href]]) } }
        : s,
    );
  }, []);

  /**
   * The page count of the document on screen now: after an edit has landed,
   * before a render has brought it (what a tool that waited for the edits reads).
   */
  const pageCountNow = useCallback(() => pageCount.current, []);
  const landed = useCallback((handle: DocumentHandle) => (lastEdit.current?.handle === handle ? lastEdit.current.edited : null), []);

  return { state, open, close, submitPassword, cancelPassword, revise, becomeFile, nameSources, keepStampImage, pageCountNow, landed };
}
