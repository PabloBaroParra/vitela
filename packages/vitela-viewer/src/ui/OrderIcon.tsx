import type { RestackTo } from '@vitela/core';

/**
 * A sheet and which way it goes: an arrow up or down, against a bar when it
 * goes all the way. The web's own: the shared shell icons have none for it.
 */
export function OrderIcon({ to }: { readonly to: RestackTo }) {
  const up = to === 'toFront' || to === 'forward';
  const allTheWay = to === 'toFront' || to === 'toBack';
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <g transform={up ? undefined : 'matrix(1 0 0 -1 0 24)'}>
        {allTheWay && <path d="M5 3.5h14" />}
        <path d="M12 14V7.5M8.5 11 12 7.5 15.5 11" />
        <path d="M5 14.5v4a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-4" />
      </g>
    </svg>
  );
}
