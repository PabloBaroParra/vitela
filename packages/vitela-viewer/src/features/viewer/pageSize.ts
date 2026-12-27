// The size of a page as the status bar shows it: whole millimetres, as in the
// Linux shell. Pure.

const MM_PER_PT = 25.4 / 72;

/** `210 × 297` for an A4 page, as it is drawn (a turned page has its sides swapped). */
export function pageSizeMm({ widthPt, heightPt }: { readonly widthPt: number; readonly heightPt: number }) {
  return { width: Math.round(widthPt * MM_PER_PT), height: Math.round(heightPt * MM_PER_PT) };
}
