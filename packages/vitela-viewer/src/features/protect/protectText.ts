// What Protect says, as pure functions. The dialog's wording is the other
// shells' (Android's strings, which are the Windows shell's); the status
// line is the web's own, because the web does not reopen the protected file
// in place: it hands over a protected copy and the open document stays as it
// was. Removing the password (Remove password) is the same shape: a copy
// without the protection, and the open document keeps its own.

import { EDIT_NOT_PERMITTED, UNSUPPORTED_OPERATION, WRONG_PASSWORD, errorKind, errorMessage } from '@vitela/core';
import type { ViewerT } from '../../i18n/catalog';
import { sentence } from '../../ui/text';
import type { SaveOutcome } from '../save/outcome';

/** The name the protected copy is delivered under: "report.pdf" -> "report-protected.pdf", as Android names it. */
export function protectedName(name: string): string {
  return suffixed(name, 'protected');
}

/** The name the copy without a password is delivered under: "report.pdf" -> "report-unlocked.pdf". */
export function unprotectedName(name: string): string {
  return suffixed(name, 'unlocked');
}

function suffixed(name: string, suffix: string): string {
  const stem = name.trim().replace(/\.pdf$/i, '').trim();
  return `${stem || 'document'}-${suffix}.pdf`;
}

/** The status line for a finished protection. */
export function protectStatus(t: ViewerT, outcome: SaveOutcome): string {
  switch (outcome.how) {
    case 'cancelled':
      return t('protect.cancelled');
    case 'delivered':
    case 'wrote':
      return t('protect.saved', { name: outcome.name });
    default:
      return t('protect.downloaded', { name: outcome.name });
  }
}

/** The status line for a finished password removal. */
export function unprotectStatus(t: ViewerT, outcome: SaveOutcome): string {
  switch (outcome.how) {
    case 'cancelled':
      return t('protect.unprotectCancelled');
    case 'delivered':
    case 'wrote':
      return t('protect.unprotectSaved', { name: outcome.name });
    default:
      return t('protect.unprotectDownloaded', { name: outcome.name });
  }
}

/**
 * A Remove password refusal as a whole localized sentence, chosen by the
 * core's error kind (no password to remove, the permissions password missing
 * or wrong). Anything else keeps the core's own words, as a sentence.
 */
export function unprotectRefusalText(t: ViewerT, error: unknown): string {
  switch (errorKind(error)) {
    case UNSUPPORTED_OPERATION:
      return t('protect.unprotectNotProtected');
    case EDIT_NOT_PERMITTED:
      return t('protect.unprotectPasswordMissing');
    case WRONG_PASSWORD:
      return t('protect.unprotectWrongPassword');
    default:
      return sentence(errorMessage(error));
  }
}
