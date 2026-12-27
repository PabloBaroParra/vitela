// Undo and redo in the viewer's toolbar, as icons (the shared undo/redo
// shell icons) named by `aria-label` and explained by a tooltip: the toolbar
// row has no width for the longer Spanish words. Presentational.
//
// `aria-disabled`, not `disabled`: a button that turns disabled under the
// keyboard focus (Undo after the last undo) would drop the focus to the page.
// A press is handed over all the same: a step still running may be about to
// turn it on, and with nothing to do the caller does nothing.

import { useT } from '../../i18n/LocaleContext';
import { Icon } from '../../ui/Icon';
import { historyShortcuts, isApplePlatform } from '../document/historyKeys';

interface HistoryControlsProps {
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  readonly onUndo: () => void;
  readonly onRedo: () => void;
}

export function HistoryControls({ canUndo, canRedo, onUndo, onRedo }: HistoryControlsProps) {
  const t = useT();
  const shortcuts = historyShortcuts(isApplePlatform());
  return (
    <div className="viewer-toolbar history-controls" role="toolbar" aria-label={t('viewer.history')}>
      <button
        type="button"
        className="history-controls__button"
        aria-label={t('ui.undo')}
        title={t('ui.undo')}
        aria-disabled={!canUndo}
        aria-keyshortcuts={shortcuts.undo}
        onClick={onUndo}
      >
        <Icon name="undo" />
      </button>
      <button
        type="button"
        className="history-controls__button"
        aria-label={t('ui.redo')}
        title={t('ui.redo')}
        aria-disabled={!canRedo}
        aria-keyshortcuts={shortcuts.redo}
        onClick={onRedo}
      >
        <Icon name="redo" />
      </button>
    </div>
  );
}
