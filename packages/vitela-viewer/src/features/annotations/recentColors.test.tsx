// The recent colours: their order and limit, and where they are kept.

import { act, cleanup, renderHook } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it } from 'vitest';
import type { Rgb } from '@vitela/core';
import { LayoutStorageContext, type LayoutStorage } from '../viewer/useSideColumns';
import { PALETTE } from './drawing';
import { hexOf } from './geometry';
import { parseRecent, RECENT_COLORS_KEY, useRecentColorsStore, withRecent } from './recentColors';

afterEach(cleanup);

const gray = (level: number): Rgb => ({ r: level, g: level, b: level });
const levels = (colors: readonly Rgb[]) => colors.map(({ r }) => r);
const kept = (...all: readonly number[]) => JSON.stringify(all.map((level) => hexOf(gray(level))));

function memoryStorage(initial: string | null = null) {
  const items = new Map(initial === null ? [] : [[RECENT_COLORS_KEY, initial]]);
  const storage: LayoutStorage = { getItem: (key) => items.get(key) ?? null, setItem: (key, value) => void items.set(key, value) };
  return { items, storage };
}

function store(storage: LayoutStorage | null) {
  const wrapper = ({ children }: { children: ReactNode }) => <LayoutStorageContext.Provider value={storage}>{children}</LayoutStorageContext.Provider>;
  const { result, unmount } = renderHook(() => useRecentColorsStore(), { wrapper });
  return { result, unmount, remember: (level: number) => act(() => result.current.remember(gray(level))) };
}

describe('withRecent', () => {
  const after = (...all: readonly number[]) => levels(all.map(gray).reduce<readonly Rgb[]>(withRecent, []));

  it('keeps the newest first, each once, and six at most', () => {
    expect(after(1, 2, 3)).toEqual([3, 2, 1]);
    expect(after(1, 2, 3, 1)).toEqual([1, 3, 2]);
    expect(after(1, 2, 3, 4, 5, 6, 7, 8)).toEqual([8, 7, 6, 5, 4, 3]);
  });

  it('leaves out the colours of the palette, which are always offered', () => {
    expect(PALETTE.reduce<readonly Rgb[]>((recent, { color }) => withRecent(recent, color), [gray(1)])).toEqual([gray(1)]);
  });
});

describe('parseRecent', () => {
  it('reads what was kept, without repeats, palette colours or more than six', () => {
    expect(levels(parseRecent(kept(1, 2, 1, 0, 3, 4, 5, 6, 7)))).toEqual([1, 2, 3, 4, 5, 6]);
  });

  it('takes nothing from rubbish, and the colours among it', () => {
    for (const text of [null, '', 'rubbish', 'null', '7', '{"a":1}', '"#010101"']) expect(parseRecent(text)).toEqual([]);
    expect(levels(parseRecent('["#010101", 5, null, "#12", "red", ["#020202"], "#030303"]'))).toEqual([1, 3]);
  });
});

describe('useRecentColorsStore', () => {
  it('is kept between visits', () => {
    const { storage } = memoryStorage();
    const first = store(storage);
    first.remember(1);
    first.remember(2);
    first.unmount();
    expect(levels(store(storage).result.current.colors)).toEqual([2, 1]);
  });

  it('lasts the visit where nothing is kept, is refused or is full', () => {
    const refuse = () => {
      throw new DOMException('no', 'SecurityError');
    };
    const full: LayoutStorage = { getItem: () => kept(9), setItem: refuse };
    for (const [storage, before] of [[null, []], [{ getItem: refuse, setItem: refuse }, []], [full, [9]]] as const) {
      const { result, remember } = store(storage);
      remember(1);
      remember(2);
      expect(levels(result.current.colors)).toEqual([2, 1, ...before]);
    }
  });

  it('adds to what another window kept meanwhile, and shows it when told', () => {
    const { storage, items } = memoryStorage(kept(1));
    const { result, remember } = store(storage);
    items.set(RECENT_COLORS_KEY, kept(5, 1));
    remember(2);
    expect(levels(result.current.colors)).toEqual([2, 5, 1]);

    items.set(RECENT_COLORS_KEY, kept(7, 2));
    act(() => void window.dispatchEvent(new StorageEvent('storage', { key: 'other' })));
    expect(levels(result.current.colors)).toEqual([2, 5, 1]);
    act(() => void window.dispatchEvent(new StorageEvent('storage', { key: RECENT_COLORS_KEY })));
    expect(levels(result.current.colors)).toEqual([7, 2]);
  });
});
