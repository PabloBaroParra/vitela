// The zoom keys while the viewer is on screen (which ones: `zoomKey`). They
// are the browser's own zoom keys too, which people use to read the whole
// page bigger, so they are taken only with the focus really inside the editor
// — also where the page is all editor, unlike undo's — and never where text
// is typed or behind one of its dialogs. Anywhere else the browser keeps them.

import { useEffect, useRef } from 'react';
import type { WorkspaceScope } from '../document/editorScope';
import { isApplePlatform, isTyping } from '../document/historyKeys';
import { zoomKey, type ZoomKey } from './zoomKeys';

export function useZoomKeys(onZoom: (key: ZoomKey) => void, scope: WorkspaceScope): void {
  // Read through a ref: a new callback never re-registers the listener.
  const zoom = useRef(onZoom);
  useEffect(() => {
    zoom.current = onZoom;
  });
  useEffect(() => {
    const apple = isApplePlatform();
    const listener = (event: KeyboardEvent) => {
      if (event.defaultPrevented) return;
      const key = zoomKey(event, apple);
      if (!key || !scope.holdsFocus(event.target) || isTyping(event.target) || scope.modalOpen()) return;
      // Also at a limit, where nothing changes: the browser must not zoom instead.
      event.preventDefault();
      zoom.current(key);
    };
    window.addEventListener('keydown', listener);
    return () => window.removeEventListener('keydown', listener);
  }, [scope]);
}
