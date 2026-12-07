// What Compress says, as pure functions. The wording is the other shells'
// (Android's strings, which are the Windows shell's CompressionWording, in
// turn the GTK shell's), so one compression reads the same everywhere.
//
// `beforeBytes` is "uncompressed", never "the original": it is a save of the
// session, not the file on disk once anything was edited. Nothing predicts a
// saving: the core cannot answer that without running.

import type { CompressPreset, CompressRefusal } from '@vitela/core';
import type { ViewerT } from '../../i18n/catalog';
import type { SaveOutcome } from '../save/outcome';

/** The core's "default offer": visibly unchanged on screen, materially smaller on disk. */
export const DEFAULT_PRESET: CompressPreset = 'balanced';

/** A compressed save without its bytes: what the status line reports. */
export interface CompressReport {
  readonly beforeBytes: number;
  readonly afterBytes: number;
  readonly savedBytes: number;
  readonly reduced: boolean;
  readonly refusals: readonly CompressRefusal[];
}

/** How a finished compression ended, for the status line. */
export type CompressResult =
  /** A smaller copy, handed to the delivery. */
  | { readonly kind: 'reduced'; readonly report: CompressReport; readonly outcome: SaveOutcome }
  /** Nothing smaller came out: nothing was written. */
  | { readonly kind: 'noGain'; readonly report: CompressReport };

export function presetText(t: ViewerT, preset: CompressPreset): { readonly name: string; readonly detail: string } {
  switch (preset) {
    case 'lossless':
      return { name: t('compress.presetLossless'), detail: t('compress.presetLosslessDetail') };
    case 'balanced':
      return { name: t('compress.presetBalanced'), detail: t('compress.presetBalancedDetail') };
    case 'small':
      return { name: t('compress.presetSmall'), detail: t('compress.presetSmallDetail') };
  }
}

/** Powers of ten, the way the other shells count; the decimal mark is the locale's. */
export function humanSize(t: ViewerT, bytes: number): string {
  if (bytes >= 1_000_000) {
    const [whole, tenth] = (bytes / 1_000_000).toFixed(1).split('.') as [string, string];
    return t('compress.sizeMegabytes', { whole, tenth });
  }
  if (bytes >= 1_000) return t('compress.sizeKilobytes', { size: Math.round(bytes / 1_000) });
  return t('compress.sizeBytes', { count: bytes });
}

/** Truncated rather than rounded, so the number shown is one the file actually reached: 49.7% reads 49%. */
export function percentSmaller(report: CompressReport): number {
  return report.beforeBytes > 0 ? Math.floor((report.savedBytes * 100) / report.beforeBytes) : 0;
}

/** The name the compressed copy is downloaded under: "report.pdf" -> "report-compressed.pdf". */
export function compressedName(name: string): string {
  const stem = name.trim().replace(/\.pdf$/i, '').trim();
  return `${stem || 'document'}-compressed.pdf`;
}

/** The status line for a finished compression. */
export function compressStatus(t: ViewerT, result: CompressResult): string {
  const { report } = result;
  const text =
    result.kind === 'noGain'
      ? t('compress.noGain', { size: humanSize(t, report.beforeBytes) })
      : t('compress.reduced', {
          before: humanSize(t, report.beforeBytes),
          after: humanSize(t, report.afterBytes),
          percent: percentSmaller(report),
          delivered: delivered(t, result.outcome),
        });
  // Both known refusals are asked before the run, so this is normally empty;
  // but the core's list is open-ended, and one this UI did not ask about must
  // still reach the reader.
  return report.refusals.length === 0
    ? text
    : t('compress.refusals', { text, reasons: report.refusals.map((refusal) => refusal.message).join(', ') });
}

function delivered(t: ViewerT, outcome: SaveOutcome): string {
  switch (outcome.how) {
    case 'delivered':
    case 'wrote':
      return t('compress.saved', { name: outcome.name });
    case 'cancelled':
      return t('compress.notWritten');
    default:
      return t('compress.downloaded', { name: outcome.name });
  }
}
