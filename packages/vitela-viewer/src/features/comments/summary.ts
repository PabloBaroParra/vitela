// A review summary of the comments: what both formats (`summaryMarkdown.ts`,
// to read; `summaryCsv.ts`, for a spreadsheet) list and how each value reads.
// Modelled on the Linux shell's (apps/linux-gtk/src/app/comments/summary.rs;
// each format's file says where it differs): headings, labels and values follow the UI language; dates are
// `YYYY-MM-DD HH:MM` with their UTC offset in every language, so a summary
// sorts and reads the same wherever it is opened. Pure.

import type { CommentReply, CommentThread, Rgb } from '@vitela/core';
import type { ViewerT } from '../../i18n/catalog';
import { fileStem } from '../save/fileStem';
import { authorOf, keeper, type Author } from './commentFilter';

export type SummaryFormat = 'markdown' | 'csv';

export interface Summary {
  /** The document's file name, for the Markdown heading. */
  readonly document: string;
  readonly threads: readonly CommentThread[];
  /** How many the document has: more than `threads` when only the shown ones are listed. */
  readonly total: number;
}

const EXTENSIONS: Readonly<Record<SummaryFormat, string>> = { markdown: 'md', csv: 'csv' };

/**
 * `report.pdf` -> `report-comments.md`. The stem follows `fileStem`, as
 * Compress's and Extract's do: Linux keeps an extension written
 * neither `.pdf` nor `.PDF`.
 */
export function summaryFileName(t: ViewerT, document: string, format: SummaryFormat): string {
  return `${t('comments.exportFileName', { stem: fileStem(document) })}.${EXTENSIONS[format]}`;
}

/** The threads as they are read: page by page, each page as drawn from the top down, then left to right. */
export function readingOrder(threads: readonly CommentThread[]): CommentThread[] {
  // A stable sort: threads at one spot keep the file's order.
  return [...threads].sort((a, b) => a.pageIndex - b.pageIndex || a.rect.top - b.rect.top || a.rect.left - b.rect.left);
}

/** The panel's search and author filter. */
export interface Narrowing {
  readonly query: string;
  readonly picked: ReadonlySet<Author>;
}

/** The threads the panel lists something of: the comment, a reply, a review state's text... */
export function shownThreads(threads: readonly CommentThread[], { query, picked }: Narrowing): CommentThread[] {
  const kept = keeper(query, picked);
  return threads.filter(({ listed }) => listed.some(kept));
}

/** The message that names each `/Subtype`; any other is `comments.kindOther`. */
const KINDS = {
  Text: 'comments.kindNote',
  Highlight: 'comments.kindHighlight',
  Underline: 'comments.kindUnderline',
  Squiggly: 'comments.kindUnderline',
  StrikeOut: 'comments.kindStrikeout',
  Ink: 'comments.kindInk',
  Square: 'comments.kindShape',
  Circle: 'comments.kindShape',
  Line: 'comments.kindShape',
  Polygon: 'comments.kindShape',
  PolyLine: 'comments.kindShape',
  FreeText: 'comments.kindFreeText',
  Stamp: 'comments.kindStamp',
} as const;

export function kindText(t: ViewerT, { subtype }: CommentThread): string {
  return t(Object.hasOwn(KINDS, subtype) ? KINDS[subtype as keyof typeof KINDS] : 'comments.kindOther');
}

export function authorText(t: ViewerT, comment: CommentReply): string {
  return authorOf(comment) ?? t('comments.noAuthor');
}

export function statusText(t: ViewerT, { resolved }: CommentThread): string {
  return t(resolved ? 'comments.resolved' : 'comments.exportOpen');
}

/** `#RRGGBB`. */
export function colorText({ r, g, b }: Rgb): string {
  return `#${[r, g, b].map((channel) => channel.toString(16).padStart(2, '0')).join('')}`.toUpperCase();
}

/** The core's full form (`CommentReply.date`). */
const FULL_DATE = /^D:(\d{4})(\d\d)(\d\d)(\d\d)(\d\d)\d\d(?:Z|([+-]\d\d)'(\d\d)')$/;

/** `2026-12-10 09:05 UTC`, `2026-12-10 09:05 +01:00`; empty for a comment with no date. */
export function dateText({ date }: CommentReply): string {
  const match = date === null ? null : FULL_DATE.exec(date);
  if (!match) return '';
  const [, year, month, day, hour, minute, hours, minutes] = match;
  return `${year}-${month}-${day} ${hour}:${minute} ${hours === undefined ? 'UTC' : `${hours}:${minutes}`}`;
}
