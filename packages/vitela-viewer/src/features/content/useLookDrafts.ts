// The size being typed and the colour being picked for the selected text,
// until they go in (`useTextLook` records them): each held with the text it
// is for, so it reaches that one whatever is pressed next.
//
// - A size goes in on Enter, when the field is left or by a step, never while
//   it is typed. Steps pressed while a change runs add up and go as one.
// - A colour dragged about in the browser's picker is one step: a picker says
//   it changed once or many times, depending on the browser, so the step
//   waits for it to rest, or to be left. A palette colour chosen meanwhile
//   takes its place.

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { Rgb, TextStyleChange } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import type { For, Lineage } from './textLineage';
import { parseSize, sameLook, stepSize, type TextLook } from './textLook';

/** How long the browser's picker must rest before its colour goes in. */
const PICKER_REST_MS = 300;

interface LookDraftsInput {
  /** What a value given now is for. */
  readonly target: For | null;
  /** The text the controls show, and how it looks. */
  readonly subject: Lineage | null;
  readonly look: TextLook | null;
  readonly canSize: boolean;
  readonly canColor: boolean;
  /** Whether a step runs, or its text is being found again. */
  readonly busy: boolean;
  /** Whether what runs lets no change be asked for behind it. */
  readonly blocked: boolean;
  readonly submit: (of: For, change: TextStyleChange) => void;
  readonly notify: (message: string) => void;
}

/** A value held for what it is for: in a ref too, for what asks outside a render. */
function useHeldValue<T>() {
  const [shown, setShown] = useState<(For & T) | null>(null);
  const now = useRef(shown);
  const hold = useCallback((next: (For & T) | null) => {
    now.current = next;
    setShown(next);
  }, []);
  return { shown, now, hold };
}

export function useLookDrafts({ target, subject, look, canSize, canColor, busy, blocked, submit, notify }: LookDraftsInput) {
  const t = useT();
  const { shown: draft, now: draftNow, hold: holdDraft } = useHeldValue<{ readonly text: string }>();
  const { shown: picked, now: pickedNow, hold: holdPicked } = useHeldValue<{ readonly color: Rgb }>();
  /** Whether the size goes in as soon as nothing runs. */
  const due = useRef(false);
  const resting = useRef<ReturnType<typeof setTimeout> | null>(null);
  const stopResting = useCallback(() => {
    if (resting.current) clearTimeout(resting.current);
    resting.current = null;
  }, []);
  useEffect(() => stopResting, [stopResting]);

  /** Asks for `change`, unless the text looks so already. */
  const give = (of: For, change: TextStyleChange) => {
    if (of.lineage === subject && look && sameLook(look, change)) return;
    submit(of, change);
  };

  const type = (text: string) => {
    if (canSize && target) holdDraft({ ...target, text });
  };
  /** Takes what is typed, if anything: at once, or once what runs has ended. */
  const commitSize = () => {
    const typed = draftNow.current;
    if (!typed) return;
    if (blocked) {
      due.current = true;
      return;
    }
    due.current = false;
    holdDraft(null);
    const sizePt = parseSize(typed.text);
    if (sizePt === null) return notify(t('content.sizeInvalid'));
    give(typed, { sizePt });
  };
  const step = (by: number) => {
    if (!canSize || !target) return;
    const from = (draftNow.current && parseSize(draftNow.current.text)) ?? look?.size;
    if (typeof from !== 'number') return;
    holdDraft({ ...target, text: String(stepSize(from, by)) });
    if (busy) due.current = true;
    else commitSize();
  };
  const cancelSize = () => {
    due.current = false;
    holdDraft(null);
  };

  /** Takes a palette colour, instead of one still held from the picker. */
  const choose = (color: Rgb) => {
    if (!canColor || !target) return;
    stopResting();
    holdPicked(null);
    give(target, { color });
  };
  const pick = (color: Rgb) => {
    if (canColor && target) holdPicked({ ...target, color });
  };
  const commitPicked = () => {
    stopResting();
    const of = pickedNow.current;
    if (!of || blocked) return;
    holdPicked(null);
    give(of, { color: of.color });
  };

  // Read through a ref: what asks for them later sees what holds then.
  const commits = useRef({ commitSize, commitPicked });
  useLayoutEffect(() => {
    commits.current = { commitSize, commitPicked };
  });
  /** Lets the picked colour go in once the picker rests. */
  const settlePicked = useCallback(() => {
    stopResting();
    resting.current = setTimeout(() => commits.current.commitPicked(), PICKER_REST_MS);
  }, [stopResting]);
  /** Takes the size typed and the colour picked, if any. */
  const commitDrafts = useCallback(() => {
    commits.current.commitSize();
    commits.current.commitPicked();
  }, []);
  useEffect(() => {
    if (busy) return;
    if (due.current) commits.current.commitSize();
    // A picker that rested while something else ran.
    if (pickedNow.current && resting.current === null) settlePicked();
  }, [busy, settlePicked, pickedNow]);

  return { draft, picked, type, commitSize, cancelSize, step, choose, pick, commitPicked, settlePicked, commitDrafts };
}
