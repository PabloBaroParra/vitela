// The viewer's toolbar: zoom buttons, the zoom level and the current page.
// Presentational.

import { useT } from '../../i18n/LocaleContext';

interface ZoomControlsProps {
  readonly zoom: number;
  readonly page: number;
  readonly pageCount: number;
  readonly onZoomIn: () => void;
  readonly onZoomOut: () => void;
  readonly onFitWidth: () => void;
  readonly canZoomIn: boolean;
  readonly canZoomOut: boolean;
}

export function ZoomControls(props: ZoomControlsProps) {
  const { zoom, page, pageCount, onZoomIn, onZoomOut, onFitWidth, canZoomIn, canZoomOut } = props;
  const t = useT();
  return (
    <div className="viewer-toolbar" role="toolbar" aria-label={t('viewer.toolbar')}>
      <button type="button" onClick={onZoomOut} disabled={!canZoomOut} aria-label={t('viewer.zoomOut')}>
        −
      </button>
      <output className="viewer-toolbar__zoom" aria-label={t('viewer.zoomLevel')}>{`${Math.round(zoom * 100)}%`}</output>
      <button type="button" onClick={onZoomIn} disabled={!canZoomIn} aria-label={t('viewer.zoomIn')}>
        +
      </button>
      <button type="button" onClick={onFitWidth}>
        {t('viewer.fitWidth')}
      </button>
      <span className="viewer-toolbar__page" aria-live="polite">{t('viewer.pageOf', { page, total: pageCount })}</span>
    </div>
  );
}
