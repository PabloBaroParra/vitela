// One editor session over several workspaces. A workspace keeps its own
// session (the content clipboard's clip, the last drawn signature for "Use
// last signature", whether annotations are shown, all in memory only) unless it is inside an
// `EditorSession`: then every workspace inside shares the one session, so a
// host with one workspace per document (apps/web's document tabs) copies in
// one document and pastes in another, as the native apps do.

import type { ReactNode } from 'react';
import { SignatureContext, useSignatureStore } from '../annotations/signatureStore';
import { AnnotationVisibilityContext, useAnnotationVisibilityStore } from '../annotations/visibilityStore';
import { ContentClipContext, useClipStore } from '../content/clipStore';

export function EditorSession({ children }: { readonly children: ReactNode }) {
  const clips = useClipStore();
  const signatures = useSignatureStore();
  const visibility = useAnnotationVisibilityStore();
  return (
    <ContentClipContext.Provider value={clips}>
      <SignatureContext.Provider value={signatures}>
        <AnnotationVisibilityContext.Provider value={visibility}>{children}</AnnotationVisibilityContext.Provider>
      </SignatureContext.Provider>
    </ContentClipContext.Provider>
  );
}
