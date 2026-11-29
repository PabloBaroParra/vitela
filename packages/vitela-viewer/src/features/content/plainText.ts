// The plain text of copied content, for the operating system's clipboard:
// the text runs of a selection in reading order — lines top to bottom, each
// line's runs left to right — lines joined with newlines. Images and paths
// carry no text. Pure: the runs' text and boxes come with the page's read.
//
// Run boxes are on the page as drawn (`/Rotate` applied), so on a turned page
// they are first turned back into the page's own frame, where its text reads
// left to right, top to bottom.

import type { ContentItem, ContentRun, PageRect } from '@vitela/core';
import { quarterTurn } from '../annotations/geometry';

/** How far apart two runs of one line must stand, as a share of the line's height, to be read as two words. */
const WORD_GAP = 0.15;

/** A run with its box in the page's own (upright) frame. */
interface Upright {
  readonly text: string;
  readonly rect: PageRect;
}

/** One line being gathered: its runs, with the median middle and height of their boxes. */
interface Line {
  readonly runs: Upright[];
  middle: number;
  height: number;
}

/** The text of `items`, drawn on a page turned `rotationDegrees`, in reading order; empty when they hold no text. */
export function plainTextOf(items: readonly ContentItem[], rotationDegrees = 0): string {
  const turn = quarterTurn(rotationDegrees);
  const runs = items
    .filter((item): item is ContentRun => item.kind === 'run' && item.text.length > 0)
    .map((run) => ({ text: run.text, rect: uprightRect(run.rect, turn) }));
  const text = linesOf(runs).map(lineText).join('\n');
  return text.trim().length > 0 ? text : '';
}

/**
 * A drawn box back in the page's own frame, up to a shift (only the order
 * matters here): `/Rotate` turns the page clockwise, so a quarter turn drew
 * its top edge on the right.
 */
function uprightRect({ left, top, width, height }: PageRect, turn: 0 | 90 | 180 | 270): PageRect {
  switch (turn) {
    case 90:
      return { left: top, top: -(left + width), width: height, height: width };
    case 180:
      return { left: -(left + width), top: -(top + height), width, height };
    case 270:
      return { left: -(top + height), top: left, width: height, height: width };
    default:
      return { left, top, width, height };
  }
}

/**
 * The runs grouped into lines, top to bottom. Runs of ordinary height go
 * first so the lines are set by them; a run joins the line whose band (its
 * median middle, its median height) it overlaps by at least half the
 * smaller height — so a drop cap joins the line it starts and leaves the
 * lines beside it alone.
 */
function linesOf(runs: readonly Upright[]): Upright[][] {
  const lines: Line[] = [];
  const byHeight = [...runs].sort((a, b) => a.rect.height - b.rect.height || a.rect.top - b.rect.top);
  for (const run of byHeight) {
    const line = lines
      .filter((candidate) => overlap(run.rect, candidate) >= Math.min(run.rect.height, candidate.height) / 2)
      .sort((a, b) => overlap(run.rect, b) - overlap(run.rect, a) || a.middle - b.middle)[0];
    if (line) {
      line.runs.push(run);
      line.middle = median(line.runs.map(({ rect }) => rect.top + rect.height / 2));
      line.height = median(line.runs.map(({ rect }) => rect.height));
    } else {
      lines.push({ runs: [run], middle: run.rect.top + run.rect.height / 2, height: run.rect.height });
    }
  }
  return lines.sort((a, b) => a.middle - b.middle).map(({ runs: members }) => members);
}

/** How much of `rect`'s height lies within the line's band. */
function overlap(rect: PageRect, line: Line): number {
  const top = Math.max(rect.top, line.middle - line.height / 2);
  const bottom = Math.min(rect.top + rect.height, line.middle + line.height / 2);
  return Math.max(0, bottom - top);
}

function median(values: readonly number[]): number {
  const sorted = [...values].sort((a, b) => a - b);
  const half = Math.floor(sorted.length / 2);
  return sorted.length % 2 ? sorted[half]! : (sorted[half - 1]! + sorted[half]!) / 2;
}

function lineText(line: readonly Upright[]): string {
  const sorted = [...line].sort((a, b) => a.rect.left - b.rect.left);
  return sorted.reduce((text, run, index) => {
    if (index === 0) return run.text;
    const before = sorted[index - 1]!;
    const gap = run.rect.left - (before.rect.left + before.rect.width);
    const apart = gap > WORD_GAP * Math.max(before.rect.height, run.rect.height);
    const spaced = /\s$/.test(text) || /^\s/.test(run.text);
    return apart && !spaced ? `${text} ${run.text}` : text + run.text;
  }, '');
}
