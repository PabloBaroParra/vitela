// One editor session over several workspaces. A workspace keeps its own
// session (the content clipboard's clip, the last drawn signature for "Use
// last signature", both in memory only) unless it is inside an
// `EditorSession`: then every workspace inside shares the one session, so a
// host with one workspace per document (apps/web's document tabs) copies in
// one document and pastes in another, as the native apps do.

import type { ReactNode } from 'react';
import { SignatureContext, useSignatureStore } from '../annotations/signatureStore';
import { ContentClipContext, useClipStore } from '../content/clipStore';

export function EditorSession({ children }: { readonly children: ReactNode }) {
  const clips = useClipStore();
  const signatures = useSignatureStore();
  return (
    <ContentClipContext.Provider value={clips}>
      <SignatureContext.Provider value={signatures}>{children}</SignatureContext.Provider>
    </ContentClipContext.Provider>
  );
}
