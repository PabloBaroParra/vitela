// A text box's text as the core lays it out, in the box's own frame (before
// the page's turn), at the box's size in points. Presentational.

import type { FreeTextLayout } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import type { Size } from './drawing';

interface FreeTextPreviewProps {
  readonly frame: Size;
  readonly layout: FreeTextLayout | null;
}

export function FreeTextPreview({ frame, layout }: FreeTextPreviewProps) {
  const t = useT();
  return (
    <figure className="free-text-preview">
      <svg
        viewBox={`0 0 ${frame.width} ${frame.height}`}
        className="free-text-preview__box annotation-mark--free-text"
        role="img"
        aria-label={t('annotations.previewLabel')}
      >
        <rect className="free-text-preview__frame" width={frame.width} height={frame.height} />
        {layout?.lines.map((line, index) => (
          <text key={index} x={line.xPt} y={line.baselineFromTopPt} fontSize={layout.fontSizePt}>
            {line.text}
          </text>
        ))}
      </svg>
      <figcaption className="free-text-preview__caption">
        {layout?.overflow ? t('annotations.previewOverflow') : t('annotations.previewCaption')}
      </figcaption>
    </figure>
  );
}
