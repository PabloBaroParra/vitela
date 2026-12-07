// Undo and redo in the viewer's toolbar, as icons (the shared undo/redo
// shell icons) named by `aria-label` and explained by a tooltip: the toolbar
// row has no width for the longer Spanish words. Presentational.
//
// `aria-disabled`, not `disabled`: a button that turns disabled under the
// keyboard focus (Undo after the last undo) would drop the focus to the page.

import { useT } from '../../i18n/LocaleContext';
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
        onClick={canUndo ? onUndo : undefined}
      >
        <HistoryIcon path={UNDO} />
      </button>
      <button
        type="button"
        className="history-controls__button"
        aria-label={t('ui.redo')}
        title={t('ui.redo')}
        aria-disabled={!canRedo}
        aria-keyshortcuts={shortcuts.redo}
        onClick={canRedo ? onRedo : undefined}
      >
        <HistoryIcon path={REDO} />
      </button>
    </div>
  );
}

// assets/icons/undo.svg and redo.svg.
const UNDO = 'm8.5 6-5 5 5 5M3.5 11h11a6 6 0 0 1 6 6v1';
const REDO = 'm15.5 6 5 5-5 5M20.5 11h-11a6 6 0 0 0-6 6v1';

function HistoryIcon({ path }: { readonly path: string }) {
  return (
    <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" focusable="false">
      <path d={path} fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}
