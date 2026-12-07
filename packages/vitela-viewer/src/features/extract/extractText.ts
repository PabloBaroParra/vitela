// Extract pages and Split, as text: the names, the dialog hints and every
// status sentence. Pure. The dialog and status words are the native shells'
// (Android's strings, which are the Windows shell's); the file names a
// split writes are the core's (`planSplit`), and an extract's is the one
// Android and Windows suggest.

import type { ViewerT } from '../../i18n/catalog';
import type { SaveOutcome } from '../save/outcome';
import { sentence } from '../../ui/text';

/** A run of zero-based pages. */
export interface PageRun {
  readonly from: number;
  readonly count: number;
}

/** The name the extracted PDF is delivered under: "report.pdf" -> "report-extract.pdf". */
export function extractedName(name: string): string {
  const stem = name.trim().replace(/\.pdf$/i, '').trim();
  return `${stem || 'document'}-extract.pdf`;
}

/** A run of pages in the grammar the dialog reads (`"2-3"`): what an Organize selection fills it with. */
export function pageRunText({ from, count }: PageRun): string {
  return count === 1 ? String(from + 1) : `${from + 1}-${from + count}`;
}

export function extractRangeHint(t: ViewerT, pageCount: number): string {
  return t('extract.rangeHint', { count: pageCount });
}

export function splitHint(t: ViewerT, pageCount: number): string {
  return t('extract.splitHint', { count: pageCount });
}

/** The status line for a finished extraction of `count` pages. */
export function extractStatus(t: ViewerT, outcome: SaveOutcome, count: number, signed: boolean): string {
  if (outcome.how === 'cancelled') return t('extract.cancelled');
  const saved = outcome.how === 'delivered' || outcome.how === 'wrote';
  const done = t(saved ? 'extract.saved' : 'extract.downloaded', { name: outcome.name, count });
  return signed ? `${done} ${t('extract.signed')}` : done;
}

/** `index` counts the parts from 1. */
export function splitProgress(t: ViewerT, index: number, total: number): string {
  return t('extract.splitProgress', { index, total });
}

export function splitDone(t: ViewerT, count: number, signed: boolean): string {
  const done = t('extract.splitDone', { count });
  return signed ? `${done} ${t('extract.splitSigned')}` : done;
}

export function splitCancelled(t: ViewerT, written: number): string {
  return written === 0 ? t('extract.splitCancelledNone') : t('extract.splitCancelled', { count: written });
}

/** `written` is how many parts went out before this one. */
export function splitPartFailed(t: ViewerT, fileName: string, message: string, written: number): string {
  return t('extract.splitPartFailed', { name: fileName, reason: sentence(message), count: written });
}

export function splitWriteFailed(t: ViewerT, fileName: string, written: number): string {
  return t('extract.splitWriteFailed', { name: fileName, count: written });
}
