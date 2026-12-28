// The side columns' state (see sideColumns.ts), remembered where the host
// says (`LayoutStorageContext`: apps/web gives it the origin's localStorage;
// an embedding page gives none, and the layout lasts as long as the editor).
//
// On a narrow editor (≤ 860 px wide) the columns are drawers over the pages
// instead: closed until asked for, and what is remembered is the wide
// layout only, so a phone never opens with a drawer over the page.

import { createContext, useCallback, useContext, useState, useSyncExternalStore } from 'react';
import { DEFAULT_COLUMNS, clampWidth, parseColumns, type SideColumnId, type SideColumnsState } from './sideColumns';

/** Where the editor keeps its layout, and the recent annotation colours, between visits: a `localStorage`-like store, or none. */
export interface LayoutStorage {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export const LayoutStorageContext = createContext<LayoutStorage | null>(null);

export const LAYOUT_KEY = 'vitela.layout.v1';

/** Below this the columns are drawers over the pages. */
export const NARROW_QUERY = '(max-width: 860px)';
/** Below this the tools panel is a sheet from the bottom. */
export const SHEET_QUERY = '(max-width: 600px)';

function read(storage: LayoutStorage | null): SideColumnsState {
  try {
    return parseColumns(storage?.getItem(LAYOUT_KEY) ?? null);
  } catch {
    // Storage the browser refuses (private mode, a sandboxed frame).
    return DEFAULT_COLUMNS;
  }
}

function write(storage: LayoutStorage | null, state: SideColumnsState): void {
  try {
    storage?.setItem(LAYOUT_KEY, JSON.stringify(state));
  } catch {
    // Not remembered: the layout still holds for this visit.
  }
}

/** Whether `query` matches now, following it as it changes; false where there is no `matchMedia`. */
export function useMediaQuery(query: string): boolean {
  return useSyncExternalStore(
    useCallback(
      (onChange: () => void) => {
        if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return () => {};
        const list = window.matchMedia(query);
        list.addEventListener('change', onChange);
        return () => list.removeEventListener('change', onChange);
      },
      [query],
    ),
    () => typeof window !== 'undefined' && typeof window.matchMedia === 'function' && window.matchMedia(query).matches,
    () => false,
  );
}

export interface SideColumns {
  /** The columns are drawers over the pages. */
  readonly narrow: boolean;
  /** The tools drawer is a bottom sheet. */
  readonly sheet: boolean;
  /** Each column as shown now: on a narrow editor, open only while its drawer is. */
  readonly columns: SideColumnsState;
  toggle(id: SideColumnId): void;
  close(id: SideColumnId): void;
  resize(id: SideColumnId, width: number): void;
}

export function useSideColumns(): SideColumns {
  const storage = useContext(LayoutStorageContext);
  const narrow = useMediaQuery(NARROW_QUERY);
  const sheet = useMediaQuery(SHEET_QUERY);
  const [wide, setWide] = useState(() => read(storage));
  const [drawer, setDrawer] = useState<SideColumnId | null>(null);

  const update = useCallback(
    (change: (state: SideColumnsState) => SideColumnsState) =>
      setWide((state) => {
        const next = change(state);
        write(storage, next);
        return next;
      }),
    [storage],
  );
  const toggle = useCallback(
    (id: SideColumnId) => {
      // One drawer at a time: each covers the pages.
      if (narrow) setDrawer((open) => (open === id ? null : id));
      else update((state) => ({ ...state, [id]: { ...state[id], open: !state[id].open } }));
    },
    [narrow, update],
  );
  const close = useCallback(
    (id: SideColumnId) => {
      if (narrow) setDrawer((open) => (open === id ? null : open));
      else update((state) => ({ ...state, [id]: { ...state[id], open: false } }));
    },
    [narrow, update],
  );
  const resize = useCallback(
    (id: SideColumnId, width: number) => update((state) => ({ ...state, [id]: { ...state[id], width: clampWidth(id, width) } })),
    [update],
  );

  const columns: SideColumnsState = narrow
    ? { rail: { ...wide.rail, open: drawer === 'rail' }, tools: { ...wide.tools, open: drawer === 'tools' } }
    : wide;
  return { narrow, sheet, columns, toggle, close, resize };
}
