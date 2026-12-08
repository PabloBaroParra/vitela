// The trust list as one signatures panel shows and changes it: the shared
// list (`trustListFor`), and what became of this panel's own last change.

import { useCallback, useState, useSyncExternalStore } from 'react';
import type { Engine } from '@vitela/core';
import { NO_FEEDBACK, trustListFor, type PickedFile, type TrustFeedback } from './trustList';
import type { TrustedCertificateStorage } from './trustStore';

export function useTrustList(engine: Engine, storage: TrustedCertificateStorage) {
  const list = trustListFor(engine, storage);
  const { state, busy, trusted } = useSyncExternalStore(list.subscribe, list.getSnapshot);
  const [feedback, setFeedback] = useState<TrustFeedback>(NO_FEEDBACK);
  // A change refused because another runs leaves the last feedback shown.
  const report = useCallback(async (change: Promise<TrustFeedback | null>) => {
    const outcome = await change;
    if (outcome) setFeedback(outcome);
  }, []);
  const importFiles = useCallback((files: readonly PickedFile[]) => report(list.importFiles(files)), [list, report]);
  const trust = useCallback((der: Uint8Array) => report(list.trust(der)), [list, report]);
  const remove = useCallback((id: string) => report(list.remove(id)), [list, report]);
  return { state, busy, trusted, feedback, importFiles, trust, remove, retry: list.reload };
}
