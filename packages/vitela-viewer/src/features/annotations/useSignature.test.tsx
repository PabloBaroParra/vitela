import { act, renderHook, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { describe, expect, it, vi } from 'vitest';
import { imageType } from './stamps';
import { SignatureContext, useSignatureStore } from './signatureStore';
import { useSignature } from './useSignature';

const STROKES = [
  [
    { x: 10, y: 10 },
    { x: 200, y: 60 },
  ],
];

const fileBytes = async (file: File) => new Uint8Array(await file.arrayBuffer());

describe('useSignature', () => {
  it('opens the pad; Use turns the strokes into a PNG, keeps it and arms the stamp with it', async () => {
    const arm = vi.fn();
    const { result } = renderHook(() => useSignature(arm));
    expect(result.current.shown).toBe(false);
    expect(result.current.hasLast).toBe(false);
    act(() => result.current.open());
    expect(result.current.shown).toBe(true);
    await act(() => result.current.accept(STROKES));
    expect(result.current.shown).toBe(false);
    expect(arm).toHaveBeenCalledTimes(1);
    const file = arm.mock.calls[0]![0] as File;
    expect(file.name).toBe('signature.png');
    expect(file.type).toBe('image/png');
    expect(imageType(await fileBytes(file))).toBe('image/png');
    expect(result.current.hasLast).toBe(true);
  });

  it('Use last signature arms the kept PNG again without drawing', async () => {
    const arm = vi.fn();
    const { result } = renderHook(() => useSignature(arm));
    act(() => result.current.open());
    await act(() => result.current.accept(STROKES));
    act(() => result.current.open());
    act(() => result.current.reuse());
    expect(result.current.shown).toBe(false);
    expect(arm).toHaveBeenCalledTimes(2);
    const [first, second] = arm.mock.calls.map(([file]) => file as File);
    expect(await fileBytes(second!)).toEqual(await fileBytes(first!));
  });

  it('an empty pad arms nothing; Cancel closes it', async () => {
    const arm = vi.fn();
    const { result } = renderHook(() => useSignature(arm));
    act(() => result.current.open());
    await act(() => result.current.accept([]));
    act(() => result.current.reuse());
    expect(arm).not.toHaveBeenCalled();
    act(() => result.current.open());
    act(() => result.current.cancel());
    expect(result.current.shown).toBe(false);
  });

  it('keeps the signature on the session: a viewer mounted again under the same store still has it', async () => {
    const { result: store } = renderHook(() => useSignatureStore());
    const wrapper = ({ children }: { children: ReactNode }) => (
      <SignatureContext.Provider value={store.current}>{children}</SignatureContext.Provider>
    );
    const first = renderHook(() => useSignature(vi.fn()), { wrapper });
    await act(() => first.result.current.accept(STROKES));
    first.unmount();
    await waitFor(() => expect(store.current.signature).not.toBeNull());
    const arm = vi.fn();
    const second = renderHook(() => useSignature(arm), { wrapper });
    expect(second.result.current.hasLast).toBe(true);
    act(() => second.result.current.reuse());
    expect(arm).toHaveBeenCalledTimes(1);
  });
});
