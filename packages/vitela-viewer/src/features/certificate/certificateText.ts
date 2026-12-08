// What signing with a certificate says and where its box goes, as pure
// functions (T-277).
//
// The visible signature's lines are composed here, in the user's language,
// and drawn by the core in standard Helvetica (WinAnsi): a character that
// encoding lacks is drawn as "?", so the date is kept to plain spaces.

import type { PagePoint, PageRect, PageSize } from '@vitela/core';
import type { ViewerT } from '../../i18n/catalog';
import type { SaveOutcome } from '../save/outcome';
import { clickRect, drawnSize } from '../annotations/drawing';

/** The visible signature's box, in points on the page's own frame: wide enough for a name and a date. */
export const SIGNATURE_BOX = { width: 200, height: 60 } as const;

/** What the visible box says besides who signed. */
export interface SignatureWording {
  readonly signerName: string;
  readonly signedAt: Date;
  readonly reason: string;
  readonly location: string;
}

/** The box a click at `point` places: its top-left corner there, kept on the page, turned with it. */
export function signatureBox(point: PagePoint, page: PageSize): PageRect {
  return clickRect(point, drawnSize(SIGNATURE_BOX, page.rotationDegrees), page);
}

/** The lines the visible signature shows, top to bottom; blank reason and location are left out. */
export function signatureLines(t: ViewerT, locale: string, wording: SignatureWording): string[] {
  const date = new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' })
    .format(wording.signedAt)
    // ICU puts narrow and thin no-break spaces in times ("10:00 AM"): not in WinAnsi.
    .replace(/[    ]/g, ' ');
  const lines = [t('certificate.signedBy', { name: wording.signerName }), t('certificate.dateLine', { date })];
  const reason = wording.reason.trim();
  const location = wording.location.trim();
  if (reason) lines.push(t('certificate.reasonLine', { reason }));
  if (location) lines.push(t('certificate.locationLine', { location }));
  return lines;
}

/** The status line for a finished signing. */
export function certificateStatus(t: ViewerT, outcome: SaveOutcome): string {
  switch (outcome.how) {
    case 'cancelled':
      return t('certificate.cancelled');
    case 'delivered':
    case 'wrote':
      return t('certificate.saved', { name: outcome.name });
    default:
      return t('certificate.downloaded', { name: outcome.name });
  }
}
