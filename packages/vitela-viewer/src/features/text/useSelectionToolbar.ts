// When the selection's floating toolbar shows: over a finished selection
// (`settled`) that is at least partly in view, until Escape dismisses it.
// Dismissing keeps the selection, and holds for that selection only: the next
// one brings the toolbar back. Container logic only, no markup.

import { useCallback, useEffect, useMemo, useState } from 'react';
import type { EditorScope } from '../document/editorScope';
import { isTextField } from '../document/historyKeys';
import type { Rect } from '../viewer/layout';
import { toCssRects } from './pageRects';
import { inView } from './toolbarPlacement';
import type { PageSelection } from './useTextSelection';

interface SelectionToolbarInput {
  /** The finished selection; `null` without one, or while something else has the pointer. */
  readonly selection: PageSelection | null;
  /** Where each page is in the pages' content, and what of it shows: CSS px. */
  readonly slots: readonly Rect[];
  readonly view: Rect;
  /** CSS px per PDF point. */
  readonly scale: number;
  readonly scope: EditorScope;
}

export function useSelectionToolbar({ selection, slots, view, scale, scope }: SelectionToolbarInput) {
  const [dismissed, setDismissed] = useState<PageSelection | null>(null);
  const slot = selection ? slots[selection.pageIndex] : undefined;
  const lines = useMemo(
    () =>
      selection && slot
        ? toCssRects(selection.rects, scale).map((rect) => ({ ...rect, left: slot.left + rect.left, top: slot.top + rect.top }))
        : [],
    [selection, slot, scale],
  );
  const shown = selection !== dismissed && inView(lines, view);
  const dismiss = useCallback(() => setDismissed(selection), [selection]);

  // Escape with the focus elsewhere in the editor, or nowhere: last in line,
  // after whatever else takes it (a menu, a drawer, a panel). On the pages
  // the viewer asks for it itself, ahead of dropping the selection.
  useEffect(() => {
    if (!shown) return;
    const listener = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      if (!scope.ownsEvent(event.target) || isTextField(event.target) || scope.modalOpen()) return;
      event.preventDefault();
      dismiss();
    };
    window.addEventListener('keydown', listener);
    return () => window.removeEventListener('keydown', listener);
  }, [shown, dismiss, scope]);

  return { shown, lines, dismiss };
}
