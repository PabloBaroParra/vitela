// The viewer's toolbar: the zoom buttons, the zoom menu on the current zoom,
// and the page number. Presentational.
//
// Zoom in and out are `aria-disabled` at their limits, not `disabled`: the
// press that reaches one would drop the focus to the page.

import { useT } from '../../i18n/LocaleContext';
import { Icon } from '../../ui/Icon';
import { isApplePlatform } from '../document/historyKeys';
import { PageField, type PageFieldProps } from './PageField';
import { MAX_ZOOM, MIN_ZOOM } from './zoom';
import { zoomShortcuts } from './zoomKeys';
import { ZoomMenu, type ZoomMenuProps } from './ZoomMenu';

interface ZoomControlsProps extends ZoomMenuProps, Pick<PageFieldProps, 'page' | 'pageCount' | 'onGo' | 'refusalId'> {
  readonly onZoomIn: () => void;
  readonly onZoomOut: () => void;
  readonly onLeavePage: () => void;
  readonly onPageRefused: (typed: string | null) => void;
}

export function ZoomControls({ onZoomIn, onZoomOut, onLeavePage, onPageRefused, page, pageCount, onGo, refusalId, ...menu }: ZoomControlsProps) {
  const t = useT();
  const { zoom, onFit } = menu;
  const shortcuts = zoomShortcuts(isApplePlatform());
  const canZoomIn = zoom < MAX_ZOOM;
  const canZoomOut = zoom > MIN_ZOOM;
  return (
    <div className="viewer-toolbar zoom-controls" role="toolbar" aria-label={t('viewer.toolbar')}>
      <button
        type="button"
        onClick={() => canZoomOut && onZoomOut()}
        aria-disabled={!canZoomOut}
        aria-keyshortcuts={shortcuts.out}
        aria-label={t('viewer.zoomOut')}
        title={t('viewer.zoomOut')}
      >
        <Icon name="zoom-out" />
      </button>
      <ZoomMenu {...menu} />
      <button
        type="button"
        onClick={() => canZoomIn && onZoomIn()}
        aria-disabled={!canZoomIn}
        aria-keyshortcuts={shortcuts.in}
        aria-label={t('viewer.zoomIn')}
        title={t('viewer.zoomIn')}
      >
        <Icon name="zoom-in" />
      </button>
      <button type="button" className="viewer-toolbar__fit" onClick={() => onFit('width')} title={t('viewer.fitWidth')}>
        <Icon name="fit-width" />
        <span className="viewer-toolbar__label">{t('viewer.fitWidth')}</span>
      </button>
      <PageField page={page} pageCount={pageCount} onGo={onGo} onLeave={onLeavePage} onRefused={onPageRefused} refusalId={refusalId} />
    </div>
  );
}
