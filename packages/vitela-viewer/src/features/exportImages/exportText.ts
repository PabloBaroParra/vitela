// Export images, as text: the dialog's choices before they are checked, the
// resolution box, and every sentence the feature shows. Pure. The words are
// the native shells' (Android's strings, which are Windows' and GTK's).

import type { ImageExportFormat } from '@vitela/core';
import type { ViewerT } from '../../i18n/catalog';
import { sentence } from '../../ui/text';

/** Which pages an export covers. */
export type ExportPages = 'all' | 'current' | 'custom';

/**
 * What the dialog shows. `dpi` and `customRange` stay text, as typed;
 * `planImageExport` is what reads them.
 */
export interface ExportDraft {
  readonly pages: ExportPages;
  readonly customRange: string;
  readonly dpi: string;
  readonly format: ImageExportFormat;
}

/**
 * The ceiling is 400, not the 600 an archival scan would suggest: the core
 * refuses any raster over 32 Mpx, and US Letter at 600 DPI is 33.7 Mpx. The
 * Windows, GTK and Android shells stop at the same place for the same reason.
 */
export const MIN_EXPORT_DPI = 72;
export const MAX_EXPORT_DPI = 400;
export const DEFAULT_EXPORT_DPI = 150;

export const DEFAULT_DRAFT: ExportDraft = { pages: 'all', customRange: '', dpi: String(DEFAULT_EXPORT_DPI), format: 'png' };

/**
 * The resolution typed: a cleared box reads as the default, like the native
 * boxes; anything that is not a whole number in range is `null`, never
 * rounded into one.
 */
export function readDpi(typed: string): number | null {
  const text = typed.trim();
  if (text === '') return DEFAULT_EXPORT_DPI;
  if (!/^\d+$/.test(text)) return null;
  const dpi = Number(text);
  return dpi >= MIN_EXPORT_DPI && dpi <= MAX_EXPORT_DPI ? dpi : null;
}

/** The format's name, the same in every language. */
export function formatLabel(format: ImageExportFormat): string {
  return format === 'png' ? 'PNG' : 'JPEG';
}

/** The media type a downloaded image is labelled with. */
export function imageMediaType(format: ImageExportFormat): string {
  return format === 'png' ? 'image/png' : 'image/jpeg';
}

export function dpiRangeRefusal(t: ViewerT): string {
  return t('exportImages.dpiRange', { min: MIN_EXPORT_DPI, max: MAX_EXPORT_DPI });
}

/** `page` is one-based. */
export function pageTooLarge(t: ViewerT, page: number, dpi: number): string {
  return t('exportImages.pageTooLarge', { page, dpi });
}

/** `page` is one-based; `index` counts the files of this export from 1. */
export function exportProgress(t: ViewerT, page: number, index: number, total: number): string {
  return t('exportImages.progress', { page, index, total });
}

export function exportDone(t: ViewerT, count: number, format: ImageExportFormat): string {
  return t('exportImages.done', { count, format: formatLabel(format) });
}

/** `page` is one-based; `written` is how many files went out before it. */
export function pageFailed(t: ViewerT, page: number, message: string, written: number): string {
  return t('exportImages.pageFailed', { page, reason: sentence(message), count: written });
}

export function writeFailed(t: ViewerT, fileName: string, written: number): string {
  return t('exportImages.writeFailed', { name: fileName, count: written });
}

export function exportCancelled(t: ViewerT, written: number): string {
  return written === 0 ? t('exportImages.cancelledNone') : t('exportImages.cancelled', { count: written });
}

export function openFailed(t: ViewerT, message: string): string {
  return t('exportImages.openFailed', { reason: sentence(message) });
}
