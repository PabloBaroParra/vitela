// The viewer's toolbar: zoom buttons, the zoom level, whether annotations
// are shown (a check item of the zoom menu on Linux) and the current page.
// Presentational.

import { useT } from '../../i18n/LocaleContext';
import { Icon } from '../../ui/Icon';
import { focusing } from '../annotations/focusing';

interface ZoomControlsProps {
  readonly zoom: number;
  readonly page: number;
  readonly pageCount: number;
  readonly onZoomIn: () => void;
  readonly onZoomOut: () => void;
  readonly onFitWidth: () => void;
  readonly canZoomIn: boolean;
  readonly canZoomOut: boolean;
  readonly annotationsShown: boolean;
  readonly onAnnotationsShown: (shown: boolean) => void;
}

export function ZoomControls(props: ZoomControlsProps) {
  const { zoom, page, pageCount, onZoomIn, onZoomOut, onFitWidth, canZoomIn, canZoomOut } = props;
  const { annotationsShown, onAnnotationsShown } = props;
  const t = useT();
  return (
    <div className="viewer-toolbar" role="toolbar" aria-label={t('viewer.toolbar')}>
      <button type="button" onClick={onZoomOut} disabled={!canZoomOut} aria-label={t('viewer.zoomOut')} title={t('viewer.zoomOut')}>
        <Icon name="zoom-out" />
      </button>
      <output className="viewer-toolbar__zoom" aria-label={t('viewer.zoomLevel')}>{`${Math.round(zoom * 100)}%`}</output>
      <button type="button" onClick={onZoomIn} disabled={!canZoomIn} aria-label={t('viewer.zoomIn')} title={t('viewer.zoomIn')}>
        <Icon name="zoom-in" />
      </button>
      <button type="button" className="viewer-toolbar__fit" onClick={onFitWidth} title={t('viewer.fitWidth')}>
        <Icon name="fit-width" />
        <span className="viewer-toolbar__label">{t('viewer.fitWidth')}</span>
      </button>
      <button
        type="button"
        className="viewer-toolbar__toggle"
        aria-label={t('viewer.showAnnotations')}
        title={t('viewer.showAnnotations')}
        aria-pressed={annotationsShown}
        onClick={focusing(() => onAnnotationsShown(!annotationsShown))}
      >
        <Icon name="annotate" />
      </button>
      <span className="viewer-toolbar__page" aria-live="polite">{t('viewer.pageOf', { page, total: pageCount })}</span>
    </div>
  );
}
