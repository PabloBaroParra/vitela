// The search keys while the viewer is on screen (which ones: `findKey`). They
// are the browser's own find keys too, so they are taken only with the focus
// really inside the editor, whose pages are pictures the browser cannot
// search, and not behind one of its dialogs. In the search field a second
// Ctrl+F is the browser's: that opens its own find, for the page's other text.
// Unlike the undo and zoom keys they are taken from a text field as well.

import { useEffect, useRef, type RefObject } from 'react';
import type { WorkspaceScope } from '../document/editorScope';
import { isApplePlatform } from '../document/historyKeys';
import { findKey, type FindKey } from './findKeys';

/** `onKey`: `null` where the document cannot be searched, which leaves every key to the browser. */
export function useFindKeys(
  field: RefObject<HTMLInputElement | null>,
  onKey: ((key: FindKey) => void) | null,
  scope: WorkspaceScope,
): void {
  // Read through a ref: a new callback never re-registers the listener.
  const act = useRef(onKey);
  useEffect(() => {
    act.current = onKey;
  });
  useEffect(() => {
    const apple = isApplePlatform();
    const listener = (event: KeyboardEvent) => {
      if (event.defaultPrevented || !act.current) return;
      const key = findKey(event, apple);
      if (!key || !scope.holdsFocus(event.target) || scope.modalOpen()) return;
      // Holding Ctrl+F is one press: its repeats are not the second one.
      const held = key === 'find' && event.repeat;
      if (key === 'find' && !held && event.target === field.current) return;
      event.preventDefault();
      if (!held) act.current(key);
    };
    // Captured: the editors over the page's text keep their keys from the window.
    window.addEventListener('keydown', listener, true);
    return () => window.removeEventListener('keydown', listener, true);
  }, [field, scope]);
}
