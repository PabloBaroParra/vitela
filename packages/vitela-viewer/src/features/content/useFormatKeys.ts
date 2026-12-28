// The window's keys of the format painter: Ctrl+Alt+C and Ctrl+Alt+V
// (`formatKey`) while a text is selected, and Escape, from wherever the focus
// is in the editor, while the painter is armed. Left alone where text is
// typed, but for an editor open on the page itself, and behind one of the
// editor's dialogs. Holding one down counts once.

import { useEffect, useRef } from 'react';
import type { EditorScope } from '../document/editorScope';
import { isApplePlatform, isTyping } from '../document/historyKeys';
import { formatKey, type FormatKey } from './formatKeys';

interface FormatKeysInput {
  /** Whether there is a text for them. */
  readonly owned: boolean;
  readonly armed: boolean;
  readonly onKey: (key: FormatKey) => void;
  readonly onEscape: () => void;
  readonly scope: EditorScope;
}

/** Whether `target` is an editor open over the page's text. */
function onPage(target: EventTarget | null): boolean {
  return target instanceof Element && target.closest('.content-layer') !== null;
}

export function useFormatKeys({ owned, armed, onKey, onEscape, scope }: FormatKeysInput): void {
  // Read through a ref: a new callback never re-registers the listener.
  const now = useRef({ owned, armed, onKey, onEscape });
  useEffect(() => {
    now.current = { owned, armed, onKey, onEscape };
  });
  const listens = owned || armed;
  useEffect(() => {
    if (!listens) return;
    const listener = (event: KeyboardEvent) => {
      if (event.defaultPrevented || !scope.ownsEvent(event.target) || scope.modalOpen()) return;
      const { owned, armed, onKey, onEscape } = now.current;
      const typed = isTyping(event.target);
      if (armed && event.key === 'Escape' && !typed) {
        event.preventDefault();
        return onEscape();
      }
      const key = owned && (!typed || onPage(event.target)) ? formatKey(event, isApplePlatform()) : null;
      if (!key) return;
      event.preventDefault();
      if (!event.repeat) onKey(key);
    };
    window.addEventListener('keydown', listener);
    return () => window.removeEventListener('keydown', listener);
  }, [listens, scope]);
}
