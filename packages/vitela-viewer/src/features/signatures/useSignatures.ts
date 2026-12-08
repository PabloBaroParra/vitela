// Every signature of the document, asked of the core again after each edit
// (whether edits are pending is part of the answer) and whenever the trust
// list changes. One request at a time, as `useComments` does: changes made
// while one is being answered are covered by a single request after it, and
// only the answer to the latest is shown. The list of before a change stays
// on screen until then.

import { useCallback, useEffect, useRef, useState } from 'react';
import { errorMessage } from '@vitela/core';
import type { DocumentHandle, DocumentSignatures, Engine } from '@vitela/core';

export type SignaturesState =
  | { readonly status: 'loading' }
  | { readonly status: 'ready'; readonly read: DocumentSignatures }
  | { readonly status: 'failed'; readonly message: string };

const LOADING: SignaturesState = { status: 'loading' };

interface Request {
  readonly engine: Engine;
  readonly handle: DocumentHandle;
  readonly trusted: readonly Uint8Array[];
}

/**
 * `revision` is anything that changes identity with each edit; `trusted` is
 * the trust list, `null` until it is known (nothing is asked before).
 */
export function useSignatures(
  engine: Engine,
  handle: DocumentHandle,
  revision: unknown,
  trusted: readonly Uint8Array[] | null,
) {
  const [answer, setAnswer] = useState<{ readonly to: Request; readonly state: SignaturesState } | null>(null);
  const [attempt, setAttempt] = useState(0);
  const wanted = useRef<Request | null>(null);
  const running = useRef(false);

  useEffect(() => {
    if (!trusted) return;
    wanted.current = { engine, handle, trusted };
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
  }, [engine, handle, revision, trusted, attempt]);
  useEffect(
    () => () => {
      wanted.current = null;
    },
    [],
  );

  const retry = useCallback(() => {
    setAnswer(null);
    setAttempt((count) => count + 1);
  }, []);
  const fits = answer && answer.to.engine === engine && answer.to.handle === handle;
  return { state: fits ? answer.state : LOADING, retry };
}

async function load({ engine, handle, trusted }: Request): Promise<SignaturesState> {
  try {
    return { status: 'ready', read: await engine.readSignatures(handle, trusted) };
  } catch (error) {
    return { status: 'failed', message: errorMessage(error) };
  }
}
