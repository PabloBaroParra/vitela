// Duplicate in the toolbar over a selected run, image or shape: an icon, so
// those toolbars still fit a phone. Presentational.

import { useT } from '../../i18n/LocaleContext';
import { DuplicateIcon } from '../../ui/DuplicateIcon';
import { duplicateShortcut } from '../annotations/editKeys';
import { isApplePlatform } from '../document/historyKeys';

interface DuplicateButtonProps {
  /** Another step is still running: nothing can be asked for yet. */
  readonly busy: boolean;
  readonly onDuplicate: () => void;
}

export function DuplicateButton({ busy, onDuplicate }: DuplicateButtonProps) {
  const t = useT();
  return (
    <button
      type="button"
      className="content-duplicate"
      aria-label={t('content.duplicate')}
      title={t('content.duplicate')}
      aria-keyshortcuts={duplicateShortcut(isApplePlatform())}
      disabled={busy}
      onClick={onDuplicate}
    >
      <DuplicateIcon />
    </button>
  );
}
