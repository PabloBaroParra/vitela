// Ctrl/⌘+D while an annotation, or content in "Edit content", is selected:
// duplicates it, from wherever the focus is in the editor (`scope`), as undo
// and redo work. Left to the
// browser (a bookmark) with nothing selected, where text is typed and behind
// one of the editor's dialogs. Holding the key makes one copy.

import { useEffect, useRef } from 'react';
import type { EditorScope } from '../document/editorScope';
import { isTyping } from '../document/historyKeys';
import { isDuplicateKey } from './editKeys';

export function useDuplicateKey(selected: boolean, onDuplicate: () => void, scope: EditorScope): void {
  // Read through a ref: a new callback never re-registers the listener.
  const duplicate = useRef(onDuplicate);
  useEffect(() => {
    duplicate.current = onDuplicate;
  });
  useEffect(() => {
    if (!selected) return;
    const listener = (event: KeyboardEvent) => {
      if (event.defaultPrevented || !isDuplicateKey(event) || !scope.ownsEvent(event.target)) return;
      if (isTyping(event.target) || scope.modalOpen()) return;
      event.preventDefault();
      if (!event.repeat) duplicate.current();
    };
    window.addEventListener('keydown', listener);
    return () => window.removeEventListener('keydown', listener);
  }, [selected, scope]);
}
