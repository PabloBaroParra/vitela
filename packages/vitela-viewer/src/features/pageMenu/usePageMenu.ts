// When a page's right-click menu is open, for which page, and where. It opens
// on a right click on the bare page (Ctrl+click on a Mac), or, with the focus
// on the pages, for the Menu key or Shift+F10: for the page in view, in the
// middle of the pages. What has a right click of its own keeps it: `isTaken`
// says so of a point of a page, and so does whoever took the event first (the
// selected text's menu). It closes for good once the pages are laid out anew
// or are others (`layoutKey`). Container logic only, no markup.
//
// Only a press of the right button opens it: a finger's long press selects
// text and grabs annotations, and a right button pressed in the middle of a
// drag starts no press of its own.

import { useCallback, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent } from 'react';
import type { PagePoint } from '@vitela/core';
import type { Anchor } from '../../ui/menuPlacement';
import { isApplePlatform, isTextField } from '../document/historyKeys';
import { toPagePoint } from '../text/pageRects';
import { asksForMenu } from '../text/useSelectionMenu';

/** What lies over the page and has its own press: controls and annotations, what is selected in Edit content. */
const CONTROLS = 'button, [role="button"], [role="toolbar"], .content-layer *';
/** What takes a Mac's Ctrl+click for a press of its own. */
const PRESSED = '.drawing-layer, .field-placement-layer, .content-layer';

interface PageMenuInput {
  /** `null` while the pages are not on screen. */
  readonly layoutKey: string | null;
  /** CSS px per PDF point. */
  readonly scale: number;
  /** The page in view, from 0. */
  readonly current: number;
  /** Whether something with its own right click is at `point` of the page as drawn. */
  readonly isTaken: (pageIndex: number, point: PagePoint) => boolean;
}

/** The page an event is on, from 0, and its box in the viewport. */
function pageOf({ target }: { readonly target: EventTarget }) {
  const page = (target as Element).closest<HTMLElement>('[data-page]');
  return page && { index: Number(page.dataset.page) - 1, box: page.getBoundingClientRect() };
}

export function usePageMenu({ layoutKey, scale, current, isTaken }: PageMenuInput) {
  const [menu, setMenu] = useState<{ readonly layoutKey: string; readonly pageIndex: number; readonly anchor: Anchor } | null>(null);
  const open = menu && menu.layoutKey === layoutKey ? menu : null;
  if (menu && !open) setMenu(null);

  /** What the next `contextmenu` comes from: browsers do not say it themselves. */
  const from = useRef<'key' | 'right button' | 'ctrl' | null>(null);
  const onKeyDown = useCallback((event: KeyboardEvent) => {
    from.current = event.target === event.currentTarget && asksForMenu(event) ? 'key' : null;
  }, []);
  // What is there is asked at the press: before the `contextmenu` the press takes the
  // focus from an open editor, and what was typed goes in, which leaves the page unread.
  const onPointerDown = (event: PointerEvent) => {
    const by = event.button === 2 ? 'right button' : event.button === 0 && event.ctrlKey && isApplePlatform() ? 'ctrl' : null;
    const page = by && pageOf(event);
    from.current = page && !isTaken(page.index, toPagePoint(event.clientX - page.box.left, event.clientY - page.box.top, scale)) ? by : null;
  };

  const onContextMenu = (event: MouseEvent<HTMLElement>) => {
    const by = from.current;
    from.current = null;
    if (!by || layoutKey === null || event.defaultPrevented) return;
    let pageIndex = current;
    let anchor: Anchor;
    if (by === 'key') {
      const { left, top, width, height } = event.currentTarget.getBoundingClientRect();
      anchor = { left: left + width / 2, top: top + height / 2, width: 0, height: 0 };
    } else {
      const target = event.target as Element;
      const page = pageOf(event);
      if (!page || isTextField(target) || target.closest(by === 'ctrl' ? `${CONTROLS}, ${PRESSED}` : CONTROLS)) return;
      pageIndex = page.index;
      anchor = { left: event.clientX, top: event.clientY, width: 0, height: 0 };
    }
    event.preventDefault();
    // Ours: not the menu of a page around the editor.
    event.stopPropagation();
    setMenu({ layoutKey, pageIndex, anchor });
  };

  const close = useCallback(() => setMenu(null), []);
  return { open, close, pages: { onKeyDown, onPointerDown, onContextMenu } };
}
