// An ink stroke in an SVG whose units are the page's points, being drawn or
// already on the page. The long points of a thick line's sharp corners are
// cut where the saved file cuts them (`inkExtent`). Presentational.

import { useId, type SVGProps } from 'react';
import type { PagePoint, Rgb, StrokeStyle } from '@vitela/core';
import { inkExtent, lineProps } from './stroke';

interface InkLineProps {
  /** At least one. */
  readonly points: readonly PagePoint[];
  readonly stroke: StrokeStyle;
  readonly color: Rgb;
  /** What else the line's element carries. */
  readonly mark?: SVGProps<SVGPolylineElement>;
}

export function InkLine({ points, stroke, color, mark }: InkLineProps) {
  // Only characters that need no escaping inside `url(#…)`.
  const clipId = `ink${useId().replace(/[^\w-]/g, '')}`;
  return (
    <>
      <clipPath id={clipId}>
        <rect {...inkExtent(points, stroke.widthPt)} />
      </clipPath>
      <polyline
        {...mark}
        points={points.map(({ x, y }) => `${x},${y}`).join(' ')}
        clipPath={`url(#${clipId})`}
        {...lineProps(stroke, color)}
      />
    </>
  );
}
