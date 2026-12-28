// The colours last chosen for an annotation that are not in the palette, as
// the Linux shell's recent colours: newest first, each once, six at most.
//
// They live on the session, like the last drawn signature
// (`signatureStore`): every tool and every document tab shares them. The
// workspace holds them above its viewers; a viewer mounted without one keeps
// its own. Between visits they are kept where the host keeps the editor's
// layout (`LayoutStorageContext`; an embedding page gives none). Storage that
// is refused or full forgets them with the page, and what it holds that is no
// colour is left out.

import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react';
import type { Rgb } from '@vitela/core';
import { LayoutStorageContext, type LayoutStorage } from '../viewer/useSideColumns';
import { PALETTE } from './drawing';
import { hexOf, rgbOf, sameColor } from './geometry';

export const RECENT_COLORS_KEY = 'vitela.recentColours.v1';
const MAX_RECENT = 6;

/** `recent` once `color` has been chosen; one of the palette is always offered, and changes nothing. */
export function withRecent(recent: readonly Rgb[], color: Rgb): readonly Rgb[] {
  if (PALETTE.some((swatch) => sameColor(swatch.color, color))) return recent;
  return [color, ...recent.filter((known) => !sameColor(known, color))].slice(0, MAX_RECENT);
}

/** The colours kept as `text`, a list of `#rrggbb`. */
export function parseRecent(text: string | null): readonly Rgb[] {
  let kept: unknown;
  try {
    kept = JSON.parse(text ?? '[]');
  } catch {
    return [];
  }
  if (!Array.isArray(kept)) return [];
  const colors = kept.map((hex: unknown) => (typeof hex === 'string' ? rgbOf(hex) : null)).filter((color) => color !== null);
  return colors.reduceRight<readonly Rgb[]>(withRecent, []);
}

/** What is kept; `null` too where the browser refuses to say. */
function read(storage: LayoutStorage | null): string | null {
  try {
    return storage?.getItem(RECENT_COLORS_KEY) ?? null;
  } catch {
    return null;
  }
}

export interface RecentColors {
  /** Newest first. */
  readonly colors: readonly Rgb[];
  readonly remember: (color: Rgb) => void;
}

/** The session's recent colours, provided by the workspace. */
export const RecentColorsContext = createContext<RecentColors | null>(null);

/** Recent colours of the caller's own. */
export function useRecentColorsStore(): RecentColors {
  const storage = useContext(LayoutStorageContext);
  /** `text`: what storage held when `colors` was last read from it or kept in it. */
  const [first] = useState(() => {
    const text = read(storage);
    return { text, colors: parseRecent(text) };
  });
  const held = useRef(first);
  const [colors, setColors] = useState(first.colors);

  /** Takes what another window has kept since, if it has. */
  const catchUp = useCallback(() => {
    const text = read(storage);
    if (text !== held.current.text) held.current = { text, colors: parseRecent(text) };
    setColors(held.current.colors);
  }, [storage]);
  const remember = useCallback(
    (color: Rgb) => {
      catchUp();
      const next = withRecent(held.current.colors, color);
      if (next === held.current.colors) return;
      const text = JSON.stringify(next.map(hexOf));
      try {
        storage?.setItem(RECENT_COLORS_KEY, text);
        held.current = { text: storage && text, colors: next };
      } catch {
        // Not kept: they still hold for this visit.
        held.current = { ...held.current, colors: next };
      }
      setColors(next);
    },
    [storage, catchUp],
  );
  useEffect(() => {
    if (!storage) return;
    // Sent to the other windows of the origin only; no key when all was cleared.
    const changed = ({ key }: StorageEvent) => {
      if (key === RECENT_COLORS_KEY || key === null) catchUp();
    };
    window.addEventListener('storage', changed);
    return () => window.removeEventListener('storage', changed);
  }, [storage, catchUp]);
  return useMemo(() => ({ colors, remember }), [colors, remember]);
}

/** The session's recent colours, or the viewer's own outside a workspace. */
export function useRecentColors(): RecentColors {
  const shared = useContext(RecentColorsContext);
  const own = useRecentColorsStore();
  return shared ?? own;
}
