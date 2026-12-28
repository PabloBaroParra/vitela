// What the "Edit content" mode's edit containers share (`useTextRunEditing`,
// `useImageEditing`): the viewer's edit queue they record their steps on,
// the guard each step runs at its turn, and the arrow presses held while a
// step runs.

import { useCallback, useEffect, useRef } from 'react';
import type { Edit, EditedDocument, PageRect } from '@vitela/core';
import { pageKey, type ApplyOptions, type Session } from '../annotations/useAnnotationEdits';
import { wayTo, type Place } from './snapping';

/** What the content edits need of the viewer's edit queue (`useAnnotationEdits`). */
export interface ContentQueue {
  readonly pending: boolean;
  readonly apply: (
    build: (session: Session) => Edit | null,
    shownByCaller?: readonly string[],
    /** Gets the edited document in the same step, before it is reported; what it answers is waited for. */
    onApplied?: (edited: EditedDocument) => void | Promise<void>,
    options?: ApplyOptions,
  ) => Promise<unknown>;
  readonly notify: (message: string) => void;
}

/** Whether a step the queue answered for went in. */
export function changed(outcome: unknown): boolean {
  return typeof outcome === 'object' && outcome !== null && (outcome as { status?: unknown }).status === 'changed';
}

/** Why a step the queue answered for did not go in, in the words it was shown with; `null` when it did. */
export function refusedWith(outcome: unknown): string | null {
  const { message } = (outcome ?? {}) as { message?: unknown };
  return typeof message === 'string' ? message : null;
}

/**
 * Records `edit` as one step that, when its turn comes, checks the page at
 * `pageIndex` is still the one the item was selected on (`expectedPageKey`):
 * refused with `pageChanged` otherwise.
 */
export function useGuardedApply(queue: ContentQueue, pageChanged: string) {
  const { apply } = queue;
  return useCallback(
    (pageIndex: number, expectedPageKey: string, edit: Edit) => {
      void apply((session) => {
        if (pageKey(session.info, pageIndex) !== expectedPageKey) throw new Error(pageChanged);
        return edit;
      });
    },
    [apply, pageChanged],
  );
}

/**
 * Whether the pages take `key` and do nothing with it while a cut is being
 * read: a Delete, a Backspace or an arrow would edit what the cut is about
 * to remove. Every other key (Escape, a disarm, a key the browser has a use
 * for) goes on as it would.
 */
export function heldWhileClipping(key: string): boolean {
  return key === 'Delete' || key === 'Backspace' || key.startsWith('Arrow');
}

/** A move held: to a place, if a drop is part of it, and by how much from there. */
interface HeldMove {
  readonly to: Place | null;
  readonly dx: number;
  readonly dy: number;
}
const STILL: HeldMove = { to: null, dx: 0, dy: 0 };

/**
 * A move of the selected item by `send`, with the presses made while a step
 * runs (`busy`) held and added up when they are for the item (`holding`: it
 * is selected, or being found again), then sent as one move once nothing
 * runs — if the item was found again (`box`, the one it has now); a selection
 * lost meanwhile drops them. With `after`, a step for the item was asked for
 * just before (no render knows it yet): the move is held for that one too, and
 * a drop shown at `to` ends there whatever that step makes of the box.
 */
export function useHeldMove(busy: boolean, holding: boolean, box: PageRect | null, send: (dx: number, dy: number) => void) {
  const held = useRef(STILL);
  const move = useCallback(
    (dx: number, dy: number, after = false, to: Place | null = null) => {
      if (!busy && !after) return send(dx, dy);
      // While the moved item is found again its old pick no longer holds,
      // but the presses meanwhile are still for it.
      if (holding) held.current = to ? { to, dx: 0, dy: 0 } : { ...held.current, dx: held.current.dx + dx, dy: held.current.dy + dy };
    },
    [busy, holding, send],
  );
  useEffect(() => {
    if (busy || held.current === STILL) return;
    const { to, dx, dy } = held.current;
    held.current = STILL;
    if (!box) return;
    const way = to ? wayTo(to, box) : { dx: 0, dy: 0 };
    if (way.dx + dx !== 0 || way.dy + dy !== 0) send(way.dx + dx, way.dy + dy);
  }, [busy, box, send]);
  return move;
}
