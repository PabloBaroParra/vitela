// The lines what is dragged in "Edit content" is on now, right across its
// page: only drawn, for the eye that drags.

import type { Guides } from './snapping';

export function SnapGuides({ guides: { x, y }, scale }: { readonly guides: Guides; /** CSS px per PDF point. */ readonly scale: number }) {
  return (
    <>
      {x !== null && <div className="snap-guide" data-axis="x" aria-hidden="true" style={{ left: x * scale }} />}
      {y !== null && <div className="snap-guide" data-axis="y" aria-hidden="true" style={{ top: y * scale }} />}
    </>
  );
}
