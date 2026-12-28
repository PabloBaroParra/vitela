// Container of mirroring and turning in the "Edit content" mode: the images
// and shapes selected, one or several, about the middle of them all. Each is
// one undo step through the viewer's edit queue (`useItemSteps`).
//
// The rules are the core's (`transformOffer`, `transformContent`): what can be
// turned and why not, and what left, right and clockwise are on a turned page.
// The angle field is the Linux shell's (`inspector/angle.rs`): one image has
// an angle, and what is typed is where it goes; a shape is only its points and
// several items have an angle each, so there it is how far they turn, and it
// goes back to 0. Unlike there, leaving the field turns nothing: Enter or its
// button does, a tap elsewhere must not.

import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  TRANSFORM_REFUSALS,
  transformRefusal,
  type ContentMembers,
  type TransformChange,
  type TransformOffer,
  type TransformRefusal,
} from '@vitela/core';
import { useLocale, useT } from '../../i18n/LocaleContext';
import { parseAngle, shownAngle } from './turnAngle';
import { useItemSteps, type ItemStep, type ItemStepsInput } from './useItemSteps';

/** Why the items cannot be mirrored or turned. */
const REFUSALS = {
  TransformText: 'content.transformText',
  TransformDrawnAgain: 'content.transformDrawnAgain',
  TransformCollapses: 'content.transformCollapses',
  TransformUnmeasured: 'content.transformUnmeasured',
} as const satisfies Record<TransformRefusal, string>;

const FREE: TransformOffer = { refusal: null, angle: null, oblique: false };

/** What the controls show. */
export interface TransformView {
  /** Whether the buttons are off: refused, not known yet, or something else runs. */
  readonly off: boolean;
  /** Why they are, as a sentence, if it is known. */
  readonly why: string | null;
  /** Whether the field is the angle one image is at, or how far to turn. */
  readonly absolute: boolean;
  readonly angle: string;
  /** Whether an angle can be typed now. */
  readonly editable: boolean;
  /** Whether it is an image that leans, which keeps its proportions. */
  readonly oblique: boolean;
}

/** What is typed in the field, for which items; `sent` once it was asked for. */
interface Draft {
  readonly signature: string;
  readonly text: string;
  readonly sent: boolean;
}

export function useContentTransform(input: ItemStepsInput) {
  const { engine, handle, typing, clipboard } = input;
  const t = useT();
  const locale = useLocale();
  const ask = useCallback((pageIndex: number, members: ContentMembers) => engine.transformOffer(handle, pageIndex, members), [engine, handle]);
  const sentences = useMemo(
    () => ({ whileTyping: t('content.transformWhileTyping'), pageChanged: t('content.transformPageChanged'), saveFirst: t('content.transformSaveFirst') }),
    [t],
  );
  const steps = useItemSteps(input, {
    of: 'transform',
    ask,
    free: FREE,
    kinds: TRANSFORM_REFUSALS,
    sentences,
  });
  const { shown, known, current, signature, carried, runByControl } = steps;
  const { held, busy, clipping, say } = clipboard;

  const [draft, setDraft] = useState<Draft | null>(null);
  const why = typing ? sentences.whileTyping : known?.refusal ? t(REFUSALS[known.refusal]) : null;
  const editable = current !== null && !busy && !clipping && !typing && current.refusal === null;
  const typed = draft && (draft.sent ? carried : draft.signature === signature) ? draft.text : null;
  const gone = draft !== null && typed === null;
  useEffect(() => {
    // For good: it must not come back with the same item.
    if (gone) setDraft(null);
  }, [gone]);

  /** Mirrors or turns what is selected. */
  const transform = useCallback(
    (change: TransformChange) => {
      const worded = (refusal: TransformRefusal | null) => refusal && t(REFUSALS[refusal]);
      const step: ItemStep<TransformOffer> = {
        edit: (page, members) => ({ kind: 'transformContent', page, members, change }),
        answered: (edited) => edited.transformedMembers,
        refusal: (offer) => worded(offer.refusal),
        refused: (kind) => worded(transformRefusal(kind)),
        done: t('turn' in change ? 'content.rotated' : change.mirror === 'horizontal' ? 'content.mirroredHorizontally' : 'content.mirroredVertically'),
      };
      setDraft(null);
      runByControl(step);
    },
    [t, runByControl],
  );
  const typeAngle = useCallback(
    (text: string) => {
      if (editable && signature !== null) setDraft({ signature, text, sent: false });
    },
    [editable, signature],
  );
  const cancelAngle = useCallback(() => setDraft((now) => (now?.sent ? now : null)), []);
  const applyAngle = useCallback(() => {
    if (!editable) return why === null ? undefined : say(why);
    if (typed === null) return;
    const to = parseAngle(typed);
    setDraft(null);
    if (to === null) return say(t('content.angleInvalid'));
    const at = current.angle ?? 0;
    const by = (to - at) % 360;
    if (shownAngle(to, locale) === shownAngle(at, locale) || by === 0) return;
    transform({ turn: by });
    setDraft({ signature: signature!, text: typed, sent: true });
  }, [editable, why, say, typed, t, current, locale, transform, signature]);

  const alone = held?.items.length === 1 && held.items[0]!.kind === 'image';
  const at = known && (known.angle ?? 0);
  const view: TransformView | null = shown
    ? {
        off: typing || known === null || known.refusal !== null,
        why,
        absolute: known ? known.angle !== null : alone,
        angle: typed ?? (at === null ? '' : shownAngle(at, locale)),
        editable,
        oblique: known?.oblique ?? false,
      }
    : null;
  return {
    view,
    transform,
    typeAngle,
    cancelAngle,
    applyAngle,
    /** Whether the one image selected leans; `null` until it is known. */
    oblique: current && current.oblique,
  };
}

export type ContentTransform = ReturnType<typeof useContentTransform>;
