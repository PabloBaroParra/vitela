// A text box's text as the core lays it out, in the box's own frame (before
// the page's turn), at the box's size in points. Presentational.

import type { FreeTextLayout, FreeTextStyle } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import type { AnnotationsMessage, Size } from './drawing';
import { textCss } from './textBoxStyle';

interface FreeTextPreviewProps {
  readonly frame: Size;
  readonly style: FreeTextStyle;
  readonly layout: FreeTextLayout | null;
  /** Why the text will not be taken. */
  readonly refusal: AnnotationsMessage | null;
}

export function FreeTextPreview({ frame, style, layout, refusal }: FreeTextPreviewProps) {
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
          <text key={index} x={line.xPt} y={line.baselineFromTopPt} fontSize={layout.fontSizePt} style={textCss(style)}>
            {line.text}
          </text>
        ))}
      </svg>
      <figcaption className="free-text-preview__caption">
        {t(refusal ?? (layout?.overflow ? 'annotations.previewOverflow' : 'annotations.previewCaption'))}
      </figcaption>
    </figure>
  );
}
