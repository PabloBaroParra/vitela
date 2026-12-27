// Container of the size and the colour of the text selected in the "Edit
// content" mode: the selected run, every run of a group (the value goes to
// all of them, whatever else is among them), or the whole paragraph the run
// is part of. Each change is one undo step through the viewer's edit queue.
//
// The rules are the core's (`textOffer`, `setTextStyle`): what the text looks
// like, why it cannot look otherwise, which runs are one text. What is asked
// for and when is the Linux shell's (`text_look`):
//
// - Text that grew may be anywhere, and over other text: what was selected is
//   selected again by the ids the step answers, never by its place. They are
//   kept in the text's `Lineage`, which also names it for a change asked for
//   before the page is read again.
// - A press on the page, a drag, an arrow key, a save, an undo and leaving the
//   mode take what is typed or picked first (`useLookDrafts` holds it), for
//   the text it was given for. The value the text has already records nothing.
// - Nothing is asked for a whole paragraph until its look is read: while a
//   change of one line runs, what its other lines will be called is not known.
// - While something else runs, a copy is read or text is being typed,
//   nothing is asked; what the editor holds is not touched.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { ContentMembers, DocumentHandle, Engine, TextStyleChange, TextStyleRefusal } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { changed, type ContentQueue } from './contentEdits';
import { membersOf, type AnswerSlot } from './selection';
import { keyOf, namedAfter, signatureOf, withParagraph, type For, type Lineage } from './textLineage';
import { changedLook, lookOf, type TextLook } from './textLook';
import type { ContentClipboard } from './useContentClipboard';
import type { ContentGroupState } from './useContentGroup';
import type { ContentMode } from './useContentMode';
import { useLookDrafts } from './useLookDrafts';
import type { ParagraphEditing } from './useParagraphEditing';

interface TextLookInput {
  readonly engine: Engine;
  readonly handle: DocumentHandle;
  readonly content: ContentMode;
  readonly group: ContentGroupState;
  readonly queue: ContentQueue;
  readonly clipboard: ContentClipboard;
  /** The paragraph the selected run is part of. */
  readonly paragraph: ParagraphEditing['paragraph'];
  /** Whether that was read: with no `paragraph` then, there is none. */
  readonly paragraphRead: boolean;
  /** Whether a run, a paragraph or a new line is being typed. */
  readonly typing: boolean;
}

/** What the controls show, and what they may do. */
export interface TextLookView {
  readonly look: TextLook | null;
  /** What the size field holds. */
  readonly size: string;
  /** Whether the size, or the colour, may be changed now. */
  readonly canSize: boolean;
  readonly canColor: boolean;
  /** Whether a step up or down has a size to start from. */
  readonly canStep: boolean;
  readonly typing: boolean;
  readonly refusals: readonly TextStyleRefusal[];
  /** Whether the whole paragraph is changed; `null` when the text is not part of one. */
  readonly whole: boolean | null;
}

export function useTextLook({ engine, handle, content, group, queue, clipboard, paragraph, paragraphRead, typing }: TextLookInput) {
  const t = useT();
  const { held, busy, clipping, say, touches } = clipboard;
  const heldKey = held ? content.keyAt(held.pageIndex) : undefined;

  // The text selected now. Its lineage is the last one's when a change of
  // that one answered these very ids, so what was asked for it goes on.
  const last = useRef<Lineage>({ current: null });
  const members = useMemo(() => (held ? membersOf(held.items) : null), [held?.items, held?.items[0]]);
  const signature =
    held && heldKey !== undefined && members?.runIds.length ? signatureOf({ pageIndex: held.pageIndex, key: heldKey, members }) : null;
  const lineage = useMemo(() => {
    if (signature === null || !held || heldKey === undefined || !members) return null;
    const { current } = last.current;
    if (!current || signatureOf(current) !== signature) {
      last.current = { current: { pageIndex: held.pageIndex, key: heldKey, members, paragraph: null } };
    }
    return last.current;
    // The signature says all of what is selected.
  }, [signature]);

  /** Whether the step running is a change made here: another may be asked for after it. */
  const [changing, setChanging] = useState(false);
  useEffect(() => {
    if (!busy) setChanging(false);
  }, [busy]);
  const mine = changing && busy;
  /** The text the controls are for: the one selected, or being selected again. */
  const subject = lineage ?? (mine ? last.current : null);

  // The whole paragraph, by the ids the last change left it or as it reads now.
  const [wholeOf, setWholeOf] = useState<Lineage | null>(null);
  const whole = subject !== null && wholeOf === subject;
  const named = subject?.current;
  const paragraphIds = named?.paragraph ?? paragraph?.runIds ?? null;
  const paragraphKey = named?.paragraph ? named.key : heldKey;
  const isPart = (paragraphIds !== null || whole) && named?.members.runIds.length === 1 && !held?.grouped;
  const noParagraph = whole && lineage !== null && paragraphRead && paragraphIds === null;
  useEffect(() => {
    // A line changed alone may be part of none after it.
    if (noParagraph) setWholeOf(null);
  }, [noParagraph]);
  const runs = whole && paragraphIds && paragraphKey !== undefined ? { key: paragraphKey, runIds: paragraphIds } : null;
  const target: For | null = subject && (!whole || runs) ? { lineage: subject, paragraph: runs } : null;

  // How it looks, read once per selection and step.
  const [read, setRead] = useState<{ readonly key: string; readonly lineage: Lineage; readonly whole: boolean; readonly look: TextLook | null } | null>(null);
  const runIds = target?.paragraph?.runIds ?? lineage?.current?.members.runIds;
  const readKey = lineage && target && runIds ? `${signature}/${whole}/${runIds.join()}` : null;
  const pageIndex = held?.pageIndex;
  useEffect(() => {
    if (readKey === null || !lineage || !runIds || pageIndex === undefined || busy || read?.key === readKey) return;
    let live = true;
    const land = (look: TextLook | null) => live && setRead({ key: readKey, lineage, whole, look });
    engine.textOffer(handle, pageIndex, runIds).then(
      (offer) => land(offer && lookOf(offer.runs)),
      () => land(null),
    );
    return () => {
      live = false;
    };
    // The key says which runs, of which read.
  }, [engine, handle, readKey, busy, read?.key]);
  const ready = readKey !== null && read?.key === readKey;

  /** What was asked for and is not read back yet: shown meanwhile. */
  const [asked, setAsked] = useState<{ readonly lineage: Lineage; readonly change: TextStyleChange } | null>(null);
  useEffect(() => {
    if (!busy && ready) setAsked(null);
  }, [busy, ready]);
  const known = read && (ready || read.lineage === subject || (busy && !subject)) ? read.look : null;
  const look = known && asked?.lineage === subject ? changedLook(known, asked.change) : known;

  const { followAnswered: followRun, follow } = content;
  const { followAnswered: followGroup } = group;
  const { apply, notify } = queue;
  const pageChanged = t('content.textPageChanged');
  const textChanged = t('content.textChanged');
  /** The selected text the last `commitOpen` asked a change for. */
  const submitted = useRef<Lineage | null>(null);
  /** Records `change` for the text it is `of`, by the names it has when its turn comes, and selects it again. */
  const submit = useCallback(
    (of: For, change: TextStyleChange) => {
      const { lineage: text } = of;
      const named = text.current;
      if (!named) {
        // A step all the same: an undo pressed for it finds it refused.
        return void apply(() => {
          throw new Error(pageChanged);
        });
      }
      text.current = withParagraph(named, of.paragraph);
      if (last.current === text && held) {
        submitted.current = text;
        const [item] = held.items;
        if (held.grouped) {
          followGroup(named.pageIndex, text);
          // Nothing single is selected; a press meanwhile is followed from here.
          follow(named.pageIndex, item!.rect, null);
        } else followRun(named.pageIndex, item!, text);
      }
      setChanging(true);
      setAsked((shown) => ({ lineage: text, change: shown?.lineage === text ? { ...shown.change, ...change } : change }));
      const pressed = touches();
      /** What the step was asked of. */
      let to: ContentMembers | null = null;
      void apply(
        (session) => {
          const now = text.current;
          // A paragraph named in another read than its line: its other runs are not known.
          if (!now || keyOf(session, now.pageIndex) !== now.key || (of.paragraph && !now.paragraph)) throw new Error(pageChanged);
          to = of.paragraph && now.paragraph ? { runIds: now.paragraph, imageIds: [], pathIds: [] } : now.members;
          return { kind: 'setTextStyle', page: now.pageIndex, members: to, change };
        },
        [],
        (edited) => {
          text.current = to && text.current && namedAfter(text.current, to, edited);
        },
      ).then((outcome) => changed(outcome) && touches() === pressed && say(textChanged));
    },
    [held, followGroup, follow, followRun, pageChanged, textChanged, touches, apply, say],
  );

  // After a change made here its text is on while its new look is read: a colour still being dragged is not lost.
  const isKnown = ready || (known !== null && read?.lineage === subject);
  // Just ticked, or not any more: what is read is how the other one looks.
  const isFor = read?.whole === whole;
  const idle = !typing && !clipping && target !== null && isFor && (mine || (!busy && isKnown));
  const canSize = idle && !!look && look.sizeRefusal === null;
  const canColor = idle && !!look && look.colorRefusal === null;

  const drafts = useLookDrafts({
    target,
    subject,
    look,
    canSize,
    canColor,
    busy,
    blocked: clipping || (busy && !mine),
    submit,
    notify,
  });
  const { draft, picked, commitDrafts } = drafts;
  /**
   * Takes the size typed and the colour picked, if any (before a save, an undo
   * or a press on a page). Answers where the change of what is selected leaves
   * its new names, or `null` when none was asked for.
   */
  const commitOpen = useCallback((): AnswerSlot | null => {
    submitted.current = null;
    commitDrafts();
    return submitted.current;
  }, [commitDrafts]);
  useEffect(() => {
    if (!content.active) commitOpen();
  }, [content.active, commitOpen]);

  // The controls stay while a step runs, so the focus does: what was selected
  // is on its way back.
  const mounted = useRef(false);
  const hasText = held ? lineage !== null && !(ready && !read.look) : subject !== null;
  const shown = content.active && (hasText || (!held && busy && mounted.current));
  useLayoutEffect(() => {
    mounted.current = shown;
  });

  const shownLook = look && picked && picked.lineage === subject ? changedLook(look, { color: picked.color }) : look;
  const view: TextLookView | null = shown
    ? {
        look: shownLook,
        size: (draft && (draft.lineage === subject || !subject) ? draft.text : null) ?? (typeof look?.size === 'number' ? String(look.size) : ''),
        canSize,
        canColor,
        canStep: canSize && (typeof look?.size === 'number' || draft !== null),
        typing,
        refusals: typing || !look ? [] : [...new Set([look.sizeRefusal, look.colorRefusal].filter((refusal) => refusal !== null))],
        whole: isPart ? whole : null,
      }
    : null;

  return {
    view,
    type: drafts.type,
    commitSize: drafts.commitSize,
    cancelSize: drafts.cancelSize,
    step: drafts.step,
    choose: drafts.choose,
    pick: drafts.pick,
    settlePicked: drafts.settlePicked,
    commitPicked: drafts.commitPicked,
    /** Whether changes go to the whole paragraph the text is part of. */
    setWhole: (on: boolean) => {
      if (subject && !typing) setWholeOf(on ? subject : null);
    },
    commitOpen,
  };
}

export type TextLookEditing = ReturnType<typeof useTextLook>;
