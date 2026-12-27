// Whether the pages show their annotations: a view toggle that takes every
// annotation off the pages, for reading a marked-up document without its
// markup (as apps/linux-gtk/src/app/annotation_visibility.rs). View only:
// it reaches no document, history or unsaved mark, and it is not remembered
// between visits.
//
// It lives on the session, like the last drawn signature
// (`signatureStore`): the viewer remounts on a trip to Organize, and the
// native apps keep one setting per window, whatever tab is on screen. The
// workspace holds it above its viewers; a viewer mounted without one keeps
// its own.

import { createContext, useContext, useMemo, useState } from 'react';

export interface AnnotationVisibility {
  readonly shown: boolean;
  readonly setShown: (shown: boolean) => void;
}

/** The session's setting, provided by the workspace. */
export const AnnotationVisibilityContext = createContext<AnnotationVisibility | null>(null);

/** A setting of the caller's own; annotations start shown. */
export function useAnnotationVisibilityStore(): AnnotationVisibility {
  const [shown, setShown] = useState(true);
  return useMemo(() => ({ shown, setShown }), [shown]);
}

/** The session's setting, or one of the viewer's own outside a workspace. */
export function useAnnotationVisibility(): AnnotationVisibility {
  const shared = useContext(AnnotationVisibilityContext);
  const own = useAnnotationVisibilityStore();
  return shared ?? own;
}
