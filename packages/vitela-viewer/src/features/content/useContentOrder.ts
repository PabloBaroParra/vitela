// Container of what is painted over what in the "Edit content" mode: Bring to
// front, Bring forward, Send backward and Send to back, for the group or the
// one item selected. Each is one undo step through the viewer's edit queue.
//
// The rules are the core's (`restackOffer`, `restackContent`): what a step
// forward is, what cannot be painted elsewhere and why. What is asked for and
// when is the Linux shell's (`content_edit/restack`):
//
// - Things that overlap may be in the very same place: what was selected is
//   selected again by the ids the step answers, never by its place. They are
//   kept in the `OrderRow` of the steps asked for in a row, which also names the
//   items for a step asked for before the page is read again: each quick press
//   is a step of its own, on the same items. A step whose page is no longer
//   the one those ids are for (an undo went in between) is refused.
// - A way that would change nothing is not asked for: its reason is said.
//   Where that is not known beforehand, the core's answer to the step is.
// - What is still typed or picked for the text's look goes in first; if it is
//   refused the order changes all the same, and the reason is said after it.
// - While something else runs, a copy is read, text is being typed or the
//   pointer is down on the content, nothing is asked.

import { useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import {
  RESTACK_REFUSALS,
  restackRefusal,
  SAVE_FIRST,
  type ContentItem,
  type DocumentHandle,
  type Engine,
  type RestackOffer,
  type RestackRefusal,
  type RestackTo,
} from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { EditorScopeContext } from '../document/editorScope';
import { changed, type ContentQueue } from './contentEdits';
import { membersOf, type Answered, type AnswerSlot } from './selection';
import { keyOf, signatureOf } from './textLineage';
import type { ContentClipboard } from './useContentClipboard';
import type { ContentGroupState } from './useContentGroup';
import type { ContentMode } from './useContentMode';
import { useContentPress } from './useContentPress';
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

const SHOWN_HERE = [...RESTACK_REFUSALS, SAVE_FIRST];

/** The steps asked for in a row, on the same items. */
export interface OrderRow {
  readonly pageIndex: number;
  /** The items as they were selected for the first step. */
  readonly items: readonly ContentItem[];
  readonly grouped: boolean;
  /** What the items are called after the last step that went in. */
  readonly names: { current: Answered | null };
  /** `touches` when the first was asked for: another press on the pages ends it. */
  readonly pressed: number;
  /** The `signatureOf` they had then: the ways read for it are shown while the steps run. */
  readonly from: string;
  /** Whether they have all ended, and only what the items can do now is still to be read: what runs then is no step of the order. */
  readonly over?: boolean;
}

interface ContentOrderInput {
  readonly engine: Engine;
  readonly handle: DocumentHandle;
  readonly content: ContentMode;
  readonly group: ContentGroupState;
  readonly queue: ContentQueue;
  readonly clipboard: ContentClipboard;
  /** Whether a run, a paragraph or a new line is being typed. */
  readonly typing: boolean;
  /** Takes what is still typed or picked for the text's look; answers where that leaves its new names. */
  readonly commitLook: () => AnswerSlot | null;
  /** Why something `commitLook` last took was refused, or `null`. */
  readonly lookRefused: () => Promise<string | null>;
  /** Gives the keyboard back to the pages. */
  readonly focusPages: () => void;
  /** The steps last asked for, until what the items can do after them is read: the caller's, for what has to wait for them. */
  readonly row: OrderRow | null;
  readonly setRow: (row: OrderRow | null) => void;
}

/** What the buttons show. */
export interface OrderView {
  /** Why each way is off: a refusal, `'wait'` until it is known or while something else runs, or `null` when it is on. */
  readonly off: Readonly<Record<RestackTo, RestackRefusal | 'wait' | null>>;
  readonly typing: boolean;
}

const WAIT: OrderView['off'] = { toFront: 'wait', forward: 'wait', backward: 'wait', toBack: 'wait' };
const FREE: RestackOffer = { toFront: null, forward: null, backward: null, toBack: null };

export function useContentOrder({ engine, handle, content, group, queue, clipboard, typing, commitLook, lookRefused, focusPages, row, setRow }: ContentOrderInput) {
  const t = useT();
  const { active, keyAt, follow, followAnswered: followOne } = content;
  const { followAnswered: followGroup } = group;
  const { apply, notify } = queue;
  const { held, busy, clipping, say, touches } = clipboard;

  // Which ways it can go, read once per selection and read of its page.
  const heldKey = held ? keyAt(held.pageIndex) : undefined;
  const members = useMemo(() => (held ? membersOf(held.items) : null), [held?.items, held?.items[0]]);
  const signature = held && members && heldKey !== undefined ? signatureOf({ pageIndex: held.pageIndex, key: heldKey, members }) : null;
  const pageIndex = held?.pageIndex;
  const [read, setRead] = useState<{ readonly signature: string; readonly offer: RestackOffer } | null>(null);
  const ready = signature !== null && read?.signature === signature;
  useEffect(() => {
    if (!active || busy || ready || signature === null || !members || pageIndex === undefined) return;
    let live = true;
    // Where it cannot be told every way is offered: the core decides when the step is asked for.
    const land = (offer: RestackOffer | null) => live && setRead({ signature, offer: offer ?? FREE });
    engine.restackOffer(handle, pageIndex, members).then(land, () => land(null));
    return () => {
      live = false;
    };
    // The signature says which members, of which read.
  }, [engine, handle, active, busy, ready, signature]);

  // Read through a ref too: of two presses in one render, the second is the chain's.
  const chain = useRef<OrderRow | null>(null);
  useEffect(() => {
    if (!row || busy) return;
    // What is selected has its new names: the next step starts from them.
    chain.current = null;
    if (!held || ready) setRow(null);
    else if (!row.over) setRow({ ...row, over: true });
  }, [row, busy, held, ready, setRow]);

  const press = useContentPress(active);
  const send = useCallback(
    (steps: OrderRow, to: RestackTo, after: AnswerSlot | null, before: Promise<string | null> | null) => {
      const { names, pageIndex, items, grouped, pressed } = steps;
      if (grouped) {
        followGroup(pageIndex, names);
        // Nothing single is selected; a press meanwhile is followed from here.
        follow(pageIndex, items[0]!.rect, null);
      } else followOne(pageIndex, items[0]!, names);
      void apply(
        (session) => {
          // What the text is called once its look has gone in.
          if (after) names.current = after.current;
          const now = names.current;
          if (!now || keyOf(session, pageIndex) !== now.key) throw new Error(t('content.orderPageChanged'));
          return { kind: 'restackContent', page: pageIndex, members: now.members, to };
        },
        SHOWN_HERE,
        (edited) => {
          const key = keyOf(edited, pageIndex);
          const members = edited.restackedMembers;
          names.current = key !== null && members ? { key, members } : null;
        },
      ).then(async (outcome) => {
        const kind = kindOf(outcome);
        if (kind === SAVE_FIRST) return notify(t('content.orderSaveFirst'));
        // The step hid what was said before it.
        const why = changed(outcome) || restackRefusal(kind) ? await before : null;
        if (why) notify(why);
        // Said of what is no longer selected, it would mislead.
        if (touches() !== pressed) return;
        const refusal = restackRefusal(kind);
        if (refusal) say(t(ORDER_REFUSALS[refusal]));
        else if (changed(outcome)) say(t(DONE[to]));
      });
    },
    [followGroup, follow, followOne, apply, notify, touches, say, t],
  );

  /** Sends what is selected one way, or says why not. */
  const restack = useCallback(
    (to: RestackTo) => {
      if (!active || clipping || press.onContent()) return;
      if (typing) return say(t('content.orderWhileTyping'));
      if (chain.current?.pressed === touches()) return send(chain.current, to, null, null);
      if (busy || !held || !members || heldKey === undefined || signature === null) return;
      // A press before the answer is there is not lost: the step itself says it then.
      const refusal = ready && read ? read.offer[to] : null;
      if (refusal) return say(t(ORDER_REFUSALS[refusal]));
      const after = commitLook();
      const { pageIndex, items, grouped } = held;
      chain.current = { pageIndex, items, grouped, names: { current: { key: heldKey, members } }, pressed: touches(), from: signature };
      setRow(chain.current);
      send(chain.current, to, after, lookRefused());
    },
    [active, clipping, press, typing, say, t, touches, send, busy, held, members, heldKey, signature, ready, read, commitLook, lookRefused, setRow],
  );

  // The buttons stay while a step runs, so the focus does: what was selected
  // is on its way back.
  const mounted = useRef(false);
  const shown = active && (held !== null || (busy && mounted.current));
  useLayoutEffect(() => {
    mounted.current = shown;
  });
  useOrderKeys(shown, restack, useContext(EditorScopeContext));

  /** Whether one of the buttons was used since they are there. */
  const used = useRef(false);
  const restackByButton = useCallback(
    (to: RestackTo) => {
      used.current = true;
      restack(to);
    },
    [restack],
  );
  useEffect(() => {
    if (shown || !used.current) return;
    used.current = false;
    // Gone with the selection (an undo), they leave the focus nowhere.
    if (active && (!document.activeElement || document.activeElement === document.body)) focusPages();
  }, [shown, active, focusPages]);

  // While the steps of a row run the ways shown are the ones read before them, and any may be
  // asked for. Never those of another selection: not once something else was pressed, or is selected.
  const named = row?.names.current;
  const same = signature === null || signature === row?.from || (!!named && signature === signatureOf({ ...named, pageIndex: row.pageIndex }));
  const carried = row !== null && !(row.over && busy) && same && row.pressed === touches() && read?.signature === row.from;
  const known = read && !clipping && (carried || (ready && !busy)) ? read.offer : null;
  const view: OrderView | null = shown ? { off: typing ? WAIT : (known ?? WAIT), typing } : null;
  return { view, restack: restackByButton };
}

export type ContentOrder = ReturnType<typeof useContentOrder>;

/** The kind of the error a step was refused with, if any. */
function kindOf(outcome: unknown): string | null {
  const kind = typeof outcome === 'object' && outcome !== null ? (outcome as { kind?: unknown }).kind : null;
  return typeof kind === 'string' ? kind : null;
}
