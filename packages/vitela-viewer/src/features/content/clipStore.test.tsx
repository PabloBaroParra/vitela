import { act, renderHook } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { ContentClip } from '@vitela/core';
import { useClipStore } from './clipStore';

const clip = (name: string) => ({ name }) as unknown as ContentClip;

describe('whether a picture on the system clipboard is newer than the clip', () => {
  it('is not right after a copy, and is once the window was left', () => {
    const { result } = renderHook(() => useClipStore());
    act(() => result.current.keep(clip('a')));
    expect(result.current.pictureIsNewer()).toBe(false);
    act(() => void window.dispatchEvent(new Event('blur')));
    expect(result.current.pictureIsNewer()).toBe(true);
    act(() => result.current.keep(clip('b')));
    expect(result.current.pictureIsNewer()).toBe(false);
  });

  it('is once the copy’s own text took the place of what was there', () => {
    const { result } = renderHook(() => useClipStore());
    const [first, second] = [clip('a'), clip('b')];
    act(() => result.current.keep(first));
    act(() => result.current.keep(second));
    // The write of an earlier copy says nothing about this one.
    act(() => result.current.textWritten(first));
    expect(result.current.pictureIsNewer()).toBe(false);
    act(() => result.current.textWritten(second));
    expect(result.current.pictureIsNewer()).toBe(true);
  });
});
