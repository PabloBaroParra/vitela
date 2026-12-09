// Container: the signatures panel with its two sources — the document's
// signatures (checked by the core) and the trust list (one per engine and
// storage, shared with every other panel; kept where the host said,
// `SignatureTrustProvider`). Mounted only while the panel is shown, so
// nothing is verified for a reader who never opens it. A change to the
// trust list, from any panel or window, checks the signatures again.

import type { DocumentHandle, Engine } from '@vitela/core';
import { SignaturesPanel, type TrustListView } from './SignaturesPanel';
import { useTrustStorage } from './trustStore';
import { useSignatures } from './useSignatures';
import { useTrustList } from './useTrustList';

interface SignaturesProps {
  readonly id: string;
  readonly engine: Engine;
  readonly handle: DocumentHandle;
  /** The session has edits since the document was opened (it can undo). */
  readonly pendingEdits: boolean;
  readonly onGo: (pageIndex: number) => void;
  readonly onClose: () => void;
}

export function Signatures({ id, engine, handle, pendingEdits, onGo, onClose }: SignaturesProps) {
  const trustList = useTrustList(engine, useTrustStorage());
  // Listed at once, checked against no one while the trust list loads; the
  // signers' identities show once checked against the list. When it cannot
  // be read, the panel says the signers could not be checked, not that
  // they are untrusted.
  const signatures = useSignatures(engine, handle, trustList.trusted);
  const trust: TrustListView = {
    state: trustList.state,
    feedback: trustList.feedback,
    busy: trustList.busy,
    onImport: (files) => void trustList.importFiles(files),
    onRemove: (certificate) => void trustList.remove(certificate),
    onTrust: (der) => void trustList.trust(der),
    onRetry: () => void trustList.retry(),
  };
  return (
    <SignaturesPanel
      id={id}
      state={signatures.state}
      identityKnown={signatures.identityKnown}
      pendingEdits={pendingEdits}
      trust={trust}
      onGo={onGo}
      onRetry={signatures.retry}
      onClose={onClose}
    />
  );
}
