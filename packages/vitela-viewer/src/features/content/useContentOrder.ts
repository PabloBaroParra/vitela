// Container of what is painted over what in the "Edit content" mode: Bring to
// front, Bring forward, Send backward and Send to back, for the group or the
// one item selected. Each is one undo step through the viewer's edit queue.
//
// The rules are the core's (`restackOffer`, `restackContent`): what a step
// forward is, what cannot be painted elsewhere and why. What is asked for and
// when is the Linux shell's (`content_edit/restack`):
//
// - Things that overlap may be in the very same place: what was selected is
//   selected again by the ids the step answers (`useItemSteps`, which records
//   the steps).
// - A way that would change nothing is not asked for: its reason is said.
// - What is still typed or picked for the text's look goes in first; if it is
//   refused the order changes all the same, and the reason is said after it.

import { useCallback, useContext, useMemo } from 'react';
import { RESTACK_REFUSALS, restackRefusal, type ContentMembers, type RestackOffer, type RestackRefusal, type RestackTo } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { EditorScopeContext } from '../document/editorScope';
import { useItemSteps, type ItemStep, type ItemStepsInput } from './useItemSteps';
import { useOrderKeys } from './useOrderKeys';

/** What the status line says once each is done. */
const DONE = {
  toFront: 'content.orderedToFront',
  forward: 'content.orderedForward',
  backward: 'content.orderedBackward',
  toBack: 'content.orderedToBack',
} as const satisfies Record<RestackTo, string>;

/** Why the items cannot go one way. */
export const ORDER_REFUSALS = {
  RestackNothingAbove: 'content.orderNothingAbove',
  RestackNothingBelow: 'content.orderNothingBelow',
  RestackAlreadyFront: 'content.orderAlreadyFront',
  RestackAlreadyBack: 'content.orderAlreadyBack',
  RestackInForm: 'content.orderInForm',
  RestackMarkedContent: 'content.orderMarked',
  RestackTextClip: 'content.orderTextClip',
  RestackSpacingOperator: 'content.orderSpacing',
} as const satisfies Record<RestackRefusal, string>;

/** What the buttons show. */
export interface OrderView {
  /** Why each way is off: a refusal, `'wait'` until it is known or while something else runs, or `null` when it is on. */
  readonly off: Readonly<Record<RestackTo, RestackRefusal | 'wait' | null>>;
  readonly typing: boolean;
}

type Ask = (pageIndex: number, members: ContentMembers) => Promise<RestackOffer | null>;

const WAIT: OrderView['off'] = { toFront: 'wait', forward: 'wait', backward: 'wait', toBack: 'wait' };
const FREE: RestackOffer = { toFront: null, forward: null, backward: null, toBack: null };

export function useContentOrder(input: ItemStepsInput) {
  const { engine, handle, typing } = input;
  const t = useT();
  const ask = useCallback<Ask>((pageIndex, members) => engine.restackOffer(handle, pageIndex, members), [engine, handle]);
  const sentences = useMemo(
    () => ({ whileTyping: t('content.orderWhileTyping'), pageChanged: t('content.orderPageChanged'), saveFirst: t('content.orderSaveFirst') }),
    [t],
  );
  const steps = useItemSteps(input, {
    of: 'order',
    ask,
    free: FREE,
    kinds: RESTACK_REFUSALS,
    sentences,
  });
  const { shown, known, run, runByControl } = steps;

  /** Sends what is selected one way. */
  const stepTo = useCallback(
    (to: RestackTo): ItemStep<RestackOffer> => {
      const worded = (refusal: RestackRefusal | null) => refusal && t(ORDER_REFUSALS[refusal]);
      return {
        edit: (page, members) => ({ kind: 'restackContent', page, members, to }),
        answered: (edited) => edited.restackedMembers,
        refusal: (offer) => worded(offer[to]),
        refused: (kind) => worded(restackRefusal(kind)),
        done: t(DONE[to]),
      };
    },
    [t],
  );
  const restackByKey = useCallback((to: RestackTo) => run(stepTo(to)), [run, stepTo]);
  const restack = useCallback((to: RestackTo) => runByControl(stepTo(to)), [runByControl, stepTo]);
  useOrderKeys(shown, restackByKey, useContext(EditorScopeContext));

  const view: OrderView | null = shown ? { off: typing ? WAIT : (known ?? WAIT), typing } : null;
  return { view, restack };
}

export type ContentOrder = ReturnType<typeof useContentOrder>;
