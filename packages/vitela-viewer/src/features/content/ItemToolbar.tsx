// The small toolbar by a selected run, image or shape: over it, or under it
// when there is no room over it. It starts at the item's left edge, or as far
// left of that as it needs to end on the page, and on a page narrower than it
// (a phone) wraps to a second row, away from the item. Presentational.

import { useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import type { PageRect } from '@vitela/core';
import { keepField } from './keepField';

interface ItemToolbarProps {
  readonly label: string;
  /** The item's box, in points. */
  readonly rect: PageRect;
  /** CSS px per PDF point. */
  readonly scale: number;
  readonly children: ReactNode;
}

/** How far from the item the toolbar sits, in CSS px. */
const GAP_PX = 8;
/** The height of one row, until it is measured. */
const ROW_PX = 34;

export function ItemToolbar({ label, rect, scale, children }: ItemToolbarProps) {
  const toolbar = useRef<HTMLDivElement>(null);
  const [height, setHeight] = useState(ROW_PX);
  // Measured after each render: what it holds, the language and the zoom all change its rows.
  useLayoutEffect(() => setHeight(toolbar.current?.offsetHeight || ROW_PX));
  const over = rect.top * scale - GAP_PX;
  const place = over >= height ? { bottom: `calc(100% - ${over}px)` } : { top: (rect.top + rect.height) * scale + GAP_PX };
  return (
    <div className="item-toolbar__row" style={place}>
      {/* Gives way when the toolbar would end past the page's edge. */}
      <span className="item-toolbar__start" style={{ flexBasis: Math.max(0, rect.left * scale) }} />
      <div
        ref={toolbar}
        className="item-toolbar"
        role="toolbar"
        aria-label={label}
        // The toolbar is not the page: a press on it selects nothing.
        onPointerDown={(event) => event.stopPropagation()}
        onDoubleClick={(event) => event.stopPropagation()}
        {...keepField('.content-status')}
      >
        {children}
      </div>
    </div>
  );
}
