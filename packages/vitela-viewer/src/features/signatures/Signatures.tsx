// Container: the signatures panel with its two sources — the document's
// signatures (checked by the core) and the trust list (kept where the host
// said, `SignatureTrustProvider`). Mounted only while the panel is shown,
// so nothing is verified for a reader who never opens it. A change to the
// trust list checks the signatures again.

import { useCallback } from 'react';
import type { DocumentHandle, Engine } from '@vitela/core';
import { SignaturesPanel, type TrustListView } from './SignaturesPanel';
import { useTrustStorage } from './trustStore';
import { useSignatures } from './useSignatures';
import { useTrustList } from './useTrustList';

interface SignaturesProps {
  readonly id: string;
  readonly engine: Engine;
  readonly handle: DocumentHandle;
  /** Anything that changes identity with each edit. */
  readonly revision: unknown;
  readonly onGo: (pageIndex: number) => void;
  readonly onClose: () => void;
}

export function Signatures({ id, engine, handle, revision, onGo, onClose }: SignaturesProps) {
  const trustList = useTrustList(engine, useTrustStorage());
  // A trust list still loading, or that cannot be read, checks the
  // signatures against none; a list that loads checks them again.
  const signatures = useSignatures(engine, handle, revision, trustList.trusted);
  const { importFiles } = trustList;
  const onImport = useCallback(
    (files: readonly File[]) => {
      void (async () => {
        const picked = await Promise.all(
          files.map(async (file) => ({ name: file.name, bytes: new Uint8Array(await file.arrayBuffer()) })),
        );
        await importFiles(picked);
      })();
    },
    [importFiles],
  );
  const trust: TrustListView = {
    state: trustList.state,
    rejected: trustList.rejected,
    failure: trustList.failure,
    busy: trustList.busy,
    onImport,
    onRemove: (certificate) => void trustList.remove(certificate),
    onTrust: (der) => void trustList.trust(der),
    onRetry: () => void trustList.retry(),
  };
  return (
    <SignaturesPanel id={id} state={signatures.state} trust={trust} onGo={onGo} onRetry={signatures.retry} onClose={onClose} />
  );
}
