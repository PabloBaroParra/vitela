// Where the content clipboard's clip lives (B26 T-262): on the session, not
// on the open document's view, as the native shells keep it (Android's
// `ViewerSession`, GTK's `ViewerState`): it outlives the page and the
// document it was copied from, so a clip copied in one PDF pastes into the
// next one opened. The workspace holds it above its viewers; a viewer
// mounted without one keeps its own.
//
// It also tells whether a picture found on the system clipboard is newer
// than the clip, for a paste to take the latest. No browser says when its
// clipboard changed, but a picture has to be newer once the clip's own text
// was put there (it took the place of any older one), and may be once the
// window was left since the copy; otherwise it was there before.

import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react';
import type { ContentClip } from '@vitela/core';

export interface ClipStore {
  /** The last clip copied or cut; `null` before the first. */
  readonly clip: ContentClip | null;
  readonly keep: (clip: ContentClip) => void;
  /** The text of `clip` is on the system clipboard. */
  readonly textWritten: (clip: ContentClip) => void;
  /** Whether a picture on the system clipboard now is taken to be newer than the clip. */
  readonly pictureIsNewer: () => boolean;
}

/** The session's clip store, provided by the workspace. */
export const ContentClipContext = createContext<ClipStore | null>(null);

/** A clip store of the caller's own. */
export function useClipStore(): ClipStore {
  const [clip, setClip] = useState<ContentClip | null>(null);
  const latest = useRef<{ clip: ContentClip | null; outdated: boolean }>({ clip: null, outdated: false });
  const keep = useCallback((kept: ContentClip) => {
    latest.current = { clip: kept, outdated: false };
    setClip(kept);
  }, []);
  const textWritten = useCallback((written: ContentClip) => {
    if (latest.current.clip === written) latest.current.outdated = true;
  }, []);
  const pictureIsNewer = useCallback(() => latest.current.outdated, []);
  useEffect(() => {
    const onLeave = () => {
      latest.current.outdated = true;
    };
    window.addEventListener('blur', onLeave);
    return () => window.removeEventListener('blur', onLeave);
  }, []);
  return useMemo(() => ({ clip, keep, textWritten, pictureIsNewer }), [clip, keep, textWritten, pictureIsNewer]);
}

/** The session's clip store, or one of the viewer's own outside a workspace. */
export function useSessionClip(): ClipStore {
  const shared = useContext(ContentClipContext);
  const own = useClipStore();
  return shared ?? own;
}
