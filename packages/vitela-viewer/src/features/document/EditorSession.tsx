// One editor session over several workspaces. A workspace keeps its own
// session (the content clipboard's clip, the last copied text format, the last drawn signature for "Use
// last signature", whether annotations are shown, all in memory only, and the
// recent annotation colours) unless it is inside an
// `EditorSession`: then every workspace inside shares the one session, so a
// host with one workspace per document (apps/web's document tabs) copies in
// one document and pastes in another, as the native apps do.

import type { ReactNode } from 'react';
import { RecentColorsContext, useRecentColorsStore } from '../annotations/recentColors';
import { SignatureContext, useSignatureStore } from '../annotations/signatureStore';
import { AnnotationVisibilityContext, useAnnotationVisibilityStore } from '../annotations/visibilityStore';
import { ContentClipContext, useClipStore } from '../content/clipStore';
import { TextFormatContext, useFormatStore } from '../content/formatStore';

export function EditorSession({ children }: { readonly children: ReactNode }) {
  const clips = useClipStore();
  const formats = useFormatStore();
  const signatures = useSignatureStore();
  const visibility = useAnnotationVisibilityStore();
  const recentColors = useRecentColorsStore();
  return (
    <ContentClipContext.Provider value={clips}>
      <TextFormatContext.Provider value={formats}>
        <SignatureContext.Provider value={signatures}>
          <AnnotationVisibilityContext.Provider value={visibility}>
            <RecentColorsContext.Provider value={recentColors}>{children}</RecentColorsContext.Provider>
          </AnnotationVisibilityContext.Provider>
        </SignatureContext.Provider>
      </TextFormatContext.Provider>
    </ContentClipContext.Provider>
  );
}
