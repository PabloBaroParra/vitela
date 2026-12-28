// Containers of the "Edit content" mode (B26 T-258b), read-only for now.
//
// `useContentGate` asks the core once per document whether content may be
// edited at all (the core's sentence when not): the workspace asks it, since
// the mode is turned on from its Tools menu. `useContentMode` is the viewer's:
// while the mode is on it parses the pages in view and one on each side —
// never more (see `contentModel`) — holds those parses by page (its id and position), paint
// revision and base generation, and keeps the item under the pointer and the
// one clicked.
//
// The edits themselves are `useTextRunEditing`'s (T-259), `useImageEditing`'s
// (T-260) and `usePathEditing`'s (T-263): this hands the pages what to outline, the
// status line what was selected, and finds the edited item again — by place,
// ids hold only for the read they came from — once its page is read anew.

import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { errorMessage, type ContentItem, type DocumentHandle, type Engine, type PagePoint, type PageRect } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { sentence } from '../../ui/text';
import { holdPress, settlePress, type PendingPress, type PressKind } from './pendingPress';
import { answeredItems, foundAgain, type AnswerSlot } from './selection';
import {
  contentKey,
  describeItem,
  itemAt,
  keepWanted,
  pagesToParse,
  readsToSend,
  sameBase,
  sameItem,
  samePage,
  sameRect,
  type PageContentState,
  type WantedPage,
} from './contentModel';

/** The item under the pointer, or the selected one, with the parse it was found in. */
export interface Picked {
  readonly pageIndex: number;
  readonly key: string;
  readonly item: ContentItem;
}

/** What an edit leaves to select again: a run where it is now and what it shows, an image, a path (each by the id it had, if it had one), or nothing. */
type Sought =
  | { readonly kind: 'run'; readonly expected: PageRect; readonly text: string; readonly id?: number }
  | { readonly kind: 'image'; readonly expected: PageRect; readonly id?: number }
  | { readonly kind: 'path'; readonly expected: PageRect; readonly id?: number }
  /** The edit itself says what the item, at `expected` before it, is called after it. */
  | { readonly kind: 'answered'; readonly expected: PageRect; readonly slot: AnswerSlot }
  /** The edit removed it: select nothing once the page is read anew. */
  | { readonly kind: 'removed' };

/** The run, image or path an edit is waiting to select again. */
interface Following {
  readonly kind: 'run' | 'image' | 'path';
  readonly pageIndex: number;
  /** The key its page had when the edit was asked for. */
  readonly fromKey: string;
  readonly sought: Sought;
  /** Whether an edit was seen running since: until then, an unchanged key means nothing yet. */
  readonly seenPending: boolean;
}

/** Whether the mode may be offered: still asking, yes, or the core's sentence. */
export type ContentGate = { readonly status: 'checking' } | { readonly status: 'allowed' } | { readonly status: 'refused'; readonly reason: string };

/** Whether `handle`'s content may be edited, asked once per document; `checking` with none open. */
export function useContentGate(engine: Engine, handle: DocumentHandle | null): ContentGate {
  const [gate, setGate] = useState<{ readonly handle: DocumentHandle; readonly gate: ContentGate } | null>(null);
  useEffect(() => {
    if (handle === null) return;
    let live = true;
    engine.contentEditingRefusal(handle).then(
      (reason) => live && setGate({ handle, gate: reason === null ? { status: 'allowed' } : { status: 'refused', reason: sentence(reason) } }),
      (error: unknown) => live && setGate({ handle, gate: { status: 'refused', reason: sentence(errorMessage(error)) } }),
    );
    return () => {
      live = false;
    };
  }, [engine, handle]);
  return gate !== null && gate.handle === handle ? gate.gate : { status: 'checking' };
}

interface ContentModeInput {
  readonly engine: Engine;
  readonly handle: DocumentHandle;
  /** Whether the mode is on (the workspace's, already gated). */
  readonly active: boolean;
  /** The page id at each position. */
  readonly pageIds: readonly number[];
  /** The clockwise turn of the page at each position (missing: upright). */
  readonly rotations: readonly number[];
  /**
   * Whether an edit is still running: the core answers reads in the order
   * they are asked, so one asked now would read the page an Organize move or
   * an undo is about to put at that position. Nothing is read meanwhile.
   */
  readonly paused: boolean;
  readonly paintRevision: number;
  readonly baseGeneration: number;
  /** The positions on screen now (no overscan), or `null` before the first layout. */
  readonly visible: { readonly first: number; readonly last: number } | null;
}

export function useContentMode({
  engine,
  handle,
  active,
  pageIds,
  rotations,
  paused,
  paintRevision,
  baseGeneration,
  visible,
}: ContentModeInput) {
  const t = useT();
  const keyAt = useCallback(
    (index: number) => {
      const id = pageIds[index];
      return id === undefined ? undefined : contentKey(index, id, rotations[index] ?? 0, paintRevision, baseGeneration);
    },
    [pageIds, rotations, paintRevision, baseGeneration],
  );
  // Read through a ref: a read landing checks the page at its position now.
  const keyNow = useRef(keyAt);
  useLayoutEffect(() => {
    keyNow.current = keyAt;
  });

  // What to parse: the pages in view and one on each side, by position and key.
  const wanted = useMemo<WantedPage[]>(() => {
    if (!active) return [];
    return pagesToParse(visible, pageIds.length).flatMap((index) => {
      const key = keyAt(index);
      return key === undefined ? [] : [{ index, key }];
    });
  }, [active, visible, pageIds.length, keyAt]);
  const wantedSignature = wanted.map(({ index, key }) => `${index}:${key}`).join(',');

  const [held, setHeld] = useState<ReadonlyMap<string, PageContentState>>(() => new Map());
  /** The keys whose read the core has not answered yet. */
  const inFlight = useRef(new Set<string>());
  /** Bumped when a read lands: what to send next is decided again then. */
  const [landed, setLanded] = useState(0);
  useEffect(() => {
    const keys = new Set(wanted.map(({ key }) => key));
    // Drop what is no longer wanted, and mark what is to be parsed.
    if (wanted.some(({ key }) => !held.has(key)) || [...held.keys()].some((key) => !keys.has(key))) {
      setHeld((current) => {
        const next = keepWanted(current, keys);
        for (const { key } of wanted) if (!next.has(key)) next.set(key, { status: 'loading' });
        return next;
      });
      return;
    }
    if (paused) return;
    for (const { index, key } of readsToSend(wanted, held, inFlight.current)) {
      inFlight.current.add(key);
      // A parse lands only on the key it was asked for, while that key is
      // still waiting for it, and while its position still holds the page it
      // was asked for: one moved meanwhile is read again where it is now.
      const land = (state: PageContentState) => {
        inFlight.current.delete(key);
        setLanded((count) => count + 1);
        if (keyNow.current(index) !== key) return;
        setHeld((current) => (current.get(key)?.status === 'loading' ? new Map(current).set(key, state) : current));
      };
      engine.readPageContent(handle, index).then(
        (content) => land({ status: 'ready', content }),
        (error: unknown) => land({ status: 'failed', message: sentence(errorMessage(error)) }),
      );
    }
    // `wanted` is read through its signature; `held` and `landed` are
    // watched so the next reads go out as soon as one lands.
  }, [engine, handle, wantedSignature, held, paused, landed]);

  const [hovered, setHovered] = useState<Picked | null>(null);
  const [selected, setSelected] = useState<Picked | null>(null);
  /** A press on a page still being read, selected or toggled once it is (see `pendingPress`). */
  const [pending, setPending] = useState<PendingPress | null>(null);
  // Leaving the mode, or another document, lets both go.
  useEffect(() => {
    if (active) return;
    setHovered(null);
    setSelected(null);
    setPending(null);
  }, [active]);

  // While an edit runs, the parse held for a page may name what it is about
  // to change (an undo taking a retype back): no page reads as ready, and a
  // press or the pointer picks nothing until it lands.
  const stateAt = useCallback(
    (index: number): PageContentState | undefined => {
      const key = keyAt(index);
      return key === undefined || paused ? undefined : held.get(key);
    },
    [keyAt, held, paused],
  );

  /** What is under `point` on page `index`, as the parse held now finds it. */
  const pick = useCallback(
    (index: number, point: PagePoint): Picked | null => {
      const key = keyAt(index);
      const state = key === undefined || paused ? undefined : held.get(key);
      if (key === undefined || state?.status !== 'ready') return null;
      const item = itemAt(state.content, point);
      return item && { pageIndex: index, key, item };
    },
    [keyAt, held, paused],
  );

  const hover = useCallback(
    (index: number, point: PagePoint | null) => {
      const next = point ? pick(index, point) : null;
      setHovered((shown) => (samePick(shown, next) ? shown : next));
    },
    [pick],
  );
  // After an edit of the selected run, the page is read again and the run is
  // found there by place (ids hold only for the read they came from).
  const [following, setFollowing] = useState<Following | null>(null);
  /**
   * Holds a `kind` press at `point` of page `index` when that page is not
   * read yet (the newest press only), and lets go of any held one otherwise;
   * `true` when it was held.
   */
  const hold = useCallback(
    (kind: PressKind, index: number, point: PagePoint) => {
      const key = keyAt(index);
      const press = holdPress(kind, index, point, key, key === undefined ? undefined : held.get(key), paused);
      setPending(press);
      return press !== null;
    },
    [keyAt, held, paused],
  );
  /**
   * A press selects what is under it, and wins over an edit still waiting
   * to select its run again (a press beside an open editor commits it, then
   * selects). Every page's read goes stale when the edit lands, so an item
   * pressed is followed instead, by its place (and a run's text); a press on
   * nothing drops the follow.
   */
  const select = useCallback(
    (index: number, point: PagePoint) => {
      const next = pick(index, point);
      setSelected(next);
      // On a page not read yet it picks nothing now: it is held until the read lands.
      hold('select', index, point);
      setFollowing((waiting) => {
        if (!waiting) return waiting;
        if (!next) return null;
        const { item } = next;
        // The edited item itself: keep following it where the edit puts it.
        const { sought } = waiting;
        const same = sought.kind !== 'removed' && item.kind === waiting.kind && sameRect(item.rect, sought.expected);
        if (next.pageIndex === waiting.pageIndex && same) return waiting;
        return {
          ...waiting,
          kind: item.kind,
          pageIndex: next.pageIndex,
          fromKey: next.key,
          sought: soughtFor(item),
        };
      });
    },
    [pick, hold],
  );
  const clear = useCallback(() => {
    setSelected(null);
    setFollowing(null);
    setPending(null);
  }, []);
  /** Selects `picked` as a press would (`null`: nothing), dropping any follow. */
  const choose = useCallback((picked: Picked | null) => {
    setSelected(picked);
    setFollowing(null);
    setPending(null);
  }, []);
  /** Lets go of a press still waiting for its page (a marquee dragged from it). */
  const dropPress = useCallback(() => setPending(null), []);
  /** Whether page `index` is read while the mode is on (in view, or one beside); `true` before the first layout. */
  const wants = useCallback((index: number) => visible === null || wanted.some((page) => page.index === index), [visible, wanted]);
  /**
   * Selects again, once page `index` has been edited and read anew, the run
   * now at `expected` showing `text` (`null`: it was removed, select
   * nothing); `id` is the one it had, by which it is told from another just
   * like it. Call it with the edit, before the step lands.
   */
  const follow = useCallback(
    (index: number, expected: PageRect, text: string | null, id?: number) => {
      const fromKey = keyAt(index);
      const sought: Sought = text === null ? { kind: 'removed' } : { kind: 'run', expected, text, id };
      setFollowing(fromKey === undefined ? null : { kind: 'run', pageIndex: index, fromKey, sought, seenPending: false });
    },
    [keyAt],
  );
  /**
   * Selects again `item` of page `pageIndex`, once that has been
   * edited and read anew, by what the edit answers in `slot` (nothing when it cannot be
   * told). Call it with the edit, before the step lands; again with the same
   * slot for an edit that follows it.
   */
  const followAnswered = useCallback(
    (pageIndex: number, { kind, rect }: ContentItem, slot: AnswerSlot) => {
      const fromKey = keyAt(pageIndex);
      setFollowing((waiting) => {
        if (waiting?.sought.kind === 'answered' && waiting.sought.slot === slot) return { ...waiting, seenPending: false };
        return fromKey === undefined ? null : { kind, pageIndex, fromKey, sought: { kind: 'answered', expected: rect, slot }, seenPending: false };
      });
    },
    [keyAt],
  );
  /**
   * Says that the edit of `slot` (`null`: of a group, beside it) has ended
   * with nothing done: it may have been too quick for any render to see it run.
   */
  const followEnded = useCallback((slot: AnswerSlot | null) => {
    setFollowing((waiting) => {
      const isOf = slot ? waiting?.sought.kind === 'answered' && waiting.sought.slot === slot : waiting?.sought.kind === 'removed';
      return waiting && isOf ? { ...waiting, seenPending: true } : waiting;
    });
  }, []);
  /**
   * Selects again, once page `index` has been edited and read anew, the
   * image or path (`kind`) now at `expected` (`null`: it was removed, select
   * nothing). Call it with the edit, before the step lands.
   */
  const followBox = useCallback(
    (kind: 'image' | 'path', index: number, expected: PageRect | null, id?: number) => {
      const fromKey = keyAt(index);
      const sought: Sought = expected === null ? { kind: 'removed' } : { kind, expected, id };
      setFollowing(fromKey === undefined ? null : { kind, pageIndex: index, fromKey, sought, seenPending: false });
    },
    [keyAt],
  );
  const followImageAt = useCallback((index: number, expected: PageRect | null, id?: number) => followBox('image', index, expected, id), [followBox]);
  const followPathAt = useCallback((index: number, expected: PageRect | null, id?: number) => followBox('path', index, expected, id), [followBox]);
  useEffect(() => {
    if (!following) return;
    if (!active) return void setFollowing(null);
    // A page outside the parse window is never read again (an editor
    // committed because its page scrolled out): waiting for it would hold
    // every edit up until the user scrolls back. Nothing on it is shown
    // selected anyway, so the follow is dropped — but only against a known
    // window: with none (a zoom's relayout, before the first layout) nothing
    // is wanted for a moment, and the follow waits for the window to return.
    if (visible !== null && !wanted.some(({ index }) => index === following.pageIndex)) return void setFollowing(null);
    if (paused) {
      if (!following.seenPending) setFollowing({ ...following, seenPending: true });
      return;
    }
    const key = keyAt(following.pageIndex);
    // An undo put another page there, or turned it: what was edited is not looked for on it.
    if (key === undefined || !samePage(key, following.fromKey)) return void setFollowing(null);
    // The edit changed nothing (or never ran): the selection still holds.
    if (key === following.fromKey) {
      if (following.seenPending) setFollowing(null);
      return;
    }
    const state = held.get(key);
    if (state === undefined || state.status === 'loading') return;
    setFollowing(null);
    if (state.status !== 'ready') return;
    const { sought } = following;
    const found =
      sought.kind === 'removed'
        ? null
        : sought.kind === 'answered'
          ? (answeredItems(state.content, key, sought.slot.current)[0] ?? null)
          : (foundAgain(state.content, [{ ...sought, rect: sought.expected }], sameBase(key, following.fromKey))[0] ?? null);
    setSelected(found && { pageIndex: following.pageIndex, key, item: found });
  }, [following, active, paused, keyAt, held, wanted, visible]);

  // A press held for its page is resolved once that read lands, and let go
  // when it fails or the page at its position changes. While a step runs it
  // waits; a step that repaints its page drops it.
  const settled = useMemo(
    () => (pending && !paused ? settlePress(pending, keyAt(pending.pageIndex), held.get(pending.key), active && wants(pending.pageIndex)) : null),
    [pending, paused, keyAt, held, active, wants],
  );
  useEffect(() => {
    if (!pending || !settled || settled.kind === 'wait') return;
    if (settled.kind === 'drop') return void setPending(null);
    // A toggle is the several-item selection's (`useContentGroup`), which lets it go.
    if (pending.kind === 'toggle') return;
    setPending(null);
    const item = itemAt(settled.content, pending.point);
    setSelected(item && { pageIndex: pending.pageIndex, key: pending.key, item });
  }, [pending, settled]);
  /** A SHIFT/CTRL press held for its page, now read: to be toggled there. */
  const toggleReady = pending?.kind === 'toggle' && settled?.kind === 'resolve' ? pending : null;

  // A pick holds only while its page still shows the parse it was found in:
  // an edit, an undo or a move elsewhere makes it name something else.
  const current = (picked: Picked | null) => (picked && keyAt(picked.pageIndex) === picked.key ? picked : null);
  const shownHovered = active ? current(hovered) : null;
  const shownSelected = active ? current(selected) : null;

  const failed = active ? wanted.map(({ index, key }) => ({ index, state: held.get(key) })).find(({ state }) => state?.status === 'failed') : undefined;
  const status = !active
    ? null
    : shownSelected
      ? describeItem({ ...shownSelected.item, pageIndex: shownSelected.pageIndex }, t)
      : failed?.state?.status === 'failed'
        ? t('content.readFailed', { page: failed.index + 1, reason: failed.state.message })
        : t('content.hint');

  return {
    active,
    stateAt,
    hovered: shownHovered,
    selected: shownSelected,
    hover,
    select,
    clear,
    choose,
    dropPress,
    hold,
    toggleReady,
    /** What is under `point` on page `index` in the read held now; `null` over nothing or while a step runs. */
    itemAt: pick,
    wants,
    follow,
    followAnswered,
    followEnded,
    followImage: followImageAt,
    followPath: followPathAt,
    /** Whether an edited run, image or path is still to be found again (its page not read yet). */
    following: following !== null,
    /** What is being found again, or `null`. */
    followingKind: following?.kind ?? null,
    /** The base every read is valid against (the cheap key of a run's font). */
    baseGeneration,
    /** The read page `index` shows now (`contentKey`): an item's id holds only for it. */
    keyAt,
    status,
  };
}

export type ContentMode = ReturnType<typeof useContentMode>;

/** What to find again of `item`, pressed while an edit lands: where it is (and a run's text). */
function soughtFor(item: ContentItem): Sought {
  switch (item.kind) {
    case 'run':
      return { kind: 'run', expected: item.rect, text: item.text, id: item.id };
    case 'image':
      return { kind: 'image', expected: item.rect, id: item.id };
    case 'path':
      return { kind: 'path', expected: item.rect, id: item.id };
  }
}

function samePick(a: Picked | null, b: Picked | null): boolean {
  if (!a || !b) return a === b;
  return a.key === b.key && sameItem(a.item, b.item);
}
