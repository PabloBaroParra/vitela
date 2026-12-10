// The two columns beside the pages, as on desktop: the page thumbnails on the
// left (the rail), the active mode's tools on the right. Each one opens and
// closes, and is as wide as the user dragged it, within bounds. Pure: the
// hook in useSideColumns.ts keeps the state and remembers it.

export type SideColumnId = 'rail' | 'tools';

export interface SideColumn {
  readonly open: boolean;
  /** In CSS px, within `COLUMN_BOUNDS`. */
  readonly width: number;
}

export type SideColumnsState = Readonly<Record<SideColumnId, SideColumn>>;

export const COLUMN_BOUNDS: Readonly<Record<SideColumnId, { readonly min: number; readonly max: number }>> = {
  rail: { min: 120, max: 320 },
  tools: { min: 248, max: 480 },
};

// Narrow enough by default that a Letter page still opens at 100% in a
// 1280 px window (816 px of page, the viewer's padding and a scrollbar).
export const DEFAULT_COLUMNS: SideColumnsState = {
  rail: { open: true, width: 128 },
  tools: { open: true, width: 264 },
};

/** How far one arrow key press moves a column's edge, in CSS px. */
export const RESIZE_STEP = 16;

export function clampWidth(id: SideColumnId, width: number): number {
  const { min, max } = COLUMN_BOUNDS[id];
  return Math.round(Math.min(max, Math.max(min, width)));
}

/** What a remembered layout (any JSON) says, every part checked; the default for anything missing or wrong. */
export function parseColumns(stored: string | null): SideColumnsState {
  if (!stored) return DEFAULT_COLUMNS;
  let value: unknown;
  try {
    value = JSON.parse(stored);
  } catch {
    return DEFAULT_COLUMNS;
  }
  const column = (id: SideColumnId): SideColumn => {
    const fallback = DEFAULT_COLUMNS[id];
    const raw = (value as Record<string, unknown> | null)?.[id] as Partial<SideColumn> | undefined;
    if (typeof raw !== 'object' || raw === null) return fallback;
    return {
      open: typeof raw.open === 'boolean' ? raw.open : fallback.open,
      width: typeof raw.width === 'number' && Number.isFinite(raw.width) ? clampWidth(id, raw.width) : fallback.width,
    };
  };
  return { rail: column('rail'), tools: column('tools') };
}

/** The width a key press on a column's resize handle asks for, or null for another key. */
export function widthForKey(id: SideColumnId, width: number, key: string): number | null {
  // The rail's handle is its right edge, the tools panel's its left: an arrow
  // moves the edge, so the tools panel grows to the left.
  const grows = id === 'rail' ? 'ArrowRight' : 'ArrowLeft';
  const shrinks = id === 'rail' ? 'ArrowLeft' : 'ArrowRight';
  switch (key) {
    case grows:
      return clampWidth(id, width + RESIZE_STEP);
    case shrinks:
      return clampWidth(id, width - RESIZE_STEP);
    case 'Home':
      return COLUMN_BOUNDS[id].min;
    case 'End':
      return COLUMN_BOUNDS[id].max;
    default:
      return null;
  }
}
