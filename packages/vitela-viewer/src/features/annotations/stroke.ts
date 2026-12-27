// The line of a shape or an ink stroke: the widths, opacities and dashes
// offered (Linux's presets) and how one is drawn in an SVG whose
// units are the page's points, the way the saved file paints it. Pure.

import type { LineDash, PagePoint, PageRect, Rgb, StrokeStyle } from '@vitela/core';
import type { AnnotationsMessage } from './drawing';
import { colorCss } from './geometry';

/** The core's own default line, and Linux's. */
export const DEFAULT_STROKE: StrokeStyle = { widthPt: 1, opacityPercent: 100, dash: 'solid' };

/** In points (Linux's `WIDTH_PRESETS`). */
export const WIDTH_PRESETS: readonly number[] = [1, 2, 3, 4, 6, 8, 12];
/** In percent (Linux's `OPACITY_PRESETS`). */
export const OPACITY_PRESETS: readonly number[] = [10, 25, 50, 75, 90, 100];

export const DASHES: readonly { readonly dash: LineDash; readonly label: AnnotationsMessage }[] = [
  { dash: 'solid', label: 'annotations.dashSolid' },
  { dash: 'dashed', label: 'annotations.dashDashed' },
  { dash: 'dotted', label: 'annotations.dashDotted' },
];

/** `presets` with `value` among them, in order: a line may have one that is no preset. */
export function withPreset(presets: readonly number[], value: number): readonly number[] {
  return presets.includes(value) ? presets : [...presets, value].sort((a, b) => a - b);
}

/** Dash and gap lengths in line widths (the core's `DashPattern::units`). */
const DASH_UNITS: Record<LineDash, readonly number[] | null> = { solid: null, dashed: [3, 3], dotted: [1, 2] };

export function dashArray({ dash, widthPt }: StrokeStyle): string | undefined {
  return DASH_UNITS[dash]?.map((unit) => unit * widthPt).join(' ');
}

/**
 * The SVG attributes of a line. PDF's default ends and corners (square-cut,
 * mitred up to 10), which is what the saved annotation is painted with.
 */
export function lineProps(stroke: StrokeStyle, color: Rgb) {
  return {
    fill: 'none',
    stroke: colorCss(color),
    strokeWidth: stroke.widthPt,
    strokeOpacity: stroke.opacityPercent / 100,
    strokeDasharray: dashArray(stroke),
    strokeLinecap: 'butt',
    strokeLinejoin: 'miter',
    strokeMiterlimit: 10,
  } as const;
}

/**
 * Where the outline of a shape on `rect` runs: half a width inside it, so the
 * line's outer edge is the box, as a `/Square` is painted. A box under one
 * width across is all line: one as thin as the box covers it without leaving it.
 */
export function strokedBox(rect: PageRect, widthPt: number) {
  const strokeWidth = Math.min(widthPt, rect.width, rect.height);
  return {
    x: rect.left + strokeWidth / 2,
    y: rect.top + strokeWidth / 2,
    // Never 0: an SVG rectangle without a width or a height is not drawn.
    width: Math.max(rect.width - strokeWidth, 0.01),
    height: Math.max(rect.height - strokeWidth, 0.01),
    strokeWidth,
  };
}

/**
 * How far an ink stroke is painted: the saved file cuts it to its `/Rect`
 * (half a width past the points, none for a 1 pt line), which pdfium grows by
 * half a width more. Only the points of sharp corners reach further.
 */
export function inkExtent(points: readonly PagePoint[], widthPt: number) {
  const past = widthPt === 1 ? 0.5 : widthPt;
  const xs = points.map(({ x }) => x);
  const ys = points.map(({ y }) => y);
  const [x, y] = [min(xs) - past, min(ys) - past];
  return { x, y, width: max(xs) + past - x, height: max(ys) + past - y };
}

// Not spread into `Math.min`: a long stroke has more points than a call takes arguments.
const min = (values: readonly number[]) => values.reduce((a, b) => Math.min(a, b));
const max = (values: readonly number[]) => values.reduce((a, b) => Math.max(a, b));
