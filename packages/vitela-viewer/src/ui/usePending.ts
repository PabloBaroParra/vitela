// A choice made in a control and not yet taken in by the document: shown at
// once in place of the document's value and, once the edit it asked for has
// ended, let go — so a refused edit puts the old value back.

import { useState } from 'react';

export function usePending<T>(current: T) {
  const [pending, setPending] = useState<{ readonly value: T } | null>(null);
  const choose = async (value: T, ask: () => Promise<unknown>) => {
    const token = { value };
    setPending(token);
    try {
      await ask();
    } finally {
      setPending((shown) => (shown === token ? null : shown));
    }
  };
  return { shown: pending ? pending.value : current, choose };
}
