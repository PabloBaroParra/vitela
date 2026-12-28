// Container of cropping in the "Edit content" mode: the one image selected
// shows only a part of itself, and the rest stays in the file. Applying a crop
// is one undo step through the viewer's edit queue (`useItemSteps`).
//
// The rules are the core's (`cropOffer`, `cropImage`): what can be cropped and
// why not, how much has to stay in sight, and which side is which on a turned
// page or of a turned image. The Linux shell (`inspector/crop`) has four
// fields that each write as they are left; here a crop is begun, dragged or
// typed, and nothing is written until it is applied.
//
// - A crop begun belongs to one image of one read of its page (`signature`).
//   Anything else selected, any other step, an undo, a copy being read, text
//   being typed, an insert or a copied format being armed or the end of the mode ends it, for good
//   and with nothing written: it is never applied to another image. Beginning
//   one disarms both.
// - Applied while nothing may be asked for (a pointer is down on the page), it
//   stays as it is.
// - What is typed shows at once. What is no length, or would hide the image,
//   is put back when the field is left or the crop applied, and said; then
//   nothing is applied.
// - A save takes the page as it is: a crop not applied is no edit yet.

import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { CROP_REFUSALS, cropRefusal, type ContentMembers, type CropOffer, type CropRefusal, type CropSides } from '@vitela/core';
import { useLocale, useT } from '../../i18n/LocaleContext';
import { dragged, fits, NOTHING_HIDDEN, parseLength, sameLengths, shownLength, type CropHandle, type CropSide, type Quad } from './cropBox';
import { useItemSteps, type ItemStep, type ItemStepsInput } from './useItemSteps';

/** Why the image cannot be cropped, or not that much. */
const REFUSALS = {
  CropInline: 'content.cropInline',
  CropInForm: 'content.cropInForm',
  CropOutOfRange: 'content.cropTooMuch',
  CropCollapses: 'content.cropUnmeasured',
  CropUnmeasured: 'content.cropUnmeasured',
  /** Not the core's: it could not be asked. */
  unread: 'content.cropUnread',
} as const satisfies Record<CropRefusal | 'unread', string>;

/** What the page offers, or that it could not be read. */
type Offer = Omit<CropOffer, 'refusal'> & { readonly refusal: keyof typeof REFUSALS | null };

/** Where the question fails there is nothing to crop by: unlike the other steps, one cannot be asked for all the same. */
const UNREAD: Offer = { refusal: 'unread', hidden: NOTHING_HIDDEN, corners: null, least: 0 };

/** What a crop does, and what the controls show. */
export interface CropView {
  /** Whether a crop is begun. */
  readonly cropping: boolean;
  /** Whether Crop is off: refused, not known yet, or something else runs. */
  readonly off: boolean;
  /** Why it is, as a sentence, if it is known. */
  readonly why: string | null;
  /** Whether there is a crop to take away now. */
  readonly removable: boolean;
  /** What each field says; only while a crop is begun. */
  readonly texts: Readonly<Record<CropSide, string>> | null;
}

/** The crop begun, as the page draws it. */
export interface CropFrame {
  readonly pageIndex: number;
  readonly imageId: number;
  /** Of which image of which read it is. */
  readonly signature: string;
  readonly whole: Quad;
  readonly hidden: CropSides;
  /** The handle being dragged, or `null`. */
  readonly held: CropHandle | null;
  /** Whether some of it is hidden on the page now, and has to be drawn anew to be seen. */
  readonly partly: boolean;
}

interface Draft {
  readonly signature: string;
  readonly hidden: CropSides;
  /** The field being typed in, and what was hidden before. */
  readonly typed: { readonly side: CropSide; readonly text: string; readonly before: CropSides } | null;
  /** The handle being dragged and what was hidden before, or `null`. */
  readonly grabbed: { readonly handle: CropHandle; readonly from: CropSides } | null;
}

/** The keys the pages take while an image is cropped: any other step would be of what is not settled yet. */
const TAKEN = new Set(['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Delete', 'Backspace']);

/** What else waits for a press on a page: `armed`, an insert; `disarm` lets go of a copied format too. */
interface Inserts {
  readonly armed: boolean;
  readonly disarm: () => void;
}

export function useContentCrop(input: ItemStepsInput, { armed, disarm }: Inserts) {
  const { engine, handle, content, typing, clipboard, focusPages } = input;
  const t = useT();
  const locale = useLocale();
  const ask = useCallback(
    (pageIndex: number, { runIds, imageIds, pathIds }: ContentMembers) =>
      imageIds.length === 1 && runIds.length + pathIds.length === 0 ? engine.cropOffer(handle, pageIndex, imageIds[0]!) : Promise.resolve(null),
    [engine, handle],
  );
  const sentences = useMemo(
    () => ({ whileTyping: t('content.cropWhileTyping'), pageChanged: t('content.cropPageChanged'), saveFirst: t('content.cropSaveFirst') }),
    [t],
  );
  const { shown, current, signature, run, runByControl } = useItemSteps(input, { of: 'crop', ask, free: UNREAD, kinds: CROP_REFUSALS, sentences });
  const { held, busy, clipping, say } = clipboard;

  // Only an image, and only one, has the controls; they stay while a step on it runs.
  const alone = useRef(false);
  if (held) alone.current = held.items.length === 1 && held.items[0]!.kind === 'image';
  const image = held && alone.current ? held : null;
  const offer = image && !busy && !clipping ? current : null;
  const why = typing ? sentences.whileTyping : offer?.refusal ? t(REFUSALS[offer.refusal]) : null;
  const whole = content.active && !typing && offer?.refusal === null ? offer.corners : null;

  const [draft, setDraft] = useState<Draft | null>(null);
  // Read through a ref too: one press leaves a field and applies the crop.
  const latest = useRef<Draft | null>(null);
  const put = useCallback((next: Draft | null) => {
    latest.current = next;
    setDraft(next);
  }, []);
  const live = draft && whole && !armed && draft.signature === signature ? draft : null;
  const gone = draft !== null && live === null;
  useEffect(() => {
    // For good: it must not come back with the same image.
    if (gone) put(null);
  }, [gone, put]);
  /** The crop begun, if it is still of what is selected. */
  const begun = useCallback(() => (whole && !armed && latest.current?.signature === signature ? latest.current : null), [whole, armed, signature]);

  const start = useCallback(() => {
    if (why) return say(why);
    if (!whole || !offer || signature === null || begun()) return;
    say(null);
    disarm();
    put({ signature, hidden: offer.hidden, typed: null, grabbed: null });
  }, [why, say, whole, offer, signature, begun, disarm, put]);

  /** Hides `hidden` of the image, as a step; whether it was asked for. A crop begun is over only then. */
  const crop = useCallback(
    (hidden: CropSides, by: typeof run): boolean => {
      const worded = (refusal: Offer['refusal']) => refusal && t(REFUSALS[refusal]);
      const step: ItemStep<Offer> = {
        edit: (page, members) => ({ kind: 'cropImage', page, imageId: members.imageIds[0]!, hidden }),
        answered: (edited) => edited.croppedMembers,
        refusal: (offer) => worded(offer.refusal),
        refused: (kind) => worded(cropRefusal(kind)),
        done: t(sameLengths(hidden, NOTHING_HIDDEN) ? 'content.cropRemoved' : 'content.cropped'),
      };
      const asked = by(step);
      if (asked) put(null);
      return asked;
    },
    [t, put],
  );

  const type = useCallback(
    (side: CropSide, text: string) => {
      const now = begun();
      if (!now || !whole || !offer || now.grabbed) return;
      const before = now.typed?.side === side ? now.typed.before : now.hidden;
      const points = parseLength(text);
      const next = points === null ? before : { ...before, [side]: points };
      put({ ...now, typed: { side, text, before }, hidden: fits(whole, next, offer.least) ? next : before });
    },
    [begun, whole, offer, put],
  );
  /** Takes what is typed, or puts the field back, saying so; what is hidden then, or `null` where it was put back. */
  const settle = useCallback(
    (): CropSides | null => {
      const now = begun();
      if (!now || !whole || !offer) return null;
      const { typed } = now;
      if (!typed) return now.hidden;
      const { side, text, before } = typed;
      const points = parseLength(text);
      const next = points === null ? null : { ...before, [side]: points };
      const taken = next !== null && fits(whole, next, offer.least);
      // Said the same, it is the same: what is hidden is finer than its field.
      const hidden = taken && !sameLengths(next, before) ? next : before;
      put({ ...now, typed: null, hidden });
      if (taken) return hidden;
      say(t(points === null ? 'content.cropInvalid' : 'content.cropTooMuch'));
      return null;
    },
    [begun, whole, offer, put, say, t],
  );

  /** Applies the crop; whether it is over: not when a field had to be put back, or nothing may be asked for. */
  const apply = useCallback(
    (by: typeof run): boolean => {
      const now = begun();
      // Under a finger it would be half a drag.
      if (!now || !offer || now.grabbed) return false;
      const hidden = settle();
      if (!hidden) return false;
      if (!sameLengths(hidden, offer.hidden)) return crop(hidden, by);
      put(null);
      say(t('content.cropUnchanged'));
      return true;
    },
    [begun, offer, settle, crop, put, say, t],
  );
  const cancel = useCallback(() => {
    if (!begun()) return;
    put(null);
    say(t('content.cropCancelled'));
  }, [begun, put, say, t]);

  /** Ends a crop begun, saying nothing: what is done instead says its own. */
  const drop = useCallback(() => put(null), [put]);

  const isWhole = !offer || sameLengths(offer.hidden, NOTHING_HIDDEN);
  const remove = useCallback(() => {
    if (why) return say(why);
    if (!offer) return;
    if (isWhole) return say(t('content.cropNone'));
    crop(NOTHING_HIDDEN, runByControl);
  }, [why, say, offer, isWhole, t, crop, runByControl]);

  /** A handle is taken; whether there is a crop to drag. */
  const grab = useCallback(
    (which: CropHandle) => {
      settle();
      const now = begun();
      if (now) put({ ...now, grabbed: { handle: which, from: now.hidden } });
      return now !== null;
    },
    [settle, begun, put],
  );
  /** The handle taken is `dx, dy` points from where it was. */
  const drag = useCallback(
    (dx: number, dy: number) => {
      const now = begun();
      if (now?.grabbed && whole && offer) put({ ...now, hidden: dragged(whole, now.grabbed.from, now.grabbed.handle, dx, dy, offer.least) });
    },
    [begun, whole, offer, put],
  );
  /** The handle is let go; `back`: as if it had not been taken. */
  const letGo = useCallback(
    (back = false) => {
      const now = begun();
      if (now?.grabbed) put({ ...now, hidden: back ? now.grabbed.from : now.hidden, grabbed: null });
    },
    [begun, put],
  );

  const cropping = live !== null;
  const onKey = useCallback(
    (key: string, repeat: boolean) => {
      if (!cropping) return false;
      if (key === 'Enter') {
        // Held down, the key that began the crop would end it at once.
        if (!repeat) apply(run);
      } else if (key === 'Escape') cancel();
      else return TAKEN.has(key);
      return true;
    },
    [cropping, apply, run, cancel],
  );
  /** The same from the toolbar beside the image, which goes: the pages have the keyboard then. Not when a crop is not over. */
  const beside = useMemo(() => {
    const then = (act: () => unknown) => () => {
      if (act() !== false) focusPages();
    };
    return { start: then(start), apply: then(() => apply(run)), cancel: then(cancel) };
  }, [start, apply, run, cancel, focusPages]);

  const texts = live && {
    left: shownLength(live.hidden.left, locale),
    top: shownLength(live.hidden.top, locale),
    right: shownLength(live.hidden.right, locale),
    bottom: shownLength(live.hidden.bottom, locale),
    ...(live.typed && { [live.typed.side]: live.typed.text }),
  };
  const view: CropView | null =
    shown && alone.current ? { cropping, off: whole === null, why, removable: whole !== null && !isWhole, texts } : null;
  const frame: CropFrame | null =
    live && whole && image ? { pageIndex: image.pageIndex, imageId: image.items[0]!.id, signature: live.signature, whole, hidden: live.hidden, held: live.grabbed?.handle ?? null, partly: !isWhole } : null;
  return {
    view,
    frame,
    /** What to do, said while an image is cropped. */
    prompt: cropping ? t('content.cropPrompt') : null,
    start,
    apply: useCallback(() => apply(runByControl), [apply, runByControl]),
    cancel,
    drop,
    remove,
    type,
    settle,
    grab,
    drag,
    letGo,
    onKey,
    beside,
  };
}

export type ContentCrop = ReturnType<typeof useContentCrop>;
