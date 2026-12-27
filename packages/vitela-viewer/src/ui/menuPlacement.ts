// Where a right-click menu goes: under and to the right of what it was opened
// on (a point for the pointer, a line of text for the keyboard), flipped to
// the other side where it has no room, always inside the viewport. In
// viewport coordinates (CSS px). Pure, so it is tested without a browser.

/** A box in the viewport; a point is one with no size. */
export interface Anchor {
  readonly left: number;
  readonly top: number;
  readonly width: number;
  readonly height: number;
}

/** Kept free between the menu and the edges of the viewport. */
export const MENU_MARGIN = 8;

/**
 * Along one axis: `after` if the menu fits there, else `before`, moved as
 * little as keeps it inside. One that fits nowhere starts at the near edge.
 */
function along(after: number, before: number, length: number, start: number, room: number): number {
  const end = start + room - MENU_MARGIN;
  const at = after + length <= end ? after : before;
  return Math.max(start + MENU_MARGIN, Math.min(at, end - length));
}

/** The top left corner of a menu of `size` opened on `anchor`. */
export function placeMenu(anchor: Anchor, size: Pick<Anchor, 'width' | 'height'>, viewport: Anchor): { readonly x: number; readonly y: number } {
  return {
    x: along(anchor.left, anchor.left - size.width, size.width, viewport.left, viewport.width),
    y: along(anchor.top + anchor.height, anchor.top - size.height, size.height, viewport.top, viewport.height),
  };
}

/** What shows of the page: less than the window under a pinch zoom or an on-screen keyboard. */
export function visibleViewport(): Anchor {
  const visual = window.visualViewport;
  if (visual) return { left: visual.offsetLeft, top: visual.offsetTop, width: visual.width, height: visual.height };
  const { clientWidth: width, clientHeight: height } = document.documentElement;
  return { left: 0, top: 0, width, height };
}
