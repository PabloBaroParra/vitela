// How the selected text looks, in the "Edit content" mode's block of the tools
// panel: its size, its letter spacing and its colour, and how the lines of a whole paragraph are
// arranged (`LinesControls`). Presentational.
//
// A control that may not be used now is `aria-disabled` or read-only, never
// `disabled`: it would lose the focus while a change runs. Why it may not is
// said under them.

import { useEffect, useId, useRef, type CSSProperties } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { PALETTE } from '../annotations/drawing';
import { colorCss, sameColor } from '../annotations/geometry';
import { keepField } from './keepField';
import { LinesControls } from './LinesControls';
import { PointsField } from './PointsField';
import { hexOf, rgbOf } from './textLook';
import { refusalText } from './textRefusals';
import type { TextLookEditing } from './useTextLook';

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

  const { look, size, letters, canColor, lines } = view;
  const color = look && typeof look.color === 'object' ? look.color : null;
  const colorText = color ? hexOf(color).toUpperCase() : look ? t(look.color === 'mixed' ? 'content.mixed' : 'content.unknown') : '';
  const reasons = view.typing ? [t('content.lookWhileTyping')] : view.refusals.map((refusal) => refusalText(refusal, t));
  const hint = lines?.needsWhole && !view.typing ? t('content.linesNeedWhole') : null;
  const whyId = reasons.length > 0 || hint ? `${id}-why` : undefined;
  const off = (can: boolean) => (can ? undefined : 'true');
  return (
    <div className="text-look" role="group" aria-label={t('content.look')} aria-describedby={whyId} {...keepField('.content-frame')}>
      {view.whole !== null && (
        // Its room is kept once the text is part of no paragraph: what is under it may be under a finger.
        <label className="text-look__whole" style={view.whole === 'gone' ? { visibility: 'hidden' } : undefined}>
          <input type="checkbox" checked={view.whole === true} aria-disabled={off(view.canWhole)} onChange={(event) => editing.setWhole(event.currentTarget.checked)} />
          {t('content.wholeParagraph')}
        </label>
      )}
      <PointsField
        className="text-look__size"
        editing={editing}
        field="size"
        view={size}
        caption={t('content.size')}
        name={t('content.sizeName')}
        less={t('content.sizeDown')}
        more={t('content.sizeUp')}
        placeholder={look?.size === 'mixed' ? t('content.mixed') : undefined}
      />
      <PointsField
        className="text-look__letters"
        editing={editing}
        field="letters"
        view={letters}
        caption={t('content.letters')}
        name={t('content.lettersName')}
        less={t('content.lettersDown')}
        more={t('content.lettersUp')}
        placeholder={look?.letters === 'mixed' ? t('content.mixed') : undefined}
        signed
      />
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
      {lines && <LinesControls view={lines} editing={editing} whyId={whyId} />}
      {whyId && (
        <div id={whyId}>
          {reasons.map((reason) => (
            <p key={reason} className="text-look__why">
              {reason}
            </p>
          ))}
          {hint && (
            // While the box may not be ticked nobody is told to, and its room is kept.
            <p className="text-look__why" style={view.canWhole ? undefined : { visibility: 'hidden' }}>
              {hint}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
