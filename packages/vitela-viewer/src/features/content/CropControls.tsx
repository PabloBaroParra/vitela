// Crop, and while an image is cropped its four sides, Apply and Cancel, with
// Remove crop, in the "Edit content" mode's block of the tools panel.
// Presentational.
//
// Crop and Apply are one button, so the focus is where it was after either.
// As the order's (`OrderControls`), one that is off is `aria-disabled`, never
// `disabled`, and pressed it says why.

import { useId, type KeyboardEvent, type MouseEvent } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { CROP_SIDES } from './cropBox';
import type { ContentCrop } from './useContentCrop';

const CAPTIONS = {
  left: ['content.cropLeft', 'content.cropLeftName'],
  top: ['content.cropTop', 'content.cropTopName'],
  right: ['content.cropRight', 'content.cropRightName'],
  bottom: ['content.cropBottom', 'content.cropBottomName'],
} as const;

/** What a button's click does, leaving the focus on it (a press alone moves it nowhere). */
const pressing = (act: () => void) => ({
  onMouseDown: (event: MouseEvent) => event.preventDefault(),
  onClick: (event: MouseEvent<HTMLButtonElement>) => {
    const button = event.currentTarget;
    act();
    button.focus({ preventScroll: true });
  },
});

export function CropControls({ editing }: { readonly editing: ContentCrop }) {
  const t = useT();
  const id = useId();
  const { view, start, apply, cancel, remove, type, settle } = editing;
  if (!view) return null;
  const { cropping, off, why, removable, texts } = view;
  const note = why ?? (cropping ? t('content.cropNote') : null);
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const button = event.target instanceof HTMLButtonElement;
    if (event.key === 'Escape' && cropping) {
      // The field and Cancel go with the crop; the button that began it stays.
      event.currentTarget.querySelector('button')?.focus({ preventScroll: true });
      cancel();
    } else if (event.key === 'Enter' && button && event.repeat) {
      // Held down, it would begin another crop.
    } else if (event.key === 'Enter' && !button) {
      const main = event.currentTarget.querySelector('button');
      if (!event.repeat && apply()) main?.focus({ preventScroll: true });
    } else return;
    event.preventDefault();
  };
  return (
    <div className="content-crop" role="group" aria-label={t('content.cropGroup')} aria-describedby={note ? `${id}-why` : undefined} onKeyDown={onKeyDown}>
      <div className="content-crop__row">
        <button type="button" title={why ?? undefined} aria-disabled={off ? 'true' : undefined} {...pressing(cropping ? apply : start)}>
          {t(cropping ? 'content.applyCrop' : 'content.crop')}
        </button>
        {cropping && (
          <button
            type="button"
            onMouseDown={(event) => event.preventDefault()}
            onClick={(event) => {
              event.currentTarget.closest('.content-crop')!.querySelector('button')!.focus({ preventScroll: true });
              cancel();
            }}
          >
            {t('common.cancel')}
          </button>
        )}
        <button type="button" aria-disabled={removable ? undefined : 'true'} {...pressing(remove)}>
          {t('content.removeCrop')}
        </button>
      </div>
      {texts && (
        <div className="content-crop__sides">
          {CROP_SIDES.map((side) => (
            <div key={side} className="content-crop__side">
              <label htmlFor={`${id}-${side}`}>{t(CAPTIONS[side][0])}</label>
              <input
                id={`${id}-${side}`}
                type="text"
                inputMode="decimal"
                autoComplete="off"
                aria-label={t(CAPTIONS[side][1])}
                value={texts[side]}
                onChange={(event) => type(side, event.currentTarget.value)}
                onBlur={settle}
              />
              <span aria-hidden="true">pt</span>
            </div>
          ))}
        </div>
      )}
      {note && (
        <p id={`${id}-why`} className="content-crop__why">
          {note}
        </p>
      )}
    </div>
  );
}
