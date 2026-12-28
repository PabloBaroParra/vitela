import { describe, expect, it } from 'vitest';
import type { TextBlock } from '@vitela/core';
import { arrowed, isGone, isSameText, isWaiting, withGive, type Aim, type Held, type Origin, type View } from './heldFormat';
import type { Lineage } from './textLineage';

const text = (runIds: readonly number[], key = 'k', pageIndex = 0): Lineage => ({ current: { pageIndex, key, members: { runIds, imageIds: [], pathIds: [] }, paragraph: null } });
const view = (more: Partial<View> = {}): View => ({ keyAt: () => 'k', wants: () => true, seen: '0-0', ...more });
const from: Origin = { kind: 'text', text: text([1]) };
const aim: Aim = { kind: 'aim', pageIndex: 1, key: 'k', block: { runIds: [7] } as unknown as TextBlock, seen: '0-0', gives: null };
const step = (by: number, more: Origin = from): Held => ({ kind: 'step', by, from: more, seen: '0-0', gives: null });
const press: Held = { kind: 'press', pageIndex: 0, key: 'k', point: { x: 1, y: 1 }, seen: '0-0' };
const give: Held = { kind: 'give', text: text([1]), whole: false, letsGo: true, seen: '0-0' };

describe('what is held for the format', () => {
  it('is gone with the page it was for', () => {
    for (const held of [press, aim, step(1, { kind: 'page', pageIndex: 0, key: 'k' }), step(1, { kind: 'aim', aim })]) {
      expect(isGone(held, view())).toBe(false);
      expect(isGone(held, view({ keyAt: () => 'other' }))).toBe(true);
    }
  });

  it('is gone with its page out of reach, once the pages have moved', () => {
    const away = { wants: () => false };
    for (const held of [press, give, aim, step(1)]) {
      expect(isGone(held, view({ ...away, seen: '6-7' }))).toBe(true);
      // Not come to yet, or asked for from afar.
      expect(isGone(held, view(away))).toBe(false);
    }
  });

  it('is gone with a text that cannot be told any more', () => {
    expect(isGone({ ...give, text: { current: null } }, view())).toBe(true);
  });

  it('is for the very text it was asked for, whatever that is called now', () => {
    const named = text([1]);
    expect(isSameText(named, text([1]))).toBe(true);
    named.current = text([11], 'k2').current;
    expect(isSameText(named, text([11], 'k2'))).toBe(true);
    for (const another of [text([1]), text([11]), text([11, 12], 'k2'), text([11], 'k2', 1), null, { current: null }]) expect(isSameText(named, another)).toBe(false);
    expect(isSameText(null, null)).toBe(true);
  });

  it('adds arrows up, from the text the last one came to', () => {
    expect(arrowed(null, 1, from, '0-0')).toEqual(step(1));
    expect(arrowed(step(1), 1, from, '0-0')).toEqual(step(2));
    expect(arrowed(step(1), -1, from, '0-0')).toBeNull();
    expect(arrowed(aim, 1, from, '1-1')).toEqual({ ...step(1, { kind: 'aim', aim }), seen: '1-1' });
    expect(arrowed(step(1, { kind: 'aim', aim }), -1, from, '0-0')).toEqual(aim);
    // A newer arrow takes the place of the Enter before it.
    expect(arrowed(withGive(step(1), true), 1, from, '0-0')).toEqual(step(2));
  });

  it('keeps an Enter for where the arrow goes, and a save waits for no arrow alone', () => {
    expect(withGive(step(1), true)).toEqual({ ...step(1), gives: { letsGo: true } });
    expect(withGive(press, true)).toBeNull();
    expect(withGive(null, true)).toBeNull();
    expect([press, give, withGive(aim, false), withGive(step(1), true)].map(isWaiting)).toEqual([true, true, true, true]);
    expect([null, aim, step(1)].map(isWaiting)).toEqual([false, false, false]);
  });
});
