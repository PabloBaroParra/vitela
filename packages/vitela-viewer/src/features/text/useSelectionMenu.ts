// When the selected text's right-click menu is open, and where. It opens on a
// `contextmenu` over the selected lines (a right click, Ctrl+click on a Mac, a
// long press), or, with the focus on the pages, for the Menu key or Shift+F10,
// by the last selected line in view. Anywhere else the event is left to
// whoever is next (the page's own menu: `usePageMenu`). It closes for good once the selection is another or gone, or the
// pages are laid out anew (`layoutKey`: a zoom, a resize). Container logic
// only, no markup.
//
// Browsers send the keyboard's `contextmenu` with a target, a button and
// coordinates of their own choosing, so it is told by the key press before it.

import { useCallback, useRef, useState, type KeyboardEvent, type MouseEvent } from 'react';
import type { Anchor } from '../../ui/menuPlacement';
import { isTextField } from '../document/historyKeys';
import { isOn, lastShown, selectedLinesIn } from './selectedLines';
import type { PageSelection } from './useTextSelection';

interface OpenMenu {
  readonly selection: PageSelection;
  readonly layoutKey: string;
  readonly anchor: Anchor;
}

/** Whether a key press asks for the context menu of what has the focus. */
export const asksForMenu = (event: KeyboardEvent) => event.key === 'ContextMenu' || (event.key === 'F10' && event.shiftKey);

/** `selection`: the finished one; `null` without one, or while something else has the pointer. */
export function useSelectionMenu(selection: PageSelection | null, layoutKey: string) {
  const [menu, setMenu] = useState<OpenMenu | null>(null);
  const current = menu && menu.selection === selection && menu.layoutKey === layoutKey ? menu : null;
  if (menu && !current) setMenu(null);

  /** The menu's key was pressed on the pages, and its `contextmenu` has not come yet. */
  const keyed = useRef(false);
  const onKeyDown = useCallback((event: KeyboardEvent) => {
    keyed.current = event.target === event.currentTarget && asksForMenu(event);
  }, []);
  const onPointerDown = useCallback(() => {
    keyed.current = false;
  }, []);

  const onContextMenu = (event: MouseEvent<HTMLElement>) => {
    const byKey = keyed.current;
    keyed.current = false;
    if (!selection || event.defaultPrevented) return;
    const lines = selectedLinesIn(event.currentTarget);
    let anchor: Anchor | undefined;
    if (byKey) {
      anchor = lastShown(lines, event.currentTarget.getBoundingClientRect());
    } else {
      const target = event.target as Element;
      // On a page: not on the toolbar floating over it.
      const onPage = !!target.closest('[data-page]') && !isTextField(target);
      if (onPage && isOn(lines, event.clientX, event.clientY)) anchor = { left: event.clientX, top: event.clientY, width: 0, height: 0 };
    }
    if (!anchor) return;
    event.preventDefault();
    // Ours: not the menu of a page around the editor.
    event.stopPropagation();
    setMenu({ selection, layoutKey, anchor });
  };

  const close = useCallback(() => setMenu(null), []);
  return { anchor: current?.anchor ?? null, close, pages: { onKeyDown, onPointerDown, onContextMenu } };
}
