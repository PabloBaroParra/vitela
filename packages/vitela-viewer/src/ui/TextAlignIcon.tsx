import type { TextAlignment } from '@vitela/core';

/** Where each line starts and ends: a long one, a short one, a long one, a short one. */
const LINES: Record<TextAlignment, readonly (readonly [number, number])[]> = {
  left: [[4, 20], [4, 14], [4, 20], [4, 14]],
  center: [[4, 20], [7, 17], [4, 20], [7, 17]],
  right: [[4, 20], [10, 20], [4, 20], [10, 20]],
  justified: [[4, 20], [4, 20], [4, 20], [4, 14]],
};

/** Four lines of text. The web's own: the shared shell icons align boxes, not text. */
export function TextAlignIcon({ alignment }: { readonly alignment: TextAlignment }) {
  const path = LINES[alignment].map(([from, to], row) => `M${from} ${6 + row * 4}H${to}`).join('');
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
      <path d={path} />
    </svg>
  );
}
