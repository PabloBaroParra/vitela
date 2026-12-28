// Ctrl/⌘+S saves the open document, Ctrl/⌘+Shift+S saves it as another file
// and Ctrl/⌘+O shows the "Open PDF" picker, as on desktop, while the key is
// the editor's (`scope`, as Print's key: focus in it, or the whole window for
// a page that is all editor). A browser saves or opens the page itself on
// those keys otherwise, so they are taken even when there is nothing to do (no
// document to save), except Save as where the editor does not offer it (a host
// that takes the bytes). Left alone while one of the editor's modal dialogs is
// open and when a handler already took the key.

import { useEffect, useRef } from 'react';
import type { EditorScope } from './editorScope';
import { isApplePlatform } from './historyKeys';

/** Which of the workspace's keys `event` is, if any. */
export function workspaceKey(
  event: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'>,
  apple: boolean,
): 'save' | 'saveAs' | 'open' | null {
  const command = apple ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (!command || event.altKey) return null;
  const key = event.key.toLowerCase();
  if (event.shiftKey) return key === 's' ? 'saveAs' : null;
  return key === 's' ? 'save' : key === 'o' ? 'open' : null;
}

export interface WorkspaceKeyActions {
  /** Saves; null while there is nothing to save. */
  readonly save: (() => void) | null;
  /** Saves as another file; null while there is nothing to save, undefined where it is not offered. */
  readonly saveAs?: (() => void) | null;
  /** Shows the picker; null while it is not offered. */
  readonly open: (() => void) | null;
}

export function useWorkspaceKeys(actions: WorkspaceKeyActions, scope: EditorScope, active: boolean): void {
  const latest = useRef(actions);
  useEffect(() => {
    latest.current = actions;
  });
  useEffect(() => {
    if (!active) return;
    const apple = isApplePlatform();
    const listener = (event: KeyboardEvent) => {
      if (event.defaultPrevented) return;
      const which = workspaceKey(event, apple);
      if (!which || !scope.ownsEvent(event.target) || scope.modalOpen()) return;
      if (latest.current[which] === undefined) return;
      event.preventDefault();
      latest.current[which]?.();
    };
    window.addEventListener('keydown', listener);
    return () => window.removeEventListener('keydown', listener);
  }, [scope, active]);
}
