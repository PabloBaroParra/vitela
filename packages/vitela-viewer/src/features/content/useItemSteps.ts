// What the edits of the selected content that answer its new ids share: the
// order (`useContentOrder`), mirroring and turning (`useContentTransform`),
// cropping (`useContentCrop`); and of the place and the size
// (`useItemFrame`), which answer none.
// Reads once per selection what its page offers, records each step through the
// viewer's edit queue and selects the same items again.
//
// - What was selected is selected again by the ids the step answers, never by
//   its place: another item may be in the very same one. They are kept in the
//   `StepRow` of the steps asked for in a row, which also names the items for
//   a step asked for before the page is read again: each quick press is a step
//   of its own, on the same items. A step whose page is no longer the one
//   those ids are for (an undo went in between) is refused.
// - An edit that answers no ids leaves them as they are, unless the page had to
//   be written anew for it: then, and only then, the items are found where it
//   put them, still in the same step. Where another just like one of them is in
//   the very same place, nothing is selected: it could be either.
// - What the page is known to refuse is not asked for: its reason is said.
//   Where that is not known beforehand, the core's answer to the step is.
// - What is still typed or picked in the panel's fields goes in first; if it is
//   refused the step is made all the same, and the reason is said after it.
// - While something else runs, a copy is read, text is being typed or the
//   pointer is down on the content, nothing is asked.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { SAVE_FIRST, type ContentItem, type ContentMembers, type DocumentHandle, type Edit, type EditedDocument, type Engine } from '@vitela/core';
import { changed, refusedWith, type ContentQueue } from './contentEdits';
import { sameBase } from './contentModel';
import { answeredItems, foundForCertain, membersOf, type Answered, type AnswerSlot } from './selection';
import { keyOf, signatureOf } from './textLineage';
import type { ContentClipboard } from './useContentClipboard';
import type { ContentGroupState } from './useContentGroup';
import type { ContentMode } from './useContentMode';
import { useContentPress } from './useContentPress';

/** The steps asked for in a row, on the same items. */
export interface StepRow {
  /** Which steps: only their own controls stay on while they run. */
  readonly of: 'order' | 'transform' | 'crop' | 'frame';
  readonly pageIndex: number;
  /** The items as they were selected for the first step. */
  readonly items: readonly ContentItem[];
  readonly grouped: boolean;
  /** What the items are called after the last step that went in. */
  readonly names: { current: Answered | null };
  /** The items where that step left them, for steps that say so (`placed`). */
  readonly now: { current: readonly ContentItem[] };
  /** `touches` when the first was asked for: another press on the pages ends it. */
  readonly pressed: number;
  /** The `signatureOf` they had then: what was read for it is shown while the steps run. */
  readonly from: string;
  /** Whether they have all ended, and only what the page offers now is still to be read: what runs then is no step of these. */
  readonly over?: boolean;
}

/** One step, asked for now. */
export interface ItemStep<Offer> {
  readonly edit: (page: number, members: ContentMembers, items: readonly ContentItem[]) => Edit;
  /** What `edited` says the items are called after it. */
  readonly answered?: (edited: EditedDocument) => ContentMembers | null | undefined;
  /** For an edit that does not say: `items` where it leaves them. */
  readonly placed?: (items: readonly ContentItem[]) => readonly ContentItem[];
  /** Why what the page offers rules it out, if it does. */
  readonly refusal: (offer: Offer) => string | null;
  /** What to say of an error of this kind, one of `kinds`. */
  readonly refused: (kind: string | null) => string | null;
  /** What to say once it is done. */
  readonly done: string;
  /** Why something typed just before it was refused, or `null`: said again after it, as it hides what was said. */
  readonly earlier?: Promise<string | null>;
}

/** The sentences of one kind of step. */
interface Sentences {
  readonly whileTyping: string;
  readonly pageChanged: string;
  readonly saveFirst: string;
}

/** What every kind of step is given: the viewer's containers and what they share. */
export interface ItemStepsInput {
  readonly engine: Engine;
  readonly handle: DocumentHandle;
  readonly content: ContentMode;
  readonly group: ContentGroupState;
  readonly queue: ContentQueue;
  readonly clipboard: ContentClipboard;
  /** Whether a run, a paragraph or a new line is being typed. */
  readonly typing: boolean;
  /** Takes what is still typed or picked in the panel's fields, before the first step of a row; answers where that leaves the new names. */
  readonly commitFields: () => AnswerSlot | null;
  /** Why something `commitFields` last took was refused, or `null`. */
  readonly fieldsRefused: () => Promise<string | null>;
  /** Gives the keyboard back to the pages. */
  readonly focusPages: () => void;
  /** The steps last asked for, of any kind, until what the page offers after them is read: those of one kind end another's. The caller's, for what has to wait for them. */
  readonly row: StepRow | null;
  readonly setRow: (row: StepRow | null) => void;
}

/** What makes one kind of step. */
interface StepKind<Offer> {
  readonly of: StepRow['of'];
  /** Asks what the page offers the items; `null` where it cannot say. */
  readonly ask: (pageIndex: number, members: ContentMembers) => Promise<Offer | null>;
  /** What is offered where the page cannot say: the core decides when the step is asked for. */
  readonly free: Offer;
  /** The kinds of error said here, besides `SAVE_FIRST`. */
  readonly kinds: readonly string[];
  readonly sentences: Sentences;
}

export function useItemSteps<Offer>(input: ItemStepsInput, { of, ask, free, kinds, sentences }: StepKind<Offer>) {
  const { engine, handle, content, group, queue, clipboard, typing, commitFields, fieldsRefused, focusPages, setRow } = input;
  const row = input.row?.of === of ? input.row : null;
  const { whileTyping, pageChanged, saveFirst } = sentences;
  const { active, keyAt, follow, followAnswered: followOne } = content;
  const { followAnswered: followGroup } = group;
  const { apply, notify } = queue;
  const { held, busy, clipping, say, touches } = clipboard;

  // What the page offers, read once per selection and read of its page.
  const heldKey = held ? keyAt(held.pageIndex) : undefined;
  const members = useMemo(() => (held ? membersOf(held.items) : null), [held?.items, held?.items[0]]);
  const signature = held && members && heldKey !== undefined ? signatureOf({ pageIndex: held.pageIndex, key: heldKey, members }) : null;
  const pageIndex = held?.pageIndex;
  const [read, setRead] = useState<{ readonly signature: string; readonly offer: Offer } | null>(null);
  const ready = signature !== null && read?.signature === signature;
  useEffect(() => {
    if (!active || busy || ready || signature === null || !members || pageIndex === undefined) return;
    let live = true;
    const land = (offer: Offer | null) => live && setRead({ signature, offer: offer ?? free });
    ask(pageIndex, members).then(land, () => land(null));
    return () => {
      live = false;
    };
    // The signature says which members, of which read.
  }, [ask, active, busy, ready, signature]);

  // Read through a ref too: of two presses in one render, the second is the chain's.
  const chain = useRef<StepRow | null>(null);
  /** Why the last step asked for was refused, or `null`. */
  const refusedLast = useRef<Promise<string | null>>(Promise.resolve(null));
  useEffect(() => {
    // Another kind's step may have taken its place before it was ever shown.
    if (!row) chain.current = null;
  });
  useEffect(() => {
    if (!row || busy) return;
    // What is selected has its new names: the next step starts from them.
    chain.current = null;
    if (!held || ready) setRow(null);
    else if (!row.over) setRow({ ...row, over: true });
  }, [row, busy, held, ready, setRow]);

  const press = useContentPress(active);
  const send = useCallback(
    (steps: StepRow, step: ItemStep<Offer>, after: AnswerSlot | null, refusedEarlier: Promise<string | null> | null) => {
      const { names, now, pageIndex, items, grouped, pressed } = steps;
      if (grouped) {
        followGroup(pageIndex, names);
        // Nothing single is selected; a press meanwhile is followed from here.
        follow(pageIndex, items[0]!.rect, null);
      } else followOne(pageIndex, items[0]!, names);
      const { placed } = step;
      const asked = apply(
        (session) => {
          // What the items are called once what was held for them has gone in.
          if (after) names.current = after.current;
          const named = names.current;
          if (!named || keyOf(session, pageIndex) !== named.key) throw new Error(pageChanged);
          return step.edit(pageIndex, named.members, now.current);
        },
        [...kinds, SAVE_FIRST],
        async (edited) => {
          const key = keyOf(edited, pageIndex);
          const was = names.current;
          let members = step.answered?.(edited);
          if (placed && was && key !== null) {
            now.current = placed(now.current);
            members = was.members;
            if (!sameBase(was.key, key)) {
              const read = await engine.readPageContent(handle, pageIndex).catch(() => null);
              const found = read && foundForCertain(read, now.current);
              members = found && membersOf(found);
            }
          }
          names.current = key !== null && members ? { key, members } : null;
        },
        // What went in before it may have changed how large they are.
        placed && after
          ? {
              refine: async (edit) => {
                const { current: named } = names;
                const read = named && answeredItems(await engine.readPageContent(handle, pageIndex), named.key, named);
                if (!read?.length) return edit;
                now.current = read;
                return step.edit(pageIndex, named!.members, read);
              },
            }
          : undefined,
      );
      refusedLast.current = asked.then((outcome) => (kindOf(outcome) === SAVE_FIRST ? saveFirst : refusedWith(outcome)));
      void asked.then(async (outcome) => {
        const kind = kindOf(outcome);
        if (kind === SAVE_FIRST) return notify(saveFirst);
        const refusal = step.refused(kind);
        // The step hid what was said before it.
        const why = changed(outcome) || refusal ? await refusedEarlier : null;
        if (why) notify(why);
        // Said of what is no longer selected, it would mislead.
        if (touches() !== pressed) return;
        if (refusal) say(refusal);
        else if (changed(outcome)) say(step.done);
      });
    },
    [engine, handle, followGroup, follow, followOne, apply, notify, touches, say, kinds, pageChanged, saveFirst],
  );

  /** Asks for `step` on what is selected, or says why not; whether it was asked for. `leaving`: a press on the pages may be what asks. */
  const run = useCallback(
    (step: ItemStep<Offer>, leaving = false): boolean => {
      if (!active || clipping || (!leaving && press.onContent())) return false;
      if (typing) {
        say(whileTyping);
        return false;
      }
      if (chain.current?.pressed === touches()) {
        send(chain.current, step, null, step.earlier ?? null);
        return true;
      }
      if (busy || !held || !members || heldKey === undefined || signature === null) return false;
      // A press before the answer is there is not lost: the step itself says it then.
      const refusal = ready && read ? step.refusal(read.offer) : null;
      if (refusal) {
        say(refusal);
        return false;
      }
      const after = commitFields();
      const { pageIndex, items, grouped } = held;
      chain.current = { of, pageIndex, items, grouped, names: { current: { key: heldKey, members } }, now: { current: items }, pressed: touches(), from: signature };
      setRow(chain.current);
      const before = [step.earlier ?? null, fieldsRefused()];
      send(chain.current, step, after, Promise.all(before).then((reasons) => reasons.find((reason) => reason !== null) ?? null));
      return true;
    },
    [active, clipping, press, typing, say, whileTyping, touches, send, busy, held, members, heldKey, signature, ready, read, commitFields, fieldsRefused, of, setRow],
  );

  // The controls stay while a step runs, so the focus does: what was selected
  // is on its way back.
  const mounted = useRef(false);
  const shown = active && (held !== null || (busy && mounted.current));
  useLayoutEffect(() => {
    mounted.current = shown;
  });

  /** Whether one of the controls was used since they are there. */
  const used = useRef(false);
  /** `run`, from one of the controls. */
  const runByControl = useCallback(
    (step: ItemStep<Offer>, leaving = false) => {
      used.current = true;
      return run(step, leaving);
    },
    [run],
  );
  useEffect(() => {
    if (shown || !used.current) return;
    used.current = false;
    // Gone with the selection (an undo), they leave the focus nowhere.
    if (active && (!document.activeElement || document.activeElement === document.body)) focusPages();
  }, [shown, active, focusPages]);

  // While the steps of a row run what is shown is what was read before them, and any may be
  // asked for. Never that of another selection: not once something else was pressed, or is selected.
  const named = row?.names.current;
  const same = signature === null || signature === row?.from || (!!named && signature === signatureOf({ ...named, pageIndex: row.pageIndex }));
  const carried = row !== null && !(row.over && busy) && same && row.pressed === touches();
  const known = read && !clipping && ((carried && read.signature === row.from) || (ready && !busy)) ? read.offer : null;
  return {
    /** Whether there is something for the controls to be about. */
    shown,
    /** What the page offers what is selected; `null` until it is known, or while something else runs. */
    known,
    /** The same, whatever runs, but only for the very items selected now. */
    current: ready && read ? read.offer : null,
    /** Which items of which read are selected now. */
    signature,
    /** Whether steps asked for here are on their way in, for what is selected. */
    carried,
    run,
    runByControl,
    /** Where the steps asked for now leave the items' new names. */
    names: useCallback((): AnswerSlot | null => chain.current?.names ?? null, []),
    /** Why the last step asked for was refused, once it is known, or `null`. */
    refusedReason: useCallback(() => refusedLast.current, []),
  };
}

/** The kind of the error a step was refused with, if any. */
function kindOf(outcome: unknown): string | null {
  const kind = typeof outcome === 'object' && outcome !== null ? (outcome as { kind?: unknown }).kind : null;
  return typeof kind === 'string' ? kind : null;
}
