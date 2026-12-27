// The order's keys (`orderKey`) while there is something they are for
// (`owned`), from wherever the focus is in the editor (`scope`), as Duplicate's
// works. Taken then even when they can do nothing: in Firefox on Linux they
// are also Back and Forward. Left to the browser where text is typed and
// behind one of the editor's dialogs. Holding one makes one step.

import { useEffect, useRef } from 'react';
import type { RestackTo } from '@vitela/core';
import type { EditorScope } from '../document/editorScope';
import { isTyping } from '../document/historyKeys';
import { orderKey } from './orderKeys';

export function useOrderKeys(owned: boolean, onOrder: (to: RestackTo) => void, scope: EditorScope): void {
  // Read through a ref: a new callback never re-registers the listener.
  const order = useRef(onOrder);
  useEffect(() => {
    order.current = onOrder;
  });
  useEffect(() => {
    if (!owned) return;
    const listener = (event: KeyboardEvent) => {
      const to = event.defaultPrevented ? null : orderKey(event);
      if (!to || !scope.ownsEvent(event.target) || isTyping(event.target) || scope.modalOpen()) return;
      event.preventDefault();
      if (!event.repeat) order.current(to);
    };
    window.addEventListener('keydown', listener);
    return () => window.removeEventListener('keydown', listener);
  }, [owned, scope]);
}
