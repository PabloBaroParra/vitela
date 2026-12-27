// Selecting text on a page: a press sets the anchor, every move asks the
// engine for the text and rects between the anchor and the pointer, and a
// double click selects a word. The selection stays on the page the press
// landed on, and remembers which page sat there at the press (`keyOf`): the
// page list can change under a selection (an undo of a page move) before the
// selection is dropped. Container logic only, no markup.
//
// The engine answers in its own time while the pointer keeps moving, so at
// most one request is in flight: moves that arrive meanwhile collapse into
// the latest one, and an answer that is no longer the latest is dropped. The
// last answer can so land after the release: `settled` says when both are in.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { TEXT_EXTRACTION_DENIED, errorKind } from '@vitela/core';
import type { DocumentHandle, Engine, PagePoint, PageRects, TextSelection } from '@vitela/core';

export interface PageSelection {
  readonly pageIndex: number;
  /** What sat at `pageIndex` when the selection was started (the caller's `keyOf`). */
  readonly pageKey: string;
  /** The selected text as the core reads it (`textIn`): what Copy copies. */
  readonly text: string;
  readonly rects: PageRects;
}

/** What a text layer calls on pointer input over page `pageIndex`. */
export interface TextInput {
  start(pageIndex: number, point: PagePoint): void;
  extend(point: PagePoint): void;
  finish(): void;
  /** The browser took the drag's pointer away (a touch that became a scroll): nothing was selected. */
  cancel(): void;
  selectWord(pageIndex: number, point: PagePoint): void;
}

/** Without a `keyOf`, a position is its own key. */
const indexKey = (pageIndex: number) => String(pageIndex);

export function useTextSelection(
  engine: Engine,
  document: DocumentHandle,
  onDenied: () => void,
  keyOf: (pageIndex: number) => string = indexKey,
) {
  const [selection, setSelection] = useState<PageSelection | null>(null);
  /** No drag is under way and the latest request was answered: the selection will not change by itself. */
  const [settled, setSettled] = useState(true);
  /** Where the current drag started, and the page there then; `null` when no drag is under way. */
  const anchor = useRef<{ pageIndex: number; pageKey: string; point: PagePoint } | null>(null);
  /** Bumped per request and per reset: only the latest answer is shown. */
  const latest = useRef(0);
  const inFlight = useRef(false);
  /** The latest request has no answer yet. */
  const awaiting = useRef(false);
  /** The request to send once the one in flight answers. */
  const queued = useRef<(() => void) | null>(null);
  // Read through a ref, so a new callback never changes `input`.
  const denied = useRef(onDenied);
  const keys = useRef(keyOf);
  useEffect(() => {
    denied.current = onDenied;
    keys.current = keyOf;
  });

  useEffect(
    () => () => {
      latest.current++;
      queued.current = null;
    },
    [],
  );

  const request = useCallback(
    (pageIndex: number, pageKey: string, ask: () => Promise<TextSelection>) => {
      const id = ++latest.current;
      awaiting.current = true;
      const answered = () => {
        awaiting.current = false;
        if (!anchor.current) setSettled(true);
      };
      const send = () => {
        inFlight.current = true;
        ask()
          .then(
            ({ text, rects }) => {
              if (id !== latest.current) return;
              answered();
              setSelection(text === '' ? null : { pageIndex, pageKey, text, rects });
            },
            (error: unknown) => {
              if (id !== latest.current) return;
              answered();
              setSelection(null);
              if (errorKind(error) === TEXT_EXTRACTION_DENIED) denied.current();
            },
          )
          .finally(() => {
            inFlight.current = false;
            const next = queued.current;
            queued.current = null;
            next?.();
          });
      };
      if (inFlight.current) queued.current = send;
      else send();
    },
    [],
  );

  const reset = useCallback(() => {
    latest.current++;
    queued.current = null;
    awaiting.current = false;
    setSelection(null);
  }, []);

  const start = useCallback(
    (pageIndex: number, point: PagePoint) => {
      anchor.current = { pageIndex, pageKey: keys.current(pageIndex), point };
      setSettled(false);
      reset();
    },
    [reset],
  );
  const extend = useCallback(
    (point: PagePoint) => {
      const from = anchor.current;
      if (from) {
        request(from.pageIndex, from.pageKey, () => engine.selectText(document, from.pageIndex, from.point, point));
      }
    },
    [engine, document, request],
  );
  const finish = useCallback(() => {
    anchor.current = null;
    if (!awaiting.current) setSettled(true);
  }, []);
  const cancel = useCallback(() => {
    if (!anchor.current) return;
    anchor.current = null;
    setSettled(true);
    reset();
  }, [reset]);
  const selectWord = useCallback(
    (pageIndex: number, point: PagePoint) => {
      anchor.current = null;
      setSettled(false);
      request(pageIndex, keys.current(pageIndex), () => engine.selectWord(document, pageIndex, point));
    },
    [engine, document, request],
  );
  // One object for the life of the document, so memoized pages keep it.
  const input = useMemo<TextInput>(
    () => ({ start, extend, finish, cancel, selectWord }),
    [start, extend, finish, cancel, selectWord],
  );

  const clear = useCallback(() => {
    anchor.current = null;
    setSettled(true);
    reset();
  }, [reset]);

  return { selection, settled, input, clear };
}
