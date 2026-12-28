// Mirror horizontally and vertically, Rotate 90° left and right, and the
// angle, in the "Edit content" mode's block of the tools panel.
// Presentational.
//
// As the order's (`OrderControls`), a control that is off is `aria-disabled`
// or read-only, never `disabled`: it would lose the focus while a step runs,
// and pressed it says why, for a finger that sees no tooltip.

import { useId, type MouseEvent, type ReactNode } from 'react';
import type { TransformChange } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { Icon } from '../../ui/Icon';
import { MirrorIcon } from '../../ui/MirrorIcon';
import type { ContentTransform } from './useContentTransform';

const WAYS = [
  ['content.mirrorHorizontally', { mirror: 'horizontal' }, <MirrorIcon way="horizontal" />],
  ['content.mirrorVertically', { mirror: 'vertical' }, <MirrorIcon way="vertical" />],
  ['content.rotateLeft', { turn: -90 }, <Icon name="rotate-left" />],
  ['content.rotateRight', { turn: 90 }, <Icon name="rotate-right" />],
] as const satisfies readonly (readonly [string, TransformChange, ReactNode])[];

/** What a button's click does, leaving the focus on it (a press alone moves it nowhere). */
const pressing = (act: () => void) => ({
  onMouseDown: (event: MouseEvent) => event.preventDefault(),
  onClick: (event: MouseEvent<HTMLButtonElement>) => {
    const button = event.currentTarget;
    act();
    button.focus({ preventScroll: true });
  },
});

export function TransformControls({ editing }: { readonly editing: ContentTransform }) {
  const t = useT();
  const id = useId();
  const { view, transform, typeAngle, cancelAngle, applyAngle } = editing;
  if (!view) return null;
  const { off, why, absolute, angle, editable, oblique } = view;
  const note = why ?? (oblique ? t('content.obliqueKeeps') : null);
  return (
    <div className="content-transform" role="group" aria-label={t('content.transform')} aria-describedby={note ? `${id}-why` : undefined}>
      <div className="content-transform__row">
        <span className="content-transform__label" aria-hidden="true">
          {t('content.transform')}
        </span>
        {WAYS.map(([label, change, icon]) => (
          <button
            key={label}
            type="button"
            className="content-transform__button"
            aria-label={t(label)}
            title={why ? `${t(label)}: ${why}` : t(label)}
            aria-disabled={off ? 'true' : undefined}
            {...pressing(() => transform(change))}
          >
            {icon}
          </button>
        ))}
      </div>
      <div className="content-transform__row">
        <label className="content-transform__label" htmlFor={`${id}-angle`}>
          {t(absolute ? 'content.angle' : 'content.rotateBy')}
        </label>
        <input
          id={`${id}-angle`}
          // Not `inputMode="decimal"`: a phone's number pad has no minus sign.
          type="text"
          autoComplete="off"
          aria-label={t(absolute ? 'content.angleName' : 'content.rotateByName')}
          value={angle}
          readOnly={!editable}
          onChange={(event) => typeAngle(event.currentTarget.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter') applyAngle();
            else if (event.key === 'Escape') cancelAngle();
            else return;
            event.preventDefault();
          }}
        />
        <span aria-hidden="true">°</span>
        <button type="button" aria-label={t('content.applyAngleName')} aria-disabled={editable ? undefined : 'true'} {...pressing(applyAngle)}>
          {t('content.applyAngle')}
        </button>
      </div>
      {note && (
        <p id={`${id}-why`} className="content-transform__why">
          {note}
        </p>
      )}
    </div>
  );
}
