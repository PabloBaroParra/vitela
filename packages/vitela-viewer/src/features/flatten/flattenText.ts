// What Flatten annotations says, and the name of its file, as pure functions.
// The name is the Linux shell's, in the editor's language.

import type { FlattenedDocument } from '@vitela/core';
import type { ViewerT } from '../../i18n/catalog';
import { fileStem } from '../save/fileStem';
import type { SaveOutcome } from '../save/outcome';

/** The name the copy is delivered under: "report.pdf" -> "report-flattened.pdf". */
export function flattenedName(t: ViewerT, name: string): string {
  return `${t('flatten.fileName', { stem: fileStem(name) })}.pdf`;
}

/** The status line for a finished copy: what was flattened, and what could not be drawn. */
export function flattenStatus(
  t: ViewerT,
  outcome: SaveOutcome,
  { flattened, keptWithoutAppearance }: Pick<FlattenedDocument, 'flattened' | 'keptWithoutAppearance'>,
): string {
  if (outcome.how === 'cancelled') return t('flatten.cancelled');
  const { name } = outcome;
  const saved = outcome.how === 'delivered' || outcome.how === 'wrote';
  const done =
    flattened === 0
      ? t(saved ? 'flatten.savedNone' : 'flatten.downloadedNone', { name })
      : t(saved ? 'flatten.saved' : 'flatten.downloaded', { name, count: flattened });
  return keptWithoutAppearance === 0
    ? done
    : `${done} ${t('flatten.keptWithoutAppearance', { count: keptWithoutAppearance })}`;
}
