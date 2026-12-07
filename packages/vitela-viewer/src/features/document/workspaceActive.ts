// Whether the workspace is the one on screen. A host app with several open
// documents (apps/web's document tabs) keeps one workspace per document and
// shows one at a time: the hidden ones keep their state (history, scroll,
// zoom, screen, panels) but draw nothing. Their screens read this to drop
// their page bitmaps while hidden and draw them again on return.

import { createContext } from 'react';

/** True unless a host hid the workspace. */
export const WorkspaceActiveContext = createContext(true);
