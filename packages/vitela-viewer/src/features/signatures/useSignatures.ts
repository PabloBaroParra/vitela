// Every signature of the document, asked of the core when the panel opens,
// when the document on screen changes (a new handle: opening, reopening)
// and when the trust list changes — not on each edit: signatures are
// checked against the file as opened, so an edit changes no verdict (the
// panel says edits are pending from the session, not from this answer).
//
// One request at a time, as `useComments` does: changes made while one is
// being answered are covered by a single request after it, and only the
// answer to the latest is shown. The list of before a change stays on
// screen until then.

import { useCallback, useEffect, useRef, useState } from 'react';
import { errorMessage } from '@vitela/core';
import type { DocumentHandle, DocumentSignatures, Engine } from '@vitela/core';

export type SignaturesState =
  | { readonly status: 'loading' }
  | { readonly status: 'ready'; readonly read: DocumentSignatures }
  | { readonly status: 'failed'; readonly message: string };

const LOADING: SignaturesState = { status: 'loading' };
const NOTHING_TRUSTED: readonly Uint8Array[] = [];

interface Request {
  readonly engine: Engine;
  readonly handle: DocumentHandle;
  /** The certificates the signers were checked against. */
  readonly against: readonly Uint8Array[];
  readonly attempt: number;
}

/**
 * `trusted` is the trust list, or `null` while it is not known yet: the
 * signatures are then checked against none, so they show at once, and
 * `identityKnown` stays false until they are checked against the list.
 */
export function useSignatures(engine: Engine, handle: DocumentHandle, trusted: readonly Uint8Array[] | null) {
  const [answer, setAnswer] = useState<{ readonly to: Request; readonly state: SignaturesState } | null>(null);
  const [attempt, setAttempt] = useState(0);
  const asked = useRef<Request | null>(null);
  const wanted = useRef<Request | null>(null);
  const running = useRef(false);

  useEffect(() => {
    const against = trusted ?? NOTHING_TRUSTED;
    const last = asked.current;
    // An empty list once known checks nothing a "not known yet" check did not.
    if (last && last.engine === engine && last.handle === handle && last.attempt === attempt && sameList(last.against, against)) {
      return;
    }
    asked.current = wanted.current = { engine, handle, against, attempt };
    if (running.current) return;
    running.current = true;
    void (async () => {
      let request: Request | null;
      while ((request = wanted.current)) {
        const state = await load(request);
        if (wanted.current !== request) continue;
        setAnswer({ to: request, state });
        break;
      }
      running.current = false;
    })();
  }, [engine, handle, trusted, attempt]);
  useEffect(
    () => () => {
      wanted.current = null;
      asked.current = null;
    },
    [],
  );

  const retry = useCallback(() => {
    setAnswer(null);
    setAttempt((count) => count + 1);
  }, []);
  const fits = answer !== null && answer.to.engine === engine && answer.to.handle === handle;
  return {
    state: fits ? answer.state : LOADING,
    identityKnown: fits && trusted !== null && sameList(answer.to.against, trusted),
    retry,
  };
}

function sameList(a: readonly Uint8Array[], b: readonly Uint8Array[]): boolean {
  return a === b || (a.length === 0 && b.length === 0);
}

async function load({ engine, handle, against }: Request): Promise<SignaturesState> {
  try {
    return { status: 'ready', read: await engine.readSignatures(handle, against) };
  } catch (error) {
    return { status: 'failed', message: errorMessage(error) };
  }
}
