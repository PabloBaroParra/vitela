// The numbers being typed and the colour being picked for the selected text,
// until they go in (`useTextLook` records them): each held with the text it
// is for, so it reaches that one whatever is pressed next.
//
// - A number (`LookField`: the size, the letter spacing, the line spacing)
//   goes in on Enter, when its field is left or by a step, never while it is
//   typed. Steps pressed while a change runs add up and go as one, also from
//   a value that change leaves only the core to know (a size scales the line
//   spacing): they start then from what it is at their turn. The one
//   the field shows, once read, is asked for by Enter alone, and only does
//   something to uneven lines: they show their average, and entered it evens
//   them.
// - A colour dragged about in the browser's picker is one step: a picker says
//   it changed once or many times, depending on the browser, so the step
//   waits for it to rest, or to be left. A palette colour chosen meanwhile
//   takes its place.
// - What the text looks like while a change runs is a guess: a value given
//   then goes in as a step, which finds at its turn whether it is there. So
//   does a size or a letter spacing typed the same as the guess, however its
//   field is left; a line spacing the same as it only by Enter, since left
//   it may be the average of uneven lines.
// - An alignment is one press, after everything still held. A number refused
//   just before it stops nothing, and why is still said after it.

import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { Rgb, TextAlignment } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import type { For, Lineage } from './textLineage';
import { FIELD_ORDER, LOOK_FIELDS, sameLook, type LookField } from './textLook';
import type { KnownLook, WantedChange } from './useTextLook';

/** How long the browser's picker must rest before its colour goes in. */
const PICKER_REST_MS = 300;

const NO_OUTCOMES = { of: null, all: [] } as const;

interface LookDraftsInput {
  /** What a value given now is for. */
  readonly target: For | null;
  /** The text the controls show. */
  readonly subject: Lineage | null;
  /** How the text of `of` looks once all that was asked for has gone in; `null` when that is not known. */
  readonly lookNow: (of: For) => KnownLook | null;
  /** Which fields, and whether the colour, may be changed now. */
  readonly can: Readonly<Record<LookField, boolean>>;
  readonly canColor: boolean;
  /** Whether a step runs, or its text is being found again. */
  readonly busy: boolean;
  /** Whether what runs lets no change be asked for behind it. */
  readonly blocked: boolean;
  /** Records a change; answers why it was refused, or `null`. */
  readonly submit: (of: For, change: WantedChange) => Promise<string | null>;
  readonly notify: (message: string) => void;
}

/** What is typed in a field, and for what; with no `text`, `by` steps from the value it has when they go in. */
type Typed = For & ({ readonly text: string } | { readonly text: null; readonly by: number });
type TypedFields = Readonly<Partial<Record<LookField, Typed>>>;

/** A value that is shown, and held in a ref too for what asks outside a render. */
function useHeldValue<T>(initial: T) {
  const [shown, setShown] = useState(initial);
  const now = useRef(shown);
  const hold = useCallback((next: T) => {
    now.current = next;
    setShown(next);
  }, []);
  return { shown, now, hold };
}

export function useLookDrafts({ target, subject, lookNow, can, canColor, busy, blocked, submit, notify }: LookDraftsInput) {
  const t = useT();
  const { shown: typed, now: typedNow, hold: holdTyped } = useHeldValue<TypedFields>({});
  const { shown: picked, now: pickedNow, hold: holdPicked } = useHeldValue<(For & { readonly color: Rgb }) | null>(null);
  /** The fields that go in as soon as nothing runs. */
  const due = useRef(new Set<LookField>());
  /** What the values last typed for a text came to (why each was refused, or `null`), for an alignment pressed right after. */
  const outcomes = useRef<{ readonly of: Lineage | null; readonly all: readonly Promise<string | null>[] }>(NO_OUTCOMES);
  const resting = useRef<ReturnType<typeof setTimeout> | null>(null);
  const stopResting = useCallback(() => {
    if (resting.current) clearTimeout(resting.current);
    resting.current = null;
  }, []);
  useEffect(() => stopResting, [stopResting]);

  /** Asks for `change`, unless the text is known to look so already (`null`). */
  const give = (of: For, change: WantedChange): Promise<string | null> | null => {
    const now = lookNow(of);
    return now?.certain && typeof change !== 'function' && sameLook(now.look, change) ? null : submit(of, change);
  };
  const remember = (of: For, outcome: Promise<string | null> | null) => {
    const { of: last, all } = outcomes.current;
    if (outcome) outcomes.current = { of: of.lineage, all: last === of.lineage ? [...all, outcome] : [outcome] };
  };

  const holdField = (field: LookField, next: Typed | null) => {
    const { [field]: _, ...rest } = typedNow.current;
    holdTyped(next ? { ...rest, [field]: next } : rest);
  };
  const type = (field: LookField, text: string) => {
    if (!can[field] || !target) return;
    outcomes.current = NO_OUTCOMES;
    holdField(field, { ...target, text });
  };
  /** Takes what is typed in `field`, if anything: at once, or once what runs has ended. `entered`: by Enter. */
  const commitField = (field: LookField, entered = false) => {
    const rule = LOOK_FIELDS[field];
    const draft = typedNow.current[field];
    if (blocked) {
      if (draft) due.current.add(field);
      return;
    }
    const of = draft ?? (entered && can[field] ? target : null);
    if (!of) return;
    due.current.delete(field);
    if (draft) holdField(field, null);
    if (draft?.text === null) {
      const { by } = draft;
      remember(of, give(of, (look) => {
        const value = rule.of(look);
        return value === null ? null : rule.change(rule.step(value, by, look));
      }));
      return;
    }
    const now = lookNow(of);
    const shown = now && rule.of(now.look);
    if (!draft || draft.text === String(shown)) {
      // Typed for a text whose value is a guess: what that guess is of may be refused yet.
      const guessed = draft && now && !now.certain && !rule.averaged;
      if (!now || (!entered && !guessed)) return;
      if (entered) outcomes.current = NO_OUTCOMES;
      if (shown !== null) remember(of, give(of, rule.change(shown)));
      // What a change on its way makes of it is asked for when it is in.
      else if (!now.certain) {
        remember(of, give(of, (look) => {
          const value = rule.of(look);
          return value === null ? null : rule.change(value);
        }));
      }
      return;
    }
    const value = rule.parse(draft.text);
    const invalid = t(rule.invalid);
    if (value === null) notify(invalid);
    remember(of, value === null ? Promise.resolve(invalid) : give(of, rule.change(value)));
  };
  const step = (field: LookField, by: number) => {
    if (!can[field] || !target) return;
    const { parse, of, unread, step: stepped } = LOOK_FIELDS[field];
    const draft = typedNow.current[field];
    const now = lookNow(target);
    const held = draft?.text === null ? draft.by : 0;
    const from = held ? null : ((draft?.text ? parse(draft.text) : null) ?? (now && of(now.look)));
    if (from === null && !held && !(now && unread?.(now.look))) return;
    outcomes.current = NO_OUTCOMES;
    holdField(field, from === null ? { ...target, text: null, by: held + by } : { ...target, text: String(stepped(from, by, now && now.look)) });
    if (busy) due.current.add(field);
    else commitField(field);
  };
  const cancelField = (field: LookField) => {
    due.current.delete(field);
    holdField(field, null);
  };

  /** Takes a palette colour, instead of one still held from the picker. */
  const choose = (color: Rgb) => {
    if (!canColor || !target) return;
    stopResting();
    holdPicked(null);
    outcomes.current = NO_OUTCOMES;
    void give(target, { color });
  };
  const pick = (color: Rgb) => {
    if (!canColor || !target) return;
    outcomes.current = NO_OUTCOMES;
    holdPicked({ ...target, color });
  };
  /** Takes the picked colour, if any; what came of the values before it is told no more, unless they go `along`. */
  const commitPicked = (along = false) => {
    stopResting();
    const of = pickedNow.current;
    if (!of || blocked) return;
    holdPicked(null);
    if (!along) outcomes.current = NO_OUTCOMES;
    remember(of, give(of, { color: of.color }));
  };

  /** Puts the lines of the paragraph to `alignment`, unless they are there, once all that is held has gone in. */
  const align = (alignment: TextAlignment) => {
    if (!target) return;
    for (const field of FIELD_ORDER) commitField(field);
    commitPicked(true);
    const before = outcomes.current.of === target.lineage ? outcomes.current.all : [];
    outcomes.current = NO_OUTCOMES;
    const aligned = give(target, { alignment });
    if (!aligned || before.length === 0) return;
    // The step hides what was said before it.
    void Promise.all([aligned, ...before]).then(([refused, ...earlier]) => {
      const why = earlier.find((reason) => reason !== null);
      if (refused === null && why) notify(why);
    });
  };

  // Read through a ref: what asks for them later sees what holds then.
  const commits = useRef({ commitField, commitPicked, of: target?.lineage });
  useLayoutEffect(() => {
    commits.current = { commitField, commitPicked, of: target?.lineage };
  });
  /** Lets the picked colour go in once the picker rests. */
  const settlePicked = useCallback(() => {
    stopResting();
    resting.current = setTimeout(() => commits.current.commitPicked(), PICKER_REST_MS);
  }, [stopResting]);
  /** Takes what is typed and the colour picked, if any. */
  const commitDrafts = useCallback(() => {
    outcomes.current = NO_OUTCOMES;
    for (const field of FIELD_ORDER) commits.current.commitField(field);
    commits.current.commitPicked();
  }, []);
  /**
   * As `commitDrafts`, before something else is done. Answers, once, why the
   * first of the values last given for the text selected was refused, or
   * `null`: for a step asked for right after, which hides what was said before it.
   */
  const settleDrafts = useCallback((): Promise<string | null> => {
    for (const field of FIELD_ORDER) commits.current.commitField(field);
    commits.current.commitPicked(true);
    const all = outcomes.current.of === commits.current.of ? outcomes.current.all : [];
    outcomes.current = NO_OUTCOMES;
    return Promise.all(all).then((reasons) => reasons.find((reason) => reason !== null) ?? null);
  }, []);
  useEffect(() => {
    if (busy) return;
    for (const field of FIELD_ORDER) if (due.current.has(field)) commits.current.commitField(field);
    // A picker that rested while something else ran.
    if (pickedNow.current && resting.current === null) settlePicked();
  }, [busy, settlePicked, pickedNow]);

  /** What is typed in `field` for the text shown, if anything. */
  const textOf = (field: LookField): string | null => {
    const draft = typed[field];
    return draft && (draft.lineage === subject || !subject) ? draft.text : null;
  };

  return { textOf, picked, type, commitField, cancelField, step, align, choose, pick, commitPicked, settlePicked, commitDrafts, settleDrafts };
}
