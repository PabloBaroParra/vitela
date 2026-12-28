// Where the last format copied from a text lives: on the session, as the
// content clipboard's clip does (`clipStore`) and as the Linux shell's window
// keeps it, so one copied in a document is given to text of another. The
// painter waiting for a text to give it to is of one document only
// (`useFormatPainter`).

import { createContext, useContext, useMemo, useState } from 'react';
import type { TextFormat } from '@vitela/core';

export interface FormatStore {
  /** The last format copied; `null` before the first. */
  readonly format: TextFormat | null;
  readonly keep: (format: TextFormat) => void;
}

/** The session's format store, provided by the workspace. */
export const TextFormatContext = createContext<FormatStore | null>(null);

/** A format store of the caller's own. */
export function useFormatStore(): FormatStore {
  const [format, keep] = useState<TextFormat | null>(null);
  return useMemo(() => ({ format, keep }), [format]);
}

/** The session's format store, or one of the viewer's own outside a workspace. */
export function useSessionFormat(): FormatStore {
  const shared = useContext(TextFormatContext);
  const own = useFormatStore();
  return shared ?? own;
}
