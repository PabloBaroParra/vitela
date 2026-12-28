// Container of the "Edit content" mode's several-item selection (B26 T-262):
// what a marquee drag over a page or a SHIFT/CTRL+click gathers there — text
// runs, images, shapes — held by the read it was made in, and found again
// once an edit of it (a move, a paste) has landed and the page is read anew.
//
// The single selection stays `useContentMode`'s, and every edit of one item
// works on it as before: a group of one made by a press or a marquee is that
// single selection, so its toolbar and handles show. A paste is the
// exception, as in the GTK and Windows shells: what it added is a group
// (dragging it moves the paste itself), unless it is one image alone, which
// is selected the way a click selects it (Replace, Delete).

import { useCallback, useEffect, useRef, useState } from 'react';
import type { ContentItem, PageContent, PagePoint, PageRect } from '@vitela/core';
import { itemAt, sameBase, samePage } from './contentModel';
import type { Lineage } from './textLineage';
import type { ContentMode } from './useContentMode';
import { useT } from '../../i18n/LocaleContext';
import { answeredItems, describeGroup, foundAgain, gathered, membersOf, pastedItems, regathered, soughtOf, toggled, type AnswerSlot, type Sought } from './selection';

/** Several items of one page, with the read they were found in. */
export interface ContentGroup {
  readonly pageIndex: number;
  readonly key: string;
  readonly items: readonly ContentItem[];
}

/** What is selected now, on one page: the group (`grouped`), or the one item. */
export interface Held {
  readonly pageIndex: number;
  readonly items: readonly ContentItem[];
  readonly grouped: boolean;
}

/** What to select instead of a copy, if it is `inUse` (being dragged) by the time the copy is read. */
export interface Unless {
  readonly shown: Held;
  readonly inUse: () => boolean;
}

/** What an edit of the group leaves to select again once its page is read anew. */
type Target =
  | { readonly kind: 'moved'; readonly sought: readonly Sought[]; readonly grouped: boolean }
  /** The edit itself says what the members are called after it. */
  | { readonly kind: 'answered'; readonly slot: AnswerSlot }
  /** `chosen` in the page as it was before the edit of `edited`, which says in `slot` what those are called now; `names` is told what `chosen` are. */
  | { readonly kind: 'regathered'; readonly slot: AnswerSlot; readonly edited: readonly ContentItem[]; readonly chosen: readonly ContentItem[]; readonly names?: Lineage }
  | { readonly kind: 'pasted'; readonly landed: PageRect; readonly before: PageContent | null; readonly unless?: Unless };

interface GroupFollow {
  readonly pageIndex: number;
  /** The key its page had when the edit was asked for. */
  readonly fromKey: string;
  readonly target: Target;
  /** Whether a step was seen running since: until then, an unchanged key means nothing yet. */
  readonly seenPending: boolean;
}

/** The pages as they were read when a press asked for an edit that gives their items other names. */
interface Before {
  readonly slot: AnswerSlot;
  readonly keyAt: ContentMode['keyAt'];
  readonly stateAt: ContentMode['stateAt'];
  readonly selectionOn: (pageIndex: number) => readonly ContentItem[];
}

interface ContentGroupInput {
  readonly content: ContentMode;
  /** Whether a step of the viewer's edit queue is running. */
  readonly paused: boolean;
}

export function useContentGroup({ content, paused }: ContentGroupInput) {
  const t = useT();
  const [group, setGroup] = useState<ContentGroup | null>(null);
  const [follow, setFollow] = useState<GroupFollow | null>(null);
  const { keyAt, stateAt, choose, clear: clearSingle, wants, active } = content;

  /**
   * Holds `items` of page `pageIndex` (read `key`) as the selection: none
   * clears it, one is the single selection unless `asGroup`, more are a group.
   */
  const settle = useCallback(
    (pageIndex: number, key: string, items: readonly ContentItem[], asGroup = false) => {
      const [only] = items;
      if (only && items.length === 1 && !asGroup) {
        setGroup(null);
        choose({ pageIndex, key, item: only });
        return;
      }
      clearSingle();
      setGroup(items.length > 0 ? { pageIndex, key, items } : null);
    },
    [choose, clearSingle],
  );

  const shown = active && group && keyAt(group.pageIndex) === group.key ? group : null;
  /** What is selected on page `pageIndex` now: the group, or the single item. */
  const selectionOn = useCallback(
    (pageIndex: number): readonly ContentItem[] => {
      if (shown) return shown.pageIndex === pageIndex ? shown.items : [];
      const single = content.selected;
      return single && single.pageIndex === pageIndex ? [single.item] : [];
    },
    [shown, content.selected],
  );

  const before = useRef<Before | null>(null);
  /**
   * Says that a press has just asked for an edit of what is selected, which
   * answers in `slot`: that press, and a marquee dragged from it, select what
   * was there when it was made, found again once the edit has landed.
   */
  const renaming = useCallback(
    (slot: AnswerSlot) => {
      before.current = { slot, keyAt, stateAt, selectionOn };
    },
    [keyAt, stateAt, selectionOn],
  );
  /**
   * Selects what `choose` picks of page `pageIndex` as it was before the edit
   * said by `renaming`, once that has landed; `false` when there is none.
   */
  const chooseBefore = useCallback(
    (pageIndex: number, choose: (content: PageContent, selected: readonly ContentItem[]) => readonly ContentItem[] | null, names?: Lineage) => {
      const was = before.current;
      const fromKey = was?.keyAt(pageIndex);
      const state = was?.stateAt(pageIndex);
      if (!was || fromKey === undefined || state?.status !== 'ready') return false;
      const edited = was.selectionOn(pageIndex);
      const chosen = choose(state.content, edited);
      if (!chosen) return true;
      settle(pageIndex, fromKey, chosen);
      setFollow({ pageIndex, fromKey, target: { kind: 'regathered', slot: was.slot, edited, chosen, names }, seenPending: false });
      return true;
    },
    [settle],
  );
  // Once a page reads anew, that is what a press goes by.
  useEffect(() => {
    if (!paused) before.current = null;
  }, [paused, stateAt]);

  /**
   * A SHIFT/CTRL+click: the item under `point` joins the selection on its
   * page, or leaves it. On a page not read yet it is held until the read
   * lands (see `pendingPress`); any press held before it is let go.
   */
  const toggle = useCallback(
    (pageIndex: number, point: PagePoint) => {
      const joined = chooseBefore(pageIndex, (was, selected) => {
        const item = itemAt(was, point);
        return item && toggled(selected, item);
      });
      if (joined) return;
      if (content.hold('toggle', pageIndex, point)) return;
      const picked = content.itemAt(pageIndex, point);
      if (!picked) return;
      setFollow(null);
      settle(pageIndex, picked.key, toggled(selectionOn(pageIndex), picked.item));
    },
    [content, settle, selectionOn, chooseBefore],
  );

  /** A marquee over `area` of page `pageIndex`: what it touches is selected, added to what is (`additive`). */
  const gather = useCallback(
    (pageIndex: number, area: PageRect, additive: boolean) => {
      const joined = (read: PageContent, selected: readonly ContentItem[]) => {
        let items = additive ? [...selected] : [];
        for (const item of gathered(read, area)) if (!items.some((member) => member.kind === item.kind && member.id === item.id)) items = [...items, item];
        return items;
      };
      if (chooseBefore(pageIndex, joined)) return;
      const key = keyAt(pageIndex);
      const state = stateAt(pageIndex);
      if (key === undefined || state?.status !== 'ready') return;
      setFollow(null);
      settle(pageIndex, key, joined(state.content, selectionOn(pageIndex)));
    },
    [keyAt, stateAt, settle, selectionOn, chooseBefore],
  );

  // A SHIFT/CTRL press held for its page toggles there once that page is read.
  const { toggleReady } = content;
  useEffect(() => {
    if (toggleReady) toggle(toggleReady.pageIndex, toggleReady.point);
  }, [toggleReady, toggle]);

  // Like the single selection's clear, it lets a press held for its page go
  // (Escape on a group never reaches that one).
  const { dropPress } = content;
  const clear = useCallback(() => {
    setGroup(null);
    setFollow(null);
    dropPress();
  }, [dropPress]);
  // Leaving the mode lets it go.
  useEffect(() => {
    if (!active) clear();
  }, [active, clear]);

  /**
   * Selects `items` of page `pageIndex`, as its read `key` names them, as a
   * marquee over just them would: found again when an edit said by `renaming`
   * is on its way. Answers what they are called, then too (`null` once one
   * of them cannot be told).
   */
  const pick = useCallback(
    (pageIndex: number, key: string, items: readonly ContentItem[]): Lineage => {
      const names: Lineage = { current: { pageIndex, key, members: membersOf(items), paragraph: null } };
      if (before.current?.keyAt(pageIndex) === key && chooseBefore(pageIndex, () => items, names)) return names;
      setFollow(null);
      settle(pageIndex, key, items);
      return names;
    },
    [settle, chooseBefore],
  );

  /** Selects the group again where a move by `dx, dy` puts it. Call it with the edit, before the step lands. */
  const followMoved = useCallback(
    (moved: ContentGroup, dx: number, dy: number) => {
      setFollow({ pageIndex: moved.pageIndex, fromKey: moved.key, target: { kind: 'moved', sought: soughtOf(moved.items, dx, dy), grouped: true }, seenPending: false });
    },
    [],
  );
  /** Selects again, where it is, what is selected while a step that leaves it alone runs. Call it with that step. */
  const followKept = useCallback(
    ({ pageIndex, items, grouped }: Held) => {
      const fromKey = keyAt(pageIndex);
      if (fromKey === undefined) return;
      setFollow({ pageIndex, fromKey, target: { kind: 'moved', sought: soughtOf(items, 0, 0), grouped }, seenPending: false });
    },
    [keyAt],
  );
  /**
   * Selects the group on page `pageIndex` again by what the edit answers in
   * `slot` (nothing when one of it cannot be told). Call it with the edit;
   * again with the same slot for an edit that follows it.
   */
  const followAnswered = useCallback(
    (pageIndex: number, slot: AnswerSlot) => {
      const fromKey = keyAt(pageIndex);
      setFollow((waiting) => {
        if (waiting?.target.kind === 'answered' && waiting.target.slot === slot) return { ...waiting, seenPending: false };
        return fromKey === undefined ? null : { pageIndex, fromKey, target: { kind: 'answered', slot }, seenPending: false };
      });
    },
    [keyAt],
  );
  /** As `ContentMode.followEnded`, of a group. */
  const followEnded = useCallback((slot: AnswerSlot) => {
    setFollow((waiting) => (waiting?.target.kind === 'answered' && waiting.target.slot === slot ? { ...waiting, seenPending: true } : waiting));
  }, []);
  /** Selects what a paste added at `landed` on page `pageIndex`, once it is read (see `Unless`). Call it with the paste. */
  const followPasted = useCallback(
    (pageIndex: number, landed: PageRect, unless?: Unless) => {
      const fromKey = keyAt(pageIndex);
      // What was pending before it, so only what the paste itself added is selected.
      const state = stateAt(pageIndex);
      const before = state?.status === 'ready' ? state.content : null;
      setFollow(fromKey === undefined ? null : { pageIndex, fromKey, target: { kind: 'pasted', landed, before, unless }, seenPending: false });
    },
    [keyAt, stateAt],
  );

  useEffect(() => {
    if (!follow) return;
    // A page the mode no longer reads would never be read again for it.
    if (!active || !wants(follow.pageIndex)) return void setFollow(null);
    if (paused) {
      if (!follow.seenPending) setFollow({ ...follow, seenPending: true });
      return;
    }
    const key = keyAt(follow.pageIndex);
    // An undo put another page there, or turned it: what was edited is not looked for on it.
    if (key === undefined || !samePage(key, follow.fromKey)) return void setFollow(null);
    // The edit changed nothing (or was refused): what was selected still holds.
    if (key === follow.fromKey) {
      if (follow.seenPending) setFollow(null);
      return;
    }
    const state = stateAt(follow.pageIndex);
    if (state === undefined || state.status === 'loading') return;
    setFollow(null);
    if (state.status !== 'ready') return;
    const { target } = follow;
    if (target.kind === 'moved') {
      // A group stays one, even of one item: dragging it again moves a paste as a whole.
      settle(follow.pageIndex, key, foundAgain(state.content, target.sought, sameBase(key, follow.fromKey)), target.grouped);
      return;
    }
    if (target.kind === 'regathered') {
      const { slot, edited, chosen, names } = target;
      const items = regathered(state.content, key, slot.current, edited, chosen);
      if (names) names.current = items.length === chosen.length ? { pageIndex: follow.pageIndex, key, members: membersOf(items), paragraph: null } : null;
      return settle(follow.pageIndex, key, items);
    }
    if (target.kind === 'answered') return settle(follow.pageIndex, key, answeredItems(state.content, key, target.slot.current), true);
    if (target.unless?.inUse()) {
      const { items, grouped } = target.unless.shown;
      settle(follow.pageIndex, key, foundAgain(state.content, soughtOf(items, 0, 0), sameBase(key, follow.fromKey)), grouped);
      return;
    }
    const pasted = pastedItems(state.content, target.landed, target.before);
    settle(follow.pageIndex, key, pasted, !(pasted.length === 1 && pasted[0]!.kind === 'image'));
  }, [follow, active, wants, paused, keyAt, stateAt, settle]);

  return {
    group: shown,
    /** Whether an edit of the group is still to be found again (its page not read yet). */
    following: follow !== null,
    /** What the status line says about the group; `null` without one. */
    status: shown ? describeGroup(shown.items.length, shown.pageIndex, t) : null,
    toggle,
    gather,
    pick,
    clear,
    followMoved,
    followKept,
    followAnswered,
    followEnded,
    renaming,
    followPasted,
  };
}

export type ContentGroupState = ReturnType<typeof useContentGroup>;
