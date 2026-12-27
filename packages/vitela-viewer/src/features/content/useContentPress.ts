// What an action on the selected content (Duplicate, the order) needs to know
// of the pointer: whether it is held on the pages' content (the selected
// items, one of their handles or a marquee may be being dragged), and, for one
// that says when it is `running`, whether a button's click began too soon,
// while what was asked for before was still on its way (the second press of a
// quick double click). Read when asked, never rendered; listened to only while
// `active`.

import { useEffect, useMemo, useRef } from 'react';

export interface ContentPress {
  /** Whether a press begun on the pages' content is still down. One on a button, a toolbar or a scrollbar is not. */
  readonly onContent: () => boolean;
  /** Whether the click now running began while the action was `running`. */
  readonly tooSoon: () => boolean;
}

/** Whether a press at `event` is the pages' own, as `ContentLayer` and the handles take it. */
function startsOnContent({ target, button, isPrimary }: PointerEvent): boolean {
  if (button !== 0 || !isPrimary || !(target instanceof Element)) return false;
  return target.closest('.content-layer') !== null && target.closest('.item-toolbar') === null;
}

/** For an action whose click is never too soon. */
const NEVER = () => false;

export function useContentPress(active: boolean, running: () => boolean = NEVER): ContentPress {
  /** The pointer held on the content, or `null`. */
  const held = useRef<number | null>(null);
  const early = useRef(false);
  useEffect(() => {
    if (!active) return;
    const onDown = (event: PointerEvent) => {
      early.current = running();
      if (startsOnContent(event)) held.current = event.pointerId;
    };
    const onEnd = (event: PointerEvent) => {
      // A release outside the window is seen by the next move, with nothing pressed.
      const ended = event.type !== 'pointermove' || event.buttons === 0;
      if (ended && event.pointerId === held.current) held.current = null;
    };
    // Once a click is over, or a key is used, the press before it says nothing of the next click.
    const settle = () => {
      early.current = false;
    };
    const ENDS = ['pointermove', 'pointerup', 'pointercancel'] as const;
    // Captured: what is dragged keeps its events from bubbling.
    window.addEventListener('pointerdown', onDown, true);
    for (const type of ENDS) window.addEventListener(type, onEnd, true);
    window.addEventListener('keydown', settle, true);
    window.addEventListener('click', settle);
    return () => {
      held.current = null;
      early.current = false;
      window.removeEventListener('pointerdown', onDown, true);
      for (const type of ENDS) window.removeEventListener(type, onEnd, true);
      window.removeEventListener('keydown', settle, true);
      window.removeEventListener('click', settle);
    };
  }, [active, running]);
  return useMemo(() => ({ onContent: () => held.current !== null, tooSoon: () => early.current }), []);
}
