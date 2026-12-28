// Where what is selected is and how large, in points, and centring it on the
// page, in the "Edit content" mode's block of the tools panel. Presentational.
//
// As the order's (`OrderControls`), a control that is off is `aria-disabled`
// or read-only, never `disabled`: it would lose the focus while a step runs.
// The arrows do nothing in the fields, as in the crop's and the angle's.

import { useId } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { Icon } from '../../ui/Icon';
import { FRAME_FIELDS } from './itemFrame';
import type { ItemFrame } from './useItemFrame';

const CAPTIONS = {
  left: ['content.frameX', 'content.frameXName'],
  top: ['content.frameY', 'content.frameYName'],
  width: ['content.frameWidth', 'content.frameWidthName'],
  height: ['content.frameHeight', 'content.frameHeightName'],
} as const;

const WAYS = [
  ['horizontal', 'content.centerHorizontally'],
  ['vertical', 'content.centerVertically'],
] as const;

export function FrameControls({ editing }: { readonly editing: ItemFrame }) {
  const t = useT();
  const id = useId();
  const { view, type, cancel, commit, center, setKeep } = editing;
  if (!view) return null;
  const { fields, keep, canKeep, oblique, off, why } = view;
  return (
    <div className="content-frame" role="group" aria-label={t('content.frame')} aria-describedby={why ? `${id}-why` : undefined}>
      <span className="content-frame__label" aria-hidden="true">
        {t('content.frame')}
      </span>
      <div className="content-frame__fields">
        {FRAME_FIELDS.map((field) => (
          <div key={field} className="content-frame__field">
            <label htmlFor={`${id}-${field}`}>{t(CAPTIONS[field][0])}</label>
            <input
              id={`${id}-${field}`}
              type="text"
              // A place may be less than nothing, and a phone's number pad has no minus sign.
              inputMode={field === 'left' || field === 'top' ? 'text' : 'decimal'}
              autoComplete="off"
              aria-label={t(CAPTIONS[field][1])}
              value={fields[field].text}
              readOnly={!fields[field].editable}
              onChange={(event) => type(field, event.currentTarget.value)}
              onBlur={commit}
              onKeyDown={(event) => {
                if (event.key === 'Enter') commit();
                else if (event.key === 'Escape') cancel();
                else return;
                event.preventDefault();
              }}
            />
            <span aria-hidden="true">pt</span>
          </div>
        ))}
      </div>
      {keep !== null && (
        <label className="content-frame__keep" title={oblique ? t('content.obliqueKeeps') : undefined}>
          <input type="checkbox" checked={keep} aria-disabled={canKeep ? undefined : 'true'} aria-describedby={oblique ? `${id}-oblique` : undefined} onChange={(event) => setKeep(event.currentTarget.checked)} />
          {t('content.frameKeep')}
        </label>
      )}
      {/* Seen under mirroring and turning (`TransformControls`), next to these. */}
      {keep !== null && oblique && (
        <span id={`${id}-oblique`} hidden>
          {t('content.obliqueKeeps')}
        </span>
      )}
      <div className="content-frame__center">
        <span className="content-frame__label" aria-hidden="true">
          {t('content.centerOnPage')}
        </span>
        {WAYS.map(([way, label]) => (
          <button
            key={way}
            type="button"
            aria-label={t(label)}
            title={why ? `${t(label)}: ${why}` : t(label)}
            aria-disabled={off ? 'true' : undefined}
            // A value still being typed keeps the focus until the click, which takes it first.
            onMouseDown={(event) => event.preventDefault()}
            onClick={(event) => {
              const button = event.currentTarget;
              center(way);
              button.focus({ preventScroll: true });
            }}
          >
            <Icon name={`center-${way}`} />
          </button>
        ))}
      </div>
      {why && (
        <p id={`${id}-why`} className="content-frame__why">
          {why}
        </p>
      )}
    </div>
  );
}
