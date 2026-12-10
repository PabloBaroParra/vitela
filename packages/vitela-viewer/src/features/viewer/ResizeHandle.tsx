// The drag handle on a side column's inner edge: a focusable separator the
// pointer drags and the arrow keys (Home and End) move. Presentational: the
// width goes to `onResize`, already within the column's bounds.

import { useRef } from 'react';
import { COLUMN_BOUNDS, clampWidth, widthForKey, type SideColumnId } from './sideColumns';

interface ResizeHandleProps {
  readonly column: SideColumnId;
  readonly width: number;
  readonly label: string;
  /** The column it resizes. */
  readonly controls: string;
  readonly onResize: (width: number) => void;
}

export function ResizeHandle({ column, width, label, controls, onResize }: ResizeHandleProps) {
  const drag = useRef<{ x: number; width: number } | null>(null);
  const { min, max } = COLUMN_BOUNDS[column];
  return (
    <div
      className={`side-handle side-handle--${column}`}
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-controls={controls}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={width}
      tabIndex={0}
      onKeyDown={(event) => {
        const next = widthForKey(column, width, event.key);
        if (next === null) return;
        event.preventDefault();
        onResize(next);
      }}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.preventDefault();
        event.currentTarget.setPointerCapture?.(event.pointerId);
        drag.current = { x: event.clientX, width };
      }}
      onPointerMove={(event) => {
        const start = drag.current;
        if (!start) return;
        const moved = event.clientX - start.x;
        onResize(clampWidth(column, start.width + (column === 'rail' ? moved : -moved)));
      }}
      onPointerUp={() => (drag.current = null)}
      onPointerCancel={() => (drag.current = null)}
    />
  );
}
