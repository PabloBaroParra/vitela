// Container of the look of the text selected in the "Edit content" mode: the
// size, the colour and the letter spacing of the selected run, of every run of
// a group (the value goes to all of them, whatever else is among them), or of
// the whole paragraph the run is part of; and of such a whole paragraph, however it was
// selected, where its lines are aligned and how far apart they are. Each
// change is one undo step through the viewer's edit queue.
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
// - Some reasons for a refusal are known only by trying: they are said in the
//   reader's words all the same (`textRefusals`).
// - While something else runs, a copy is read or text is being typed,
//   nothing is asked; what the editor holds is not touched.
// - A press made while a change of the same text runs is not lost: it is asked
//   for behind it (`useLookDrafts`), and the controls stay where they are, as
//   one that moved from under a finger would lose it. Once anything else is
//   asked for (a move, an order, an undo, a save), what is held goes in before that and
//   the controls are off until all of it has ended.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { textStyleRefusal, type ContentMembers, type DocumentHandle, type Edit, type EditedDocument, type Engine, type TextAlignment, type TextFormat, type TextStyleChange, type TextStyleRefusal } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import type { ApplyOptions } from '../annotations/useAnnotationEdits';
import { changed, refusedWith, type ContentQueue } from './contentEdits';
import { membersOf, type AnswerSlot } from './selection';
import { keyOf, namedAfter, signatureOf, withParagraph, type For, type Lineage } from './textLineage';
import { changedLook, LOOK_FIELDS, lookAfter, lookOf, sameLook, refusalsOf, type LookField, type TextLook } from './textLook';
import { formatRefusalText, refusalText } from './textRefusals';
import type { ContentClipboard } from './useContentClipboard';
import type { StepRow } from './useItemSteps';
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
  /** The steps of the place and the size last asked for: a text they moved is the same text. */
  readonly moves: StepRow | null;
}

/** What a field shows, and what it may do. */
export interface FieldView {
  readonly text: string;
  readonly canChange: boolean;
  /** Whether a step up or down has a value to start from. */
  readonly canStep: boolean;
}

/** How the lines of a paragraph are, and what may be done with them. */
export interface LinesView {
  readonly alignedAs: readonly TextAlignment[];
  readonly canAlign: Readonly<Record<TextAlignment, boolean>>;
  readonly spacing: FieldView;
  /** Whether they wait for the whole paragraph to be asked for. */
  readonly needsWhole: boolean;
}

/** What the controls show, and what they may do. */
export interface TextLookView {
  readonly look: TextLook | null;
  readonly size: FieldView;
  readonly letters: FieldView;
  readonly canColor: boolean;
  /**
   * `null` for text that is no paragraph of several lines, nor part of one.
   * While it is not known yet whether the text is, the rows shown before are
   * kept, with nothing in them that may be used.
   */
  readonly lines: LinesView | null;
  readonly typing: boolean;
  readonly refusals: readonly TextStyleRefusal[];
  /**
   * Whether the whole paragraph is changed; `null` when the text is not part
   * of one, `gone` when a change made it so (its room is kept). While that is
   * not known yet, what was shown before: the text may turn out to be in none.
   */
  readonly whole: boolean | 'gone' | null;
  /** Whether the whole paragraph may be asked for, or let go of, now. */
  readonly canWhole: boolean;
}

/** A change, or what makes it of how the text looks when its turn comes (`null`: nothing to do). */
export type WantedChange = TextStyleChange | ((look: TextLook) => TextStyleChange | null);

/** How a text looks, and whether that was read or is worked out. */
export interface KnownLook {
  readonly look: TextLook;
  readonly certain: boolean;
}

/** What is asked of a text, once its names are known. */
interface Step {
  readonly edit: (page: number, members: ContentMembers) => Edit;
  readonly options: ApplyOptions;
  /** What to say once it is in. */
  readonly done: (edited: EditedDocument) => string;
}

/** What was asked for a text and is not read back yet, in order: gone in, or on its way. */
interface Asked {
  readonly lineage: Lineage;
  readonly changes: readonly WantedChange[];
}

/** The changes of `asked` whose values are known. */
function valuesOf({ changes }: Asked): TextStyleChange[] {
  return changes.filter((change) => typeof change !== 'function');
}

export function useTextLook({ engine, handle, content, group, queue, clipboard, paragraph, paragraphRead, typing, moves }: TextLookInput) {
  const t = useT();
  const { held, busy, clipping, say, touches } = clipboard;
  const heldKey = held ? content.keyAt(held.pageIndex) : undefined;

  // The text selected now. Its lineage is the last one's when a change of
  // that one answered these very ids, so what was asked for it goes on.
  const last = useRef<Lineage>({ current: null });
  const members = useMemo(() => (held ? membersOf(held.items) : null), [held?.items, held?.items[0]]);
  const signature =
    held && heldKey !== undefined && members?.runIds.length ? signatureOf({ pageIndex: held.pageIndex, key: heldKey, members }) : null;
  /** The text of its paragraph, as last read; and as it was before a move, until it is read again. */
  const paragraphText = useRef<string | null>(null);
  const movedFrom = useRef<string | null>(null);
  const lineage = useMemo(() => {
    if (signature === null || !held || heldKey === undefined || !members) return null;
    const { current } = last.current;
    const moved = current && moves?.names.current && moves.from === signatureOf(current) && signatureOf({ ...moves.names.current, pageIndex: moves.pageIndex }) === signature;
    if (moved) {
      last.current.current = { pageIndex: held.pageIndex, key: heldKey, members, paragraph: null };
      movedFrom.current = paragraphText.current;
    } else if (!current || signatureOf(current) !== signature) {
      movedFrom.current = null;
      last.current = { current: { pageIndex: held.pageIndex, key: heldKey, members, paragraph: null } };
    }
    return last.current;
    // The signature says all of what is selected.
  }, [signature]);

  /** Whether the step running is a change made here; `last` once something else may be asked for behind it. */
  const [changing, setChanging] = useState<boolean | 'last'>(false);
  useEffect(() => {
    if (!busy) setChanging(false);
  }, [busy]);
  const mine = changing !== false && busy;
  /** Whether another change may be asked for behind the one running: nothing else can come between them. */
  const goesOn = changing === true && busy;
  /** The text the controls are for: the one selected, or being selected again. */
  const subject = lineage ?? (mine ? last.current : null);

  // The whole paragraph, by the ids the last change left it or as it reads now.
  const [wholeOf, setWholeOf] = useState<Lineage | null>(null);
  /** Moved, it is part of another paragraph now, or of the same with its lines in another order: not the one that was ticked. */
  const isElsewhere = lineage !== null && paragraphRead && movedFrom.current !== null && paragraph !== null && paragraph.text !== movedFrom.current;
  const whole = subject !== null && wholeOf === subject && !isElsewhere;
  useEffect(() => {
    if (!lineage || !paragraphRead) return;
    if (isElsewhere) setWholeOf(null);
    movedFrom.current = null;
    paragraphText.current = paragraph?.text ?? null;
  }, [lineage, signature, paragraphRead, paragraph, isElsewhere]);
  const named = subject?.current;
  const paragraphIds = named?.paragraph ?? paragraph?.runIds ?? null;
  const paragraphKey = named?.paragraph ? named.key : heldKey;
  const isAlone = named?.members.runIds.length === 1 && !held?.grouped;
  /** The text last known to be part of a paragraph: it still is until its page's paragraphs are read again. */
  const partOf = useRef<Lineage | null>(null);
  const wasPart = subject !== null && partOf.current === subject;
  const isPart = isAlone && (paragraphIds !== null || whole || (wasPart && !(lineage && paragraphRead)));
  useLayoutEffect(() => {
    if (isPart) partOf.current = subject;
  });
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
      (offer) => land(offer && lookOf(offer.runs, offer.paragraph)),
      () => land(null),
    );
    return () => {
      live = false;
    };
    // The key says which runs, of which read.
  }, [engine, handle, readKey, busy, read?.key]);
  const ready = readKey !== null && read?.key === readKey;

  /** What was asked for and is not read back yet: shown meanwhile. */
  const [asked, setAsked] = useState<Asked | null>(null);
  // The same, for what is asked for before the next render.
  const askedNow = useRef(asked);
  const ask = useCallback((next: Asked | null) => {
    askedNow.current = next;
    setAsked(next);
  }, []);
  /** Lets go of a change that did not go in: what the ones before it left is known still. */
  const drop = useCallback(
    (wanted: WantedChange) => {
      const { current } = askedNow;
      if (current) ask({ ...current, changes: current.changes.filter((change) => change !== wanted) });
    },
    [ask],
  );
  useEffect(() => {
    if (!busy && ready) ask(null);
  }, [busy, ready, ask]);
  const known = read && (ready || read.lineage === subject || (busy && !subject)) ? read.look : null;
  const look = known && asked?.lineage === subject ? lookAfter(known, valuesOf(asked)) : known;
  /**
   * How the text of `of` looks once all that was asked for has gone in;
   * `null` when that was not read. A guess (`certain` is false) until it is
   * read again: where a change leaves the lines is the core's to say.
   */
  const lookNow = (of: For): KnownLook | null => {
    if (!read?.look || of.lineage !== subject || read.whole !== (of.paragraph !== null) || !(ready || read.lineage === subject)) return null;
    const { current } = askedNow;
    if (current?.lineage !== subject) return { look: read.look, certain: ready && !busy };
    return { look: lookAfter(read.look, valuesOf(current)), certain: ready && !busy && current.changes.length === 0 };
  };

  const { followAnswered: followRun, follow, followEnded } = content;
  const { followAnswered: followGroup, followEnded: groupEnded } = group;
  const { apply, notify } = queue;
  const pageChanged = t('content.textPageChanged');
  const textChanged = t('content.textChanged');
  const lookUnread = t('content.lookUnread');
  /** Counts the steps: nothing asked for behind the last. */
  const sent = useRef(0);
  /** The selected text the last `commitOpen` asked a change for. */
  const submitted = useRef<Lineage | null>(null);
  const explain = useCallback(
    (error: unknown) => {
      const refusal = textStyleRefusal(error);
      return refusal && refusalText(refusal, t);
    },
    [t],
  );
  /**
   * Records a step for the text it is `of`, by the names that has when its
   * turn comes, and selects it again. `wanted` is what it makes of the look,
   * shown until that is read. Answers why it was refused, or `null`.
   */
  const record = useCallback(
    (of: For, wanted: WantedChange, { edit, options, done }: Step): Promise<string | null> => {
      const { lineage: text } = of;
      const named = text.current;
      if (!named) {
        // A step all the same: an undo pressed for it finds it refused.
        return apply(() => {
          throw new Error(pageChanged);
        }).then(refusedWith);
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
      const mine = ++sent.current;
      setChanging(true);
      const { current: waiting } = askedNow;
      ask({ lineage: text, changes: waiting?.lineage === text ? [...waiting.changes, wanted] : [wanted] });
      const pressed = touches();
      /** What the step was asked of. */
      let to: ContentMembers | null = null;
      let went: EditedDocument | null = null;
      return apply(
        (session) => {
          const now = text.current;
          // A paragraph named in another read than its line: its other runs are not known.
          if (!now || keyOf(session, now.pageIndex) !== now.key || (of.paragraph && !now.paragraph)) throw new Error(pageChanged);
          to = of.paragraph && now.paragraph ? { runIds: now.paragraph, imageIds: [], pathIds: [] } : now.members;
          return edit(now.pageIndex, to);
        },
        [],
        (edited) => {
          went = edited;
          text.current = to && text.current && namedAfter(text.current, to, edited);
        },
        options,
      ).then((outcome) => {
        if (sent.current === mine && (!went || went.formatGiven?.changed === false)) {
          if (held?.grouped) {
            groupEnded(text);
            followEnded(null);
          } else followEnded(text);
        }
        if (!went) drop(wanted);
        else if (changed(outcome) && touches() === pressed) say(done(went));
        return refusedWith(outcome);
      });
    },
    [held, followGroup, follow, followRun, followEnded, groupEnded, pageChanged, touches, apply, say, ask, drop],
  );
  /** Records what is `wanted` for the text it is `of`. A text that, asked at its turn, has it already is left alone: no step to undo. */
  const submit = useCallback(
    (of: For, wanted: WantedChange): Promise<string | null> =>
      record(of, wanted, {
        edit: (page, members) => ({ kind: 'setTextStyle', page, members, change: typeof wanted === 'function' ? {} : wanted }),
        done: () => textChanged,
        options: {
          explain,
          refine: async (edit) => {
            if (edit.kind !== 'setTextStyle') return edit;
            // A look that cannot be read stops no change: the core says what is wrong with it.
            const offer = await engine.textOffer(handle, edit.page, edit.members.runIds).catch(() => null);
            const looks = offer && lookOf(offer.runs, offer.paragraph);
            // But one worked out from the look is not known without it.
            if (!looks && typeof wanted === 'function') throw new Error(lookUnread);
            const change = typeof wanted === 'function' ? looks && wanted(looks) : wanted;
            return !change || (looks && sameLook(looks, change)) ? null : { ...edit, change };
          },
        },
      }),
    [record, textChanged, lookUnread, explain, engine, handle],
  );
  /** Gives the text it is `of` a copied format, as one step (`useFormatPainter`). */
  const giveFormat = useCallback(
    (of: For, format: TextFormat): Promise<string | null> => {
      const { sizePt, letterSpacingPt, color } = format;
      const shows: TextStyleChange = { ...(sizePt !== undefined && { sizePt }), ...(letterSpacingPt !== undefined && { letterSpacingPt }), ...(color && { color }) };
      return record(of, shows, {
        edit: (page, members) => ({ kind: 'giveTextFormat', page, members, format }),
        done: ({ formatGiven }) => t(formatGiven?.changed === false ? 'content.formatSame' : 'content.formatDone'),
        options: { explain: (error) => formatRefusalText(error, t) },
      });
    },
    [record, t],
  );

  // After a change made here its text is on while its new look is read: a colour still being dragged is not lost.
  const isKnown = ready || (known !== null && read?.lineage === subject);
  // Just ticked, or not any more: what is read is how the other one looks.
  const isFor = read?.whole === whole;
  const idle = !typing && !clipping && target !== null && isFor && (goesOn || (!busy && isKnown));
  const lines = isFor && look ? look.lines : null;
  const can = {
    size: idle && !!look && look.sizeRefusal === null,
    // Both change the room the letters take: the text takes both or none.
    letters: idle && !!look && look.sizeRefusal === null,
    leading: idle && !!lines && lines.spacingRefusal === null,
  };
  const canEdge = idle && !!lines && lines.edgeRefusal === null;
  const canAlign = { left: canEdge, center: canEdge, right: canEdge, justified: idle && !!lines && lines.justifyRefusal === null };
  const canColor = idle && !!look && look.colorRefusal === null;

  const drafts = useLookDrafts({
    target,
    subject,
    lookNow,
    can,
    canColor,
    busy,
    blocked: clipping || (busy && !goesOn),
    submit,
    notify,
  });
  const { textOf, picked, commitDrafts, settleDrafts } = drafts;
  const refused = useRef<Promise<string | null>>(Promise.resolve(null));
  /**
   * Takes what is typed and the colour picked, if any (before a save, an undo
   * or a press on a page), and no more until all that runs has ended: it would
   * go in behind what this is asked for. Answers where the change of what is
   * selected leaves its new names, or `null` when none was asked for.
   */
  const commitOpen = useCallback((): AnswerSlot | null => {
    submitted.current = null;
    refused.current = settleDrafts();
    setChanging((now) => now && 'last');
    return submitted.current;
  }, [settleDrafts]);
  /** Why something the last `commitOpen` took was refused, once it is known, or `null`. */
  const refusedReason = useCallback(() => refused.current, []);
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

  // What stands under the paragraph's rows (the order's buttons, too) stays where it is: whatever
  // step runs, the rows do until the text it leaves selected is known to be part of no paragraph.
  const wholeKnown = isPart ? whole : isAlone && wasPart ? 'gone' : null;
  const rows = useRef<{ readonly whole: boolean | 'gone'; readonly lines: boolean } | null>(null);
  const isUntold = held ? !held.grouped && lineage !== null && !paragraphRead : busy;
  const kept = isUntold && wholeKnown === null ? rows.current : null;
  useLayoutEffect(() => {
    if (!shown) rows.current = null;
    else if (!kept) rows.current = wholeKnown === null ? null : { whole: wholeKnown, lines: linesView !== null };
  });
  const wholeShown = kept ? (kept.whole === true && subject ? false : kept.whole) : wholeKnown;

  // Ticked while a step that is no change of the look runs, it would be for a text about to have other names.
  const canWhole = subject !== null && !typing && !clipping && (goesOn || !busy);

  const shownLook = look && picked && picked.lineage === subject ? changedLook(look, { color: picked.color }) : look;
  /** `field`, whose value is `now`, and `shown` while that is not known. */
  const fieldView = (field: LookField, now: number | null, shown = now): FieldView => {
    const text = textOf(field);
    return { text: text ?? (shown === null ? '' : String(shown)), canChange: can[field], canStep: can[field] && (shown !== null || text !== null) };
  };
  // What was ticked as a paragraph and is none to the core: its lines are held, not hidden from under the reader.
  const isNone = whole && ready && look !== null && !look.lines;
  const askedLeadings = asked?.lineage === subject ? valuesOf(asked).flatMap(({ leadingPt }) => leadingPt ?? []) : [];
  const lastLeading = askedLeadings.at(-1) ?? known?.lines?.leading;
  const linesView: LinesView | null =
    isPart || lines || kept?.lines
      ? {
          alignedAs: lines?.alignedAs ?? [],
          canAlign,
          spacing: fieldView('leading', lines?.leading ?? null, lines && (lines.leading ?? lastLeading)),
          needsWhole: (isPart || !!kept) && wholeShown === false,
        }
      : null;
  const refusals = look ? refusalsOf(look) : [];
  const view: TextLookView | null = shown
    ? {
        look: shownLook,
        size: fieldView('size', look && LOOK_FIELDS.size.of(look)),
        letters: fieldView('letters', look && LOOK_FIELDS.letters.of(look)),
        canColor,
        lines: linesView,
        typing,
        refusals: typing ? [] : isNone && !refusals.includes('notOneParagraph') ? [...refusals, 'notOneParagraph'] : refusals,
        whole: wholeShown,
        canWhole,
      }
    : null;

  return {
    view,
    type: drafts.type,
    /** Takes what is typed in a field; `entered` when by Enter. */
    commitField: drafts.commitField,
    cancelField: drafts.cancelField,
    step: drafts.step,
    /** Aligns the lines of the paragraph, once what is typed or picked has gone in. */
    align: (alignment: TextAlignment) => {
      if (canAlign[alignment]) drafts.align(alignment);
    },
    choose: drafts.choose,
    pick: drafts.pick,
    settlePicked: drafts.settlePicked,
    commitPicked: drafts.commitPicked,
    /** Whether changes go to the whole paragraph the text is part of. */
    setWhole: (on: boolean) => {
      if (!canWhole) return;
      // What is typed is for what was ticked until now, and its field may go.
      commitDrafts();
      setWholeOf(on ? subject : null);
    },
    commitOpen,
    refusedReason,
    /** The text the controls are for; `null` with none, or while its paragraph is not told. */
    target,
    /** The text itself, told or not; `null` with none. */
    text: subject,
    /** Whether the controls are for its whole paragraph. */
    whole,
    /** Whether there is one, not told yet. */
    untold: subject !== null && target === null,
    giveFormat,
    /** Whether what may be done with the text now is known. */
    told: target !== null && isFor && isKnown && !busy && !clipping,
  };
}

export type TextLookEditing = ReturnType<typeof useTextLook>;
