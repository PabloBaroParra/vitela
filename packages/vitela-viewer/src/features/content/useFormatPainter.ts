// Container of the format painter of the "Edit content" mode: the format of
// the selected text copied, and given to another. The rules are the core's
// (`copyTextFormat`, `giveTextFormat`): what a format has, what a text takes
// of it, what refuses. What is asked for and when is the Linux shell's
// (`content_edit/format_painter`):
//
// - Copy format copies and arms: the next press on a text, on any page of the
//   document, selects its whole block, gives it the format and lets go. A
//   press where no text is changes nothing, and one on a text that refuses
//   selects it: both say why and leave it armed.
// - It is let go of by the button again, Escape, leaving the mode, an insert,
//   beginning a crop, an editor opened or another tab; not by a save, an undo,
//   a change of order, a turn or another page.
// - Ctrl+Alt+C copies and arms nothing; Ctrl+Alt+V gives it to all that is
//   selected, as often as wanted. The format is the session's (`formatStore`).
// - By keyboard, while armed, the arrows select the text before or after, on
//   whatever page, and Enter gives it: the pages have no other way to it.
//
// The page answers later than it is asked, so what is asked for is held (one
// thing, the newest) until nothing runs and the texts have their names. It is
// for what it was asked for, and dropped once that is gone (`heldFormat`):
//
// - What is typed or picked for the source goes in first, and counts in what
//   is copied; a value that is none, or refused, copies nothing.
// - A press goes by the page as it was then, also when that is about to move
//   (`ContentGroupState.pick`), and a save asked for after it waits for it.
// - Enter after an arrow is for the text the arrow goes to.
// - Anything pressed since makes a copy on its way nobody's.

import { useCallback, useContext, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { errorMessage, type DocumentHandle, type Engine, type PagePoint, type TextBlock } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { sentence } from '../../ui/text';
import type { EditorScope } from '../document/editorScope';
import { isApplePlatform } from '../document/historyKeys';
import { WorkspaceActiveContext } from '../document/workspaceActive';
import type { Reveal } from '../viewer/useReveal';
import type { ContentQueue } from './contentEdits';
import { pressWaits } from './pendingPress';
import { formatKeyLabel } from './formatKeys';
import { arrowed, isGone, isSameText, isWaiting, withGive, type Aim, type Held, type Origin } from './heldFormat';
import type { FormatStore } from './formatStore';
import { blockOf, readable, runsNamed, textAt, told } from './formatTargets';
import { formatRefusalText } from './textRefusals';
import type { ContentClipboard } from './useContentClipboard';
import type { ContentGroupState } from './useContentGroup';
import type { ContentMode } from './useContentMode';
import { useFormatKeys } from './useFormatKeys';
import type { TextLookEditing } from './useTextLook';

/** How far around a text chosen by the arrows the page is shown, in CSS px. */
const REVEAL_MARGIN_PX = 48;
/** Within how long, and how near in points, a second press is the end of a double click. */
const DOUBLE_CLICK_MS = 500;
const DOUBLE_CLICK_PT = 6;

/** What an open editor holds: the text as it was, or another. */
export type EditorState = 'none' | 'same' | 'changed';

interface FormatPainterInput {
  readonly engine: Engine;
  readonly handle: DocumentHandle;
  readonly pageCount: number;
  readonly content: ContentMode;
  readonly group: ContentGroupState;
  readonly queue: ContentQueue & { readonly settled: () => Promise<unknown> };
  readonly clipboard: ContentClipboard;
  /** Its `commitOpen` and `refusedReason` are of all the panel's fields. */
  readonly textLook: TextLookEditing;
  readonly store: FormatStore;
  readonly editor: EditorState;
  /** Takes what is typed anywhere, as a press on the pages does. */
  readonly commitForPress: () => void;
  /** Lets go of whatever else waits for the next press. */
  readonly disarmOthers: () => void;
  readonly visible: { readonly first: number; readonly last: number } | null;
  readonly reveal: Reveal;
  readonly scope: EditorScope;
  /** Gives the keyboard back to the pages. */
  readonly focusPages: () => void;
}

export function useFormatPainter(input: FormatPainterInput) {
  const { engine, handle, pageCount, content, group, queue, clipboard, textLook, store, editor, commitForPress, disarmOthers, visible, reveal, scope, focusPages } = input;
  const t = useT();
  const { active, dropPress } = content;
  const { clipping, say, forget, touches } = clipboard;
  const { settled: queueSettled, notify } = queue;
  const { commitOpen: commitFields, refusedReason, giveFormat, target, text, whole } = textLook;

  const [armed, setArmed] = useState(false);
  /** The text the arrows chose, for the status line. */
  const [aimed, setAimed] = useState<{ readonly text: string; readonly pageIndex: number } | null>(null);
  const [wanted, setWanted] = useState<Held | null>(null);
  // The same, for what is asked for before the next render.
  const held = useRef<Held | null>(null);
  /** Counts what was asked for: an answer for anything but the last is nobody's. */
  const asked = useRef(0);
  /** The saves that wait for what gives the format. */
  const waiting = useRef<(() => void)[]>([]);
  /** Says more of what is held, which goes on. */
  const amend = useCallback((next: Held | null) => {
    held.current = next;
    setWanted(next);
    if (!isWaiting(next)) for (const resolve of waiting.current.splice(0)) resolve();
  }, []);
  const want = useCallback(
    (next: Held | null) => {
      asked.current += 1;
      amend(next);
    },
    [amend],
  );
  /** Lets go of what is held: what is selected is another's doing now. */
  const drop = useCallback(() => {
    if (held.current) want(null);
  }, [want]);
  const seen = visible ? `${visible.first}-${visible.last}` : '';
  /** Why something typed for the text before was refused, if it was: a step hides what was said. */
  const refusedEarlier = useRef<Promise<string | null>>(Promise.resolve(null));
  /** Whether the format is on its way to the text that was pressed. */
  const giving = useRef(false);

  const letGo = useCallback(() => {
    setArmed(false);
    setAimed(null);
    want(null);
  }, [want]);
  /** Lets go of the painter; the format stays copied. */
  const disarm = useCallback(() => {
    letGo();
    forget();
  }, [letGo, forget]);
  /** The one place it is armed in: one thing waits for the next press. */
  const arm = useCallback(() => {
    disarmOthers();
    setArmed(true);
    setAimed(null);
    // Over what a value typed for the source said when it went in.
    say(null);
    focusPages();
  }, [disarmOthers, say, focusPages]);

  // Anything else that takes the pages, or puts them away, lets it go.
  const inFront = useContext(WorkspaceActiveContext);
  const stands = active && inFront && editor === 'none';
  useEffect(() => {
    if (!stands) letGo();
  }, [stands, letGo]);
  useEffect(() => letGo, [handle, letGo]);

  /** Copies the format of the selected text once it is known; `arms` waits for a text to give it to. */
  const copy = useCallback(
    (arms: boolean) => {
      if (!active || clipping) return;
      if (editor === 'changed') return say(t('content.formatEditing'));
      if (editor === 'none' && !textLook.view) return say(t('content.formatNoText'));
      forget();
      // It has the text it opened with: closed, it records nothing.
      if (editor === 'same') commitForPress();
      else commitFields();
      refusedEarlier.current = refusedReason();
      want({ kind: 'copy', arms, pressed: touches() });
    },
    [active, clipping, editor, textLook.view, say, t, forget, commitForPress, commitFields, refusedReason, want, touches],
  );
  const hasView = textLook.view !== null;
  const toggle = useCallback(() => {
    if (!armed) return copy(true);
    disarm();
    // With no text selected the button goes, and the focus would with it.
    if (!hasView) focusPages();
  }, [armed, disarm, copy, hasView, focusPages]);

  /** Gives the format to all of the selected text, or to the one the arrows are on their way to. */
  const giveSelected = useCallback(
    (letsGo: boolean) => {
      if (!active || clipping) return;
      if (!store.format) return say(t('content.formatNone', { keys: formatKeyLabel('copy', isApplePlatform()) }));
      if (editor !== 'none') return say(t('content.formatGiveEditing'));
      forget();
      commitFields();
      refusedEarlier.current = refusedReason();
      const further = withGive(held.current, letsGo);
      if (further) amend(further);
      else want(text && { kind: 'give', text, whole, letsGo, seen });
    },
    [active, clipping, store.format, say, t, editor, forget, commitFields, refusedReason, want, amend, text, whole, seen],
  );

  const { keyAt, stateAt, wants } = content;
  /** Says that page `pageIndex` could not be read, and why. */
  const sayUnread = useCallback((pageIndex: number, reason: string) => say(t('content.readFailed', { page: pageIndex + 1, reason })), [say, t]);
  /** Finds the text under a press on the page as it is read now, and has it given the format. */
  const { pick } = group;
  const pressAt = useCallback(
    (pageIndex: number, point: PagePoint) => {
      const key = keyAt(pageIndex);
      const state = stateAt(pageIndex);
      if (key === undefined) return want(null);
      if (state?.status === 'failed') {
        want(null);
        return sayUnread(pageIndex, state.message);
      }
      if (state?.status !== 'ready') return want({ kind: 'press', pageIndex, key, point, seen });
      const { content: page } = state;
      const run = textAt(page, point);
      if (!run) {
        want(null);
        return say(t('content.formatNoTextThere'));
      }
      want({ kind: 'block' });
      const mine = asked.current;
      // Asked before any step can start: of the page as it was pressed.
      const land = (blocks: readonly TextBlock[]) => {
        if (asked.current !== mine) return;
        want({ kind: 'give', text: pick(pageIndex, key, blockOf(page, blocks, run)), whole: false, letsGo: true, seen });
      };
      engine.readParagraphBlocks(handle, pageIndex).then(land, () => land([]));
    },
    [keyAt, stateAt, want, sayUnread, seen, say, t, pick, engine, handle],
  );

  /** The press last taken: the second of a double click is no press of its own. */
  const taken = useRef<{ readonly pageIndex: number; readonly point: PagePoint; readonly at: number } | null>(null);
  const endsDoubleClick = useCallback((pageIndex: number, { x, y }: PagePoint) => {
    const last = taken.current;
    return (
      last !== null &&
      last.pageIndex === pageIndex &&
      performance.now() - last.at < DOUBLE_CLICK_MS &&
      Math.hypot(last.point.x - x, last.point.y - y) < DOUBLE_CLICK_PT
    );
  }, []);
  /** A press on the pages; `true` when it was the painter's. */
  const press = useCallback(
    (pageIndex: number, point: PagePoint): boolean => {
      if (endsDoubleClick(pageIndex, point)) return true;
      if (!armed || giving.current) {
        // It is about something else now.
        drop();
        return false;
      }
      taken.current = { pageIndex, point, at: performance.now() };
      forget();
      dropPress();
      setAimed(null);
      if (!clipping) commitForPress();
      // Only now: a field left takes what is typed in it as any other time.
      focusPages();
      if (clipping) return true;
      refusedEarlier.current = refusedReason();
      pressAt(pageIndex, point);
      return true;
    },
    [endsDoubleClick, armed, drop, forget, dropPress, focusPages, clipping, commitForPress, refusedReason, pressAt],
  );

  /** The step being walked, by `asked`: said more of, it is not begun again. */
  const walking = useRef(-1);
  /** Goes `by` texts on, over as many pages as it takes, and no further than the last one. */
  const step = async ({ by, from }: Extract<Held, { kind: 'step' }>) => {
    const mine = asked.current;
    if (walking.current === mine) return;
    walking.current = mine;
    const way = Math.sign(by);
    const start = from.kind === 'text' ? from.text.current : from.kind === 'aim' ? from.aim : from;
    if (!start) return want(null);
    const startId = 'members' in start ? start.members.runIds[0] : 'block' in start ? start.block.runIds[0] : undefined;
    const read = async (pageIndex: number) => {
      const key = now.current.keyAt(pageIndex);
      const blocks = await engine.readParagraphBlocks(handle, pageIndex).then(readable, (): TextBlock[] => []);
      return { pageIndex, key, blocks };
    };
    let page = await read(start.pageIndex);
    const first = startId === undefined ? -1 : page.blocks.findIndex(({ runIds }) => runIds.includes(startId));
    let at = first < 0 && way < 0 ? page.blocks.length + by : first + by;
    /** The furthest text come to. */
    let furthest: { readonly page: typeof page; readonly block: TextBlock } | null = null;
    while (asked.current === mine) {
      const { pageIndex, blocks } = page;
      const index = Math.min(Math.max(at, 0), blocks.length - 1);
      const block = blocks[index];
      if (block && !(pageIndex === start.pageIndex && index === first)) furthest = { page, block };
      const next = pageIndex + way;
      if ((block && index === at) || next < 0 || next >= pageCount) break;
      page = await read(next);
      at = way > 0 ? at - blocks.length : at + page.blocks.length;
    }
    if (asked.current !== mine) return;
    // Said more of, perhaps, since it began.
    const gives = held.current?.kind === 'step' ? held.current.gives : null;
    if (furthest?.page.key !== undefined) {
      const { page, block } = furthest;
      want({ kind: 'aim', pageIndex: page.pageIndex, key: page.key!, block, seen: now.current.seen, gives });
      return reveal(page.pageIndex, block.rect, REVEAL_MARGIN_PX);
    }
    // Nowhere to go: the text they were pressed on is the one.
    if (from.kind === 'aim') return want({ ...from.aim, gives });
    want(gives && from.kind === 'text' ? { kind: 'give', text: from.text, whole: now.current.whole, letsGo: gives.letsGo, seen: now.current.seen } : null);
  };

  /** Selects the text the arrows came to, its page read by now. */
  const land = ({ pageIndex, key, block, gives }: Aim) => {
    const state = stateAt(pageIndex);
    if (pressWaits(state)) return;
    if (state?.status === 'failed') {
      want(null);
      return sayUnread(pageIndex, state.message);
    }
    const runs = state?.status === 'ready' ? runsNamed(state.content, block.runIds) : [];
    if (runs.length === 0) return want(null);
    const picked = pick(pageIndex, key, runs);
    setAimed({ text: told(block.text), pageIndex });
    want(gives && { kind: 'give', text: picked, whole: false, letsGo: gives.letsGo, seen });
  };

  /** Reads the format of what the controls are for, and keeps it. */
  const readFormat = async (of: NonNullable<typeof target>, arms: boolean, pressed: number) => {
    const named = of.lineage.current;
    const mine = asked.current;
    // Its reason is said already.
    const isRefused = (await refusedEarlier.current) !== null;
    if (asked.current !== mine) return;
    if (isRefused || !named) return want(null);
    try {
      const format = await engine.copyTextFormat(handle, named.pageIndex, of.paragraph?.runIds ?? named.members.runIds);
      if (asked.current !== mine) return;
      if (touches() !== pressed) return want(null);
      store.keep(format);
      want(null);
      if (arms) arm();
      else say(t('content.formatCopied', { keys: formatKeyLabel('give', isApplePlatform()) }));
    } catch (error) {
      if (asked.current !== mine) return;
      want(null);
      const reason = formatRefusalText(error, t);
      if (reason) say(reason);
      else notify(sentence(errorMessage(error)));
    }
  };

  const give = async (of: NonNullable<typeof target>, letsGo: boolean) => {
    const { format } = store;
    if (!format) return want(null);
    const why = refusedEarlier.current;
    giving.current = letsGo;
    const step = giveFormat(of, format);
    // On its way: a save waits for the step itself from here.
    want(null);
    const refused = await step;
    giving.current = false;
    if (refused !== null) return;
    if (letsGo) {
      setArmed(false);
      setAimed(null);
    }
    const earlier = await why;
    if (earlier) notify(earlier);
  };

  /** Does what is held, if it can be done as things are now. */
  const act = () => {
    const { current } = held;
    // Asked for since this render: its turn is the next one's, which knows what was selected with it.
    if (!current || current !== wanted) return;
    switch (current.kind) {
      case 'copy':
        // Its paragraph is still being read.
        if (!target && textLook.untold) return;
        return target ? void readFormat(target, current.arms, current.pressed) : want(null);
      case 'give':
        if (!isSameText(current.text, text) || current.whole !== whole) return want(null);
        return target ? void give(target, current.letsGo) : undefined;
      case 'press':
        return pressWaits(stateAt(current.pageIndex)) ? undefined : pressAt(current.pageIndex, current.point);
      case 'step':
        if (current.from.kind !== 'aim' && !isSameText(current.from.kind === 'text' ? current.from.text : null, text)) return want(null);
        return void step(current);
      case 'aim':
        return land(current);
      case 'block':
        return;
    }
  };
  // Read through a ref: what was asked for goes by how things are at its turn.
  const idle = !clipboard.busy && editor === 'none';
  const now = useRef({ act, idle, keyAt, seen, whole });
  useLayoutEffect(() => {
    now.current = { act, idle, keyAt, seen, whole };
  });
  const isDropped = wanted !== null && isGone(wanted, { keyAt, wants, seen });
  useEffect(() => {
    if (isDropped && held.current === wanted) want(null);
  }, [isDropped, wanted, want]);
  const targetKey = target ? `${target.lineage.current?.key}#${(target.paragraph?.runIds ?? target.lineage.current?.members.runIds)?.join()}` : null;
  const page = wanted && 'pageIndex' in wanted ? stateAt(wanted.pageIndex)?.status : null;
  useEffect(() => {
    if (!wanted || isDropped || !idle) return;
    let live = true;
    // Whatever was asked for with this very render, a value just typed, goes in first.
    void queueSettled().then(() => {
      if (live && now.current.idle) now.current.act();
    });
    return () => {
      live = false;
    };
  }, [wanted, isDropped, idle, targetKey, textLook.untold, page, queueSettled]);

  /** The keys the pages take while it is armed; `true` when one was used. */
  const onKey = useCallback(
    (key: string, repeat = false): boolean => {
      if (!armed) return false;
      if (key === 'Escape') disarm();
      else if (key === 'Enter') {
        // Held down, the key that pressed the button would give it back to its source at once.
        if (!repeat) giveSelected(true);
      } else {
        const by = key === 'ArrowDown' || key === 'ArrowRight' ? 1 : key === 'ArrowUp' || key === 'ArrowLeft' ? -1 : 0;
        if (by === 0) return false;
        if (clipping) return true;
        forget();
        commitFields();
        const pageIndex = visible?.first ?? 0;
        const pageKey = keyAt(pageIndex);
        const origin: Origin | null = text ? { kind: 'text', text } : pageKey === undefined ? null : { kind: 'page', pageIndex, key: pageKey };
        const isFurther = held.current?.kind === 'step' || held.current?.kind === 'aim';
        // With the selected text on its way back from a step, there is none to count from.
        if (!origin || (!text && clipboard.busy && !isFurther)) return true;
        want(arrowed(held.current, by, origin, seen));
      }
      return true;
    },
    [armed, disarm, giveSelected, clipping, forget, commitFields, want, visible, keyAt, text, clipboard.busy, seen],
  );

  const hasText = active && (textLook.view !== null || editor === 'same' || editor === 'changed');
  useFormatKeys({ owned: hasText, armed, onKey: (key) => (key === 'copy' ? copy(false) : giveSelected(false)), onEscape: disarm, scope });

  /** Settles once a format given has been asked of the core, or let go of. */
  const settled = useCallback(() => (isWaiting(held.current) ? new Promise<void>((resolve) => void waiting.current.push(resolve)) : Promise.resolve()), []);

  const prompt = !armed
    ? null
    : aimed
      ? `${t('content.textSelected', { text: aimed.text, page: aimed.pageIndex + 1 })} ${t('content.formatPressEnter')}`
      : t('content.formatArmed');
  return {
    /** Whether the button is there. */
    shown: active && (textLook.view !== null || armed),
    armed,
    /** What the status line says while armed; `null` otherwise. */
    prompt,
    toggle,
    disarm,
    drop,
    press,
    endsDoubleClick,
    onKey,
    settled,
  };
}

export type FormatPainter = ReturnType<typeof useFormatPainter>;
