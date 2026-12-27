// Bring to front, Bring forward, Send backward and Send to back, in the "Edit
// content" mode's block of the tools panel. Presentational.
//
// A button that is off is `aria-disabled`, never `disabled`: it would lose the
// focus while a step runs, and pressed it says why in the status line, for a
// finger that sees no tooltip. A reason that holds for all four is written
// under them.

import { useId } from 'react';
import type { RestackTo } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { OrderIcon } from '../../ui/OrderIcon';
import { orderShortcut } from './orderKeys';
import { ORDER_REFUSALS, type ContentOrder } from './useContentOrder';

const WAYS = [
  ['toFront', 'content.bringToFront'],
  ['forward', 'content.bringForward'],
  ['backward', 'content.sendBackward'],
  ['toBack', 'content.sendToBack'],
] as const satisfies readonly (readonly [RestackTo, string])[];

export function OrderControls({ order }: { readonly order: ContentOrder }) {
  const t = useT();
  const id = useId();
  const { view, restack } = order;
  if (!view) return null;
  const { off, typing } = view;
  const reasonOf = (to: RestackTo) => {
    const why = off[to];
    return why && why !== 'wait' ? t(ORDER_REFUSALS[why]) : null;
  };
  const { toFront } = off;
  const common = toFront !== 'wait' && WAYS.every(([to]) => off[to] === toFront) ? reasonOf('toFront') : null;
  const why = typing ? t('content.orderWhileTyping') : common;
  return (
    <div className="content-order" role="group" aria-label={t('content.order')} aria-describedby={why ? `${id}-why` : undefined}>
      <span className="content-order__label" aria-hidden="true">
        {t('content.order')}
      </span>
      {WAYS.map(([to, label]) => {
        const name = t(label);
        const reason = typing ? why : reasonOf(to);
        return (
          <button
            key={to}
            type="button"
            className="content-order__button"
            aria-label={name}
            title={reason ? `${name}: ${reason}` : name}
            aria-keyshortcuts={orderShortcut(to)}
            aria-disabled={off[to] ? 'true' : undefined}
            // A size still being typed keeps the focus until the click, which takes it first.
            onMouseDown={(event) => event.preventDefault()}
            onClick={(event) => {
              const button = event.currentTarget;
              restack(to);
              button.focus({ preventScroll: true });
            }}
          >
            <OrderIcon to={to} />
          </button>
        );
      })}
      {why && (
        <p id={`${id}-why`} className="content-order__why">
          {why}
        </p>
      )}
    </div>
  );
}
