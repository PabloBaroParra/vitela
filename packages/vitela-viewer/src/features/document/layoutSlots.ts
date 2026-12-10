// Where the open screen puts its share of the workspace's two bars: the
// slim toolbar row above the pages (zoom, page, undo and redo, the column
// toggles) and the status bar below them (page x of y, zoom). The
// workspace owns both bars, because Open, Save and the document's status
// are its own, and hands the screen an element in each (React portals keep
// the controls in the screen's tree, with its state and handlers).

import { createContext, useContext } from 'react';

export interface LayoutSlots {
  readonly toolbar: HTMLElement | null;
  readonly status: HTMLElement | null;
}

export const LayoutSlotsContext = createContext<LayoutSlots>({ toolbar: null, status: null });

export function useLayoutSlots(): LayoutSlots {
  return useContext(LayoutSlotsContext);
}
