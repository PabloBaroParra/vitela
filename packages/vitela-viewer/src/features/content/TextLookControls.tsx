// The size and the colour of the selected text, in the "Edit content" mode's
// block of the tools panel. Presentational.
//
// A control that may not be used now is `aria-disabled` or read-only, never
// `disabled`: it would lose the focus while a change runs. Why it may not is
// said under them.

import { useEffect, useId, useRef, type CSSProperties } from 'react';
import type { TextStyleRefusal } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { PALETTE } from '../annotations/drawing';
import { colorCss, sameColor } from '../annotations/geometry';
import { hexOf, rgbOf } from './textLook';
import type { TextLookEditing } from './useTextLook';

const REFUSALS = {
  invisible: 'content.lookInvisible',
  clips: 'content.lookClips',
  outlineOnly: 'content.lookOutlineOnly',
  drawnGlyphs: 'content.lookDrawnGlyphs',
  drawnAgain: 'content.lookDrawnAgain',
  noSize: 'content.lookNoSize',
  borrowedColor: 'content.lookBorrowedColor',
  other: 'content.lookOther',
} as const satisfies Record<TextStyleRefusal, string>;

export function TextLookControls({ editing }: { readonly editing: TextLookEditing }) {
  const t = useT();
  const id = useId();
  const picker = useRef<HTMLInputElement>(null);
  const { view, settlePicked } = editing;
  const shown = view !== null;
  // React's `onChange` is the input event; the browser's own change says the
  // picker let a colour go.
  useEffect(() => {
    const input = picker.current;
    if (!input) return;
    input.addEventListener('change', settlePicked);
    return () => input.removeEventListener('change', settlePicked);
  }, [shown, settlePicked]);
  if (!view) return null;

  const { look, canSize, canColor, canStep } = view;
  const color = look && typeof look.color === 'object' ? look.color : null;
  const colorText = color ? hexOf(color).toUpperCase() : look ? t(look.color === 'mixed' ? 'content.mixed' : 'content.unknown') : '';
  const why = view.typing ? [t('content.lookWhileTyping')] : view.refusals.map((refusal) => t(REFUSALS[refusal]));
  const whyId = why.length > 0 ? `${id}-why` : undefined;
  const off = (can: boolean) => (can ? undefined : 'true');
  return (
    <div className="text-look" role="group" aria-label={t('content.look')} aria-describedby={whyId}>
      {view.whole !== null && (
        <label className="text-look__whole">
          <input type="checkbox" checked={view.whole} onChange={(event) => editing.setWhole(event.currentTarget.checked)} />
          {t('content.wholeParagraph')}
        </label>
      )}
      <div className="text-look__size">
        <label htmlFor={`${id}-size`}>{t('content.size')}</label>
        <button type="button" aria-label={t('content.sizeDown')} aria-disabled={off(canStep)} onClick={() => editing.step(-1)}>
          −
        </button>
        <input
          id={`${id}-size`}
          type="text"
          inputMode="decimal"
          autoComplete="off"
          aria-label={t('content.sizeName')}
          placeholder={look?.size === 'mixed' ? t('content.mixed') : undefined}
          value={view.size}
          readOnly={!canSize}
          onChange={(event) => editing.type(event.currentTarget.value)}
          onBlur={editing.commitSize}
          onKeyDown={(event) => {
            if (event.key === 'Enter') editing.commitSize();
            else if (event.key === 'Escape') editing.cancelSize();
            else if (event.key === 'ArrowUp') editing.step(1);
            else if (event.key === 'ArrowDown') editing.step(-1);
            else return;
            event.preventDefault();
          }}
        />
        <button type="button" aria-label={t('content.sizeUp')} aria-disabled={off(canStep)} onClick={() => editing.step(1)}>
          +
        </button>
      </div>
      <div className="text-look__color" role="group" aria-label={t('content.colorName', { color: colorText })}>
        <span className="text-look__label">{t('content.color')}</span>
        <span className="text-look__value">{colorText}</span>
        {PALETTE.map(({ name, label, color: swatch }) => (
          <button
            key={name}
            type="button"
            className="draw-color"
            aria-label={t(label)}
            aria-pressed={color !== null && sameColor(color, swatch)}
            aria-disabled={off(canColor)}
            style={{ '--swatch': colorCss(swatch) } as CSSProperties}
            onClick={() => editing.choose(swatch)}
          />
        ))}
        <input
          ref={picker}
          type="color"
          aria-label={t('content.otherColor')}
          title={t('content.otherColor')}
          aria-disabled={off(canColor)}
          value={color ? hexOf(color) : '#000000'}
          onClick={(event) => {
            if (!canColor) event.preventDefault();
          }}
          onBlur={(event) => {
            // Left for the palette: the colour chosen there takes the place of the one picked.
            if (event.currentTarget.parentElement?.contains(event.relatedTarget)) editing.settlePicked();
            else editing.commitPicked();
          }}
          onChange={(event) => {
            const picked = rgbOf(event.currentTarget.value);
            if (picked) editing.pick(picked);
          }}
        />
      </div>
      {why.length > 0 && (
        <div id={whyId}>
          {why.map((reason) => (
            <p key={reason} className="text-look__why">
              {reason}
            </p>
          ))}
        </div>
      )}
    </div>
  );
}
