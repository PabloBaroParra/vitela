// The colour chosen in the browser's own picker, as one choice.
//
// - The picker sends `input` while a colour is moved about in it and `change`
//   once it is let go, but some browsers send several changes: the choice
//   waits for them to rest, or for a press outside, a key, a save or its
//   control going away, whichever is first.
// - Chromium sends the press that closes the picker to the page before the
//   `change`, and that press may take the control away or begin a stroke. So
//   the press, or the control going away, takes the colour last shown, and
//   the `change` that comes after says nothing new.
// - Escape puts back the colour the picker began with: nothing is chosen.
// - The picker holds its own value while the user is on it: a colour that
//   changes meanwhile is written in it once they are not.

import { useCallback, useEffect, useLayoutEffect, useRef, type RefObject } from 'react';
import type { Rgb } from '@vitela/core';
import { useSaveWaitsFor } from '../save/MarkDirtyContext';
import { hexOf, rgbOf } from './geometry';

/** How long the browser's picker must rest before its colour goes in. */
export const PICKER_REST_MS = 300;

interface Picking {
  /** Let go in the picker, and waiting. */
  chosen: Rgb | null;
  /** Shown in the picker since, and not let go. */
  moved: Rgb | null;
  /** The value the picker would go back to. */
  base: string;
  /** The user is on it: it may be open. */
  on: boolean;
  /** `moved` was taken, or given up, ahead of its `change`. */
  spent: boolean;
  rest: ReturnType<typeof setTimeout> | undefined;
}

/**
 * Follows the picker `input`, which shows `color`: `onPick` gets each choice,
 * and ends once it is made or refused. A press in `own` leaves the choice
 * waiting, for what is pressed there to replace (`drop`).
 */
export function usePickedColor(
  input: RefObject<HTMLInputElement | null>,
  own: RefObject<Element | null>,
  color: Rgb,
  onPick: (color: Rgb) => void | Promise<unknown>,
) {
  const hex = hexOf(color);
  const now = useRef<Picking>({ chosen: null, moved: null, base: hex, on: false, spent: false, rest: undefined });
  const shown = useRef(hex);
  const pick = useRef(onPick);
  /** Writes the colour there is in the picker, unless the user is on it. */
  const show = useCallback(() => {
    const picking = now.current;
    if (!input.current || picking.on || picking.moved) return;
    input.current.value = picking.base = shown.current;
  }, [input]);
  useLayoutEffect(() => {
    pick.current = onPick;
  });
  useLayoutEffect(() => {
    shown.current = hex;
    show();
  }, [hex, show]);

  const clear = useCallback(() => {
    const picking = now.current;
    clearTimeout(picking.rest);
    picking.spent = picking.moved !== null;
    picking.chosen = picking.moved = null;
  }, []);
  const give = useCallback((choice: Rgb | null) => choice && void Promise.resolve(pick.current(choice)).then(show), [show]);
  /** Takes the colour let go in the picker, if one waits. */
  const take = useCallback(() => {
    const picking = now.current;
    const { chosen } = picking;
    clearTimeout(picking.rest);
    picking.chosen = null;
    give(chosen);
  }, [give]);
  /** Takes the colour last shown in the picker, let go or not. */
  const takeShown = useCallback(() => {
    const { moved, chosen } = now.current;
    clear();
    give(moved ?? chosen);
  }, [clear, give]);
  /** The user is on the picker no more. */
  const leave = useCallback(() => {
    now.current.on = false;
    show();
  }, [show]);
  const drop = useCallback(() => {
    clear();
    leave();
  }, [clear, leave]);

  useEffect(() => {
    const picker = input.current;
    if (!picker) return;
    const picking = now.current;
    const page = picker.ownerDocument.defaultView!;
    const rest = () => {
      clearTimeout(picking.rest);
      picking.rest = setTimeout(take, PICKER_REST_MS);
    };
    const opened = () => {
      picking.on = true;
      picking.base = picker.value;
    };
    const moved = () => {
      picking.on = true;
      picking.spent = false;
      clearTimeout(picking.rest);
      picking.moved = picker.value === picking.base ? null : rgbOf(picker.value);
      if (!picking.moved && picking.chosen) rest();
    };
    const changed = () => {
      picking.on = false;
      if (picking.spent) {
        picking.spent = false;
        show();
        return;
      }
      picking.chosen = rgbOf(picker.value);
      picking.moved = null;
      picking.base = picker.value;
      rest();
    };
    const pressed = (event: Event) => {
      if (own.current?.contains(event.target as Node)) return;
      takeShown();
      leave();
    };
    const typed = (event: KeyboardEvent) => {
      // A key the page hears went to no picker: it is closed.
      if (event.key === 'Escape') picking.moved = null;
      take();
      leave();
    };
    picker.addEventListener('click', opened);
    picker.addEventListener('input', moved);
    picker.addEventListener('change', changed);
    page.addEventListener('pointerdown', pressed, true);
    page.addEventListener('keydown', typed, true);
    return () => {
      picker.removeEventListener('click', opened);
      picker.removeEventListener('input', moved);
      picker.removeEventListener('change', changed);
      page.removeEventListener('pointerdown', pressed, true);
      page.removeEventListener('keydown', typed, true);
      takeShown();
    };
  }, [input, own, show, take, takeShown, leave]);

  // The queue the choice goes in is waited for as it is asked: first this.
  const settled = useCallback(() => (take(), Promise.resolve()), [take]);
  useSaveWaitsFor(settled);
  /** The focus left the picker, for something outside `own`. */
  const left = useCallback(() => {
    take();
    leave();
  }, [take, leave]);
  return { left, drop };
}
