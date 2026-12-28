// Steps that go in even when the screen they were asked on goes away: a
// picture pasted just before a trip to Organize. The workspace holds them, so
// that a save still waits for them, the screen shown next runs nothing of its
// own ahead of them, and says why one was refused.

import { createContext, useCallback, useEffect, useMemo, useRef } from 'react';
import type { DocumentHandle } from '@vitela/core';

/** How steps ended: the words each was refused with, or `null` for one that went in. */
export type Refusals = readonly (string | null)[];

/** The last refusal among `refusals`; `null` when all went in. */
export const lastRefusal = (refusals: Refusals) => refusals.filter((said) => said !== null).at(-1) ?? null;

export interface OutlivingSteps {
  /** `step` settles once it has ended, with the words it was refused with (`null`: it went in). It never rejects. */
  readonly add: (handle: DocumentHandle, step: Promise<string | null>) => void;
  /** Settles once those of `handle` still running have ended, with how each did, oldest first; `null` with none running. */
  readonly pending: (handle: DocumentHandle) => Promise<Refusals> | null;
}

/** Outside a workspace nothing outlives its screen. */
export const OutlivingStepsContext = createContext<OutlivingSteps>({ add: () => {}, pending: () => null });

/** The workspace's; `waitForEdits` makes a save wait (see `useSave`) for those of `handle`, the document on screen. */
export function useOutlivingSteps(
  waitForEdits: (settled: () => Promise<unknown>) => () => void,
  handle: DocumentHandle | null,
): OutlivingSteps {
  const running = useRef(new Map<Promise<string | null>, DocumentHandle>());
  const add = useCallback((handle: DocumentHandle, step: Promise<string | null>) => {
    running.current.set(step, handle);
    void step.finally(() => running.current.delete(step));
  }, []);
  const pending = useCallback((handle: DocumentHandle) => {
    const steps = [...running.current].filter(([, of]) => of === handle).map(([step]) => step);
    return steps.length === 0 ? null : Promise.all(steps);
  }, []);
  useEffect(() => (handle === null ? undefined : waitForEdits(async () => pending(handle))), [waitForEdits, pending, handle]);
  return useMemo(() => ({ add, pending }), [add, pending]);
}
