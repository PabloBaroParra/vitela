// A right-click menu, or one whose button sits where a list would be clipped
// (the zoom's): a `MenuList` at a box of the viewport, open for as
// long as it is mounted, its first item focused. Generic: what is in it, and
// when it opens, are the caller's.
//
// It is a popover, so it sits in the browser's top layer: whatever clips,
// scrolls or transforms an ancestor (the page the editor is embedded in, say)
// neither cuts nor moves it, while it stays inside the editor's root for its
// styles and keys. A browser without popovers gets a fixed box, which an
// ancestor can place from its own corner: where it landed is measured and
// made up for.
//
// Escape, Tab, choosing an item, a press outside, a scroll of what it was
// opened over, a resize and leaving the window close it. The focus goes back
// (`onReturnFocus`) unless it already went somewhere else, or the window was
// left from inside a frame; for an item or a Tab, before the action runs or
// the browser moves on.

import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react';
import { MenuList, type MenuTool } from './MenuList';
import { MENU_MARGIN, placeMenu, visibleViewport, type Anchor } from './menuPlacement';

interface ContextMenuProps {
  readonly label: string;
  readonly tools: readonly MenuTool[];
  /** What it was opened on, in the viewport. */
  readonly anchor: Anchor;
  /** The element it was opened over: a scroll of it, or of anything around it, closes the menu. */
  readonly over: RefObject<Element | null>;
  readonly onReturnFocus: () => void;
  readonly onClose: () => void;
}

export function ContextMenu({ label, tools, anchor, over, onReturnFocus, onClose }: ContextMenuProps) {
  const root = useRef<HTMLDivElement>(null);
  const [active, setActive] = useState(0);
  const [size, setSize] = useState({ width: 0, height: 0 });

  const close = () => {
    onReturnFocus();
    onClose();
  };
  // Read through a ref: the listeners below are set up once.
  const latest = useRef({ close, onClose, onReturnFocus });
  useLayoutEffect(() => {
    latest.current = { close, onClose, onReturnFocus };
  });

  // Before the list's focus effect: a popover not shown yet takes no focus.
  useLayoutEffect(() => {
    const menu = root.current!;
    if (typeof menu.showPopover !== 'function') {
      // A browser without popovers: a plain box over the page.
      menu.style.position = 'fixed';
    } else if (!menu.matches(':popover-open')) {
      menu.popover = 'manual';
      menu.showPopover();
    }
    return () => {
      if (!menu.contains(document.activeElement)) return;
      // Taken away with the focus in it (the selection went, say). Once it is really gone, and nothing took the focus since.
      queueMicrotask(() => {
        if (!menu.isConnected && (document.activeElement ?? document.body) === document.body) latest.current.onReturnFocus();
      });
    };
  }, []);

  const viewport = visibleViewport();
  const { x, y } = placeMenu(anchor, size, viewport);

  // After every commit, before paint: its labels decide its size.
  useLayoutEffect(() => {
    const menu = root.current!;
    const { offsetWidth: width, offsetHeight: height } = menu;
    if (typeof menu.showPopover !== 'function') {
      // An ancestor with a `transform` or, in some browsers, a `container` (the viewer's own) places a fixed box.
      menu.style.transform = '';
      const landed = menu.getBoundingClientRect();
      const scale = landed.width / width || 1;
      menu.style.transform = `translate(${(x - landed.left) / scale}px, ${(y - landed.top) / scale}px)`;
    }
    setSize((prior) => (prior.width === width && prior.height === height ? prior : { width, height }));
  });

  useEffect(() => {
    const closeNow = () => latest.current.close();
    // An event sent to the window itself has no node to look in: it is the document's.
    const nodeOf = ({ target }: Event) => (target instanceof Node ? target : document);
    const pressed = (event: Event) => {
      if (!root.current?.contains(nodeOf(event))) closeNow();
    };
    const scrolled = (event: Event) => {
      if (over.current && nodeOf(event).contains(over.current)) closeNow();
    };
    const left = () => {
      // Inside a frame, giving the focus back would take it from the page around it.
      if (window.parent === window && root.current?.contains(document.activeElement)) closeNow();
      else {
        if (root.current?.contains(document.activeElement)) (document.activeElement as HTMLElement).blur();
        latest.current.onClose();
      }
    };
    // Captured on the window: seen also when something inside stops them, and scrolls do not bubble.
    window.addEventListener('pointerdown', pressed, true);
    window.addEventListener('scroll', scrolled, true);
    window.addEventListener('resize', closeNow);
    window.addEventListener('blur', left);
    return () => {
      window.removeEventListener('pointerdown', pressed, true);
      window.removeEventListener('scroll', scrolled, true);
      window.removeEventListener('resize', closeNow);
      window.removeEventListener('blur', left);
    };
  }, [over]);

  return (
    <div
      ref={root}
      className="context-menu"
      style={{ left: x, top: y, maxWidth: viewport.width - 2 * MENU_MARGIN, maxHeight: viewport.height - 2 * MENU_MARGIN }}
      // Neither the browser's menu nor the page's over this one (a second press of the Menu key).
      onContextMenu={(event) => {
        event.preventDefault();
        event.stopPropagation();
      }}
      // The focus went elsewhere by itself: it stays there.
      onBlur={(event) => {
        if (event.relatedTarget && !event.currentTarget.contains(event.relatedTarget)) onClose();
      }}
    >
      <MenuList label={label} tools={tools} active={active} onActive={setActive} onClose={close} onLeave={close} />
    </div>
  );
}
