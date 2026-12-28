// Container of the place and the size of what is selected in the "Edit
// content" mode: four fields in points and two buttons that centre it on the
// page. Each is one undo step through the viewer's edit queue
// (`useItemSteps`), the very edit a drag or a handle asks for.
//
// What they mean is the Linux shell's (`itemFrame`): the top left corner of
// the box as the page is seen, several items by the box around them. All of
// it moves; only an image or a shape alone is resized, from that corner, an
// image in proportion unless that is let go. An image that leans always is:
// any other proportions would slant it.
//
// - A value goes in on Enter and when its field is left, as Linux does; so
//   does whatever else takes what is still typed first (`commit`). It is for
//   what was selected as it was typed, never for anything else.
// - What is asked for in a row is worked out when its turn comes, from where
//   the step before left the items; meanwhile the fields show where they are
//   going.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { ContentItem, PageRect, PageSize } from '@vitela/core';
import { useLocale, useT } from '../../i18n/LocaleContext';
import { shownLength } from './cropBox';
import { boxOf, centredBox, editedBox, FRAME_FIELDS, frameEdit, MAX_SIDE_PT, minSide, movedItems, refusalOf, type CentreWay, type FrameField, type FrameKind } from './itemFrame';
import { isFlat } from './paths';
import type { AnswerSlot } from './selection';
import { parseSigned } from './turnAngle';
import { useItemSteps, type ItemStep, type ItemStepsInput } from './useItemSteps';

/** Nothing is asked of the page: where a thing is can always be changed, or the core says why not when it is. */
type Offer = Record<string, never>;
const FREE: Offer = {};
const ask = async () => FREE;
const NO_KINDS: readonly string[] = [];
const TAKEN = Promise.resolve(null);

/** What the controls show. */
export interface FrameView {
  readonly fields: Readonly<Record<FrameField, { readonly text: string; readonly editable: boolean }>>;
  /** Whether the sides keep their proportion; `null` where there is none to keep. */
  readonly keep: boolean | null;
  /** Whether that may be changed now. */
  readonly canKeep: boolean;
  /** Whether it may not because the image leans. */
  readonly oblique: boolean;
  /** Whether the buttons are off: not known yet, or something else runs. */
  readonly off: boolean;
  /** Why nothing may be done, as a sentence, if it is known. */
  readonly why: string | null;
}

/** What the fields are about. */
interface Subject {
  readonly pageIndex: number;
  readonly items: readonly ContentItem[];
  readonly grouped: boolean;
}

interface Draft {
  /** Which selection it was typed for. */
  readonly of: number;
  readonly field: FrameField;
  readonly text: string;
}

/** `leans`: whether the one image selected does, `null` until that is known (`useContentTransform`). */
export function useItemFrame(input: ItemStepsInput, pages: readonly PageSize[], leans: boolean | null) {
  const { content, queue, clipboard, typing } = input;
  const t = useT();
  const locale = useLocale();
  const sentences = useMemo(
    () => ({ whileTyping: t('content.frameWhileTyping'), pageChanged: t('content.framePageChanged'), saveFirst: t('content.frameSaveFirst') }),
    [t],
  );
  const { shown, known, signature, carried, runByControl, names, refusedReason } = useItemSteps(input, { of: 'frame', ask, free: FREE, kinds: NO_KINDS, sentences });
  const { held, say } = clipboard;
  const { notify } = queue;

  // The selection keeps its number through the steps asked for here, whatever it is called after them.
  const identity = useRef({ signature, number: 0 });
  if (signature !== null && signature !== identity.current.signature) {
    identity.current = { signature, number: identity.current.number + (carried ? 0 : 1) };
  }
  const of = identity.current.number;

  /** Where what was asked for leaves the items, shown until they are read there. */
  const [going, setGoing] = useState<readonly ContentItem[] | null>(null);
  const last = useRef<Subject | null>(null);
  if (held) last.current = held;
  const subject = last.current && carried && going ? { ...last.current, items: going } : last.current;
  /** Read through a ref too: of two presses in one render, the second starts from the first. */
  const at = useRef(subject);
  useLayoutEffect(() => {
    at.current = subject;
  });

  // An image squashed by one typed side is almost never wanted; a shape often is.
  const [keeps, setKeeps] = useState({ image: true, path: false });
  const kind: FrameKind | null = subject && (subject.grouped || subject.items.length !== 1 ? 'group' : subject.items[0]!.kind);
  const resizes = kind === 'image' || kind === 'path';
  // Not read again while a step runs, it is what it was: no step here changes it.
  const told = useRef({ of, leans });
  if (leans !== null || told.current.of !== of) told.current = { of, leans };
  const isTold = kind === 'path' || told.current.leans !== null;
  const oblique = kind === 'image' && !!told.current.leans;
  const keep = resizes && (oblique || keeps[kind]);

  const [draft, setDraft] = useState<Draft | null>(null);
  // Read through a ref too: Enter, and the focus leaving, may come in one render.
  const latest = useRef<Draft | null>(null);
  const put = useCallback((next: Draft | null) => {
    latest.current = next;
    setDraft(next);
  }, []);

  /** Why what was last taken was refused, for what is asked for right after. */
  const outcome = useRef<Promise<string | null>>(TAKEN);
  const refuse = useCallback(
    (why: string) => {
      outcome.current = Promise.resolve(why);
      notify(why);
      return null;
    },
    [notify],
  );
  /** Asks for the box `wish` makes of the one there is; where that leaves the new names, or `null` when it was not asked for. */
  const send = useCallback(
    (wish: (was: PageRect) => PageRect, done: string, leaving: boolean, earlier?: Promise<string | null>): AnswerSlot | null => {
      const from = at.current;
      const was = from && boxOf(from.items);
      const page = from && pages[from.pageIndex];
      if (!was || !page || !kind) return null;
      const wrong = refusalOf(kind, was, wish(was), page);
      if (wrong) {
        put(null);
        const range = { min: shownLength(minSide(kind), locale), max: shownLength(MAX_SIDE_PT, locale) };
        return refuse(wrong === 'size' ? t('content.frameOutOfRange', range) : t('content.frameOffPage'));
      }
      const placed = (items: readonly ContentItem[]) => movedItems(items, wish(boxOf(items) ?? was));
      const step: ItemStep<Offer> = {
        edit: (pageIndex, members, items) => frameEdit(pageIndex, members, items, from.grouped, wish(boxOf(items) ?? was)),
        placed,
        refusal: () => null,
        refused: () => null,
        done,
        earlier,
      };
      if (!runByControl(step, leaving)) return null;
      put(null);
      outcome.current = refusedReason();
      const items = placed(from.items);
      at.current = { ...from, items };
      setGoing(items);
      return names();
    },
    [pages, kind, locale, t, put, refuse, runByControl, refusedReason, names],
  );

  /** Takes what is typed, if anything, or puts its field back, saying why. Answers as `send`. */
  const commit = useCallback((): AnswerSlot | null => {
    outcome.current = TAKEN;
    const { current: typed } = latest;
    const box = at.current && boxOf(at.current.items);
    if (!typed || !box || typed.of !== of) return null;
    const { field, text } = typed;
    const value = parseSigned(text);
    if (value === null) {
      put(null);
      return refuse(t('content.frameInvalid'));
    }
    // Typed as it reads, it is there: the box is finer than its field.
    if (shownLength(value, locale) === shownLength(box[field], locale)) {
      put(null);
      return null;
    }
    const isSize = field === 'width' || field === 'height';
    return send((was) => editedBox(was, field, value, keep), t(isSize ? 'content.frameResized' : 'content.frameMoved'), true);
  }, [of, put, refuse, t, locale, send, keep]);

  // The mode turned off takes it too, by what was selected until then.
  const commitLast = useRef(commit);
  useLayoutEffect(() => {
    if (content.active) commitLast.current = commit;
  });
  useEffect(() => {
    if (!content.active) commitLast.current();
  }, [content.active]);
  const gone = draft !== null && (draft.of !== of || !shown);
  useEffect(() => {
    // For good: it must not come back with the same item.
    if (gone) put(null);
  }, [gone, put]);

  const isEditable = known !== null && !typing;
  const center = useCallback(
    (way: CentreWay) => {
      commit();
      const { current: earlier } = outcome;
      const from = at.current;
      const box = from && boxOf(from.items);
      const page = from && pages[from.pageIndex];
      if (!box || !page) return;
      if (!typing && !centredBox(box, way, page)) return say(t('content.alreadyCentered'));
      send((was) => centredBox(was, way, page) ?? was, t(way === 'horizontal' ? 'content.centeredHorizontally' : 'content.centeredVertically'), false, earlier);
    },
    [commit, pages, typing, say, t, send],
  );

  const box = subject && boxOf(subject.items);
  const canKeep = isEditable && isTold && !oblique;
  let view: FrameView | null = null;
  if (shown && box) {
    const viewOf = (field: FrameField) => {
      const isSize = field === 'width' || field === 'height';
      const text = draft && !gone && draft.field === field ? draft.text : shownLength(box[field], locale);
      return { text, editable: isEditable && (!isSize || (resizes && isTold && !isFlat(box[field]))) };
    };
    const fields = Object.fromEntries(FRAME_FIELDS.map((field) => [field, viewOf(field)])) as FrameView['fields'];
    const hasProportion = resizes && !isFlat(box.width) && !isFlat(box.height);
    view = { fields, keep: hasProportion ? keep : null, canKeep, oblique, off: !isEditable, why: typing ? sentences.whileTyping : null };
  }
  return {
    view,
    type: (field: FrameField, text: string) => {
      if (view?.fields[field].editable) put({ of, field, text });
    },
    /** Puts back the field being typed in. */
    cancel: useCallback(() => put(null), [put]),
    commit,
    center,
    setKeep: (on: boolean) => {
      if (!canKeep || !resizes) return;
      // What is typed is for how it was until now.
      commit();
      setKeeps((now) => ({ ...now, [kind]: on }));
    },
    /** Why what `commit` last took was refused, once it is known, or `null`. */
    refusedReason: useCallback(() => outcome.current, []),
  };
}

export type ItemFrame = ReturnType<typeof useItemFrame>;
