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
  it('Use turns the strokes into a PNG, keeps it, arms the stamp with it and closes the pad', async () => {
    const arm = vi.fn();
    const done = vi.fn();
    const { result } = renderHook(() => useSignature(arm, done));
    expect(result.current.hasLast).toBe(false);
    await act(() => result.current.accept(STROKES));
    expect(done).toHaveBeenCalledTimes(1);
    expect(arm).toHaveBeenCalledTimes(1);
    const file = arm.mock.calls[0]![0] as File;
    expect(file.name).toBe('signature.png');
    expect(file.type).toBe('image/png');
    expect(imageType(await fileBytes(file))).toBe('image/png');
    expect(result.current.hasLast).toBe(true);
    expect(result.current.busy).toBe(false);
  });

  it('Use last signature arms the kept PNG again without drawing', async () => {
    const arm = vi.fn();
    const done = vi.fn();
    const { result } = renderHook(() => useSignature(arm, done));
    await act(() => result.current.accept(STROKES));
    act(() => result.current.reuse());
    expect(done).toHaveBeenCalledTimes(2);
    expect(arm).toHaveBeenCalledTimes(2);
    const [first, second] = arm.mock.calls.map(([file]) => file as File);
    expect(await fileBytes(second!)).toEqual(await fileBytes(first!));
  });

  it('an empty pad arms nothing; nothing to reuse arms nothing; Cancel closes it', async () => {
    const arm = vi.fn();
    const done = vi.fn();
    const { result } = renderHook(() => useSignature(arm, done));
    await act(() => result.current.accept([]));
    act(() => result.current.reuse());
    expect(arm).not.toHaveBeenCalled();
    expect(done).toHaveBeenCalledTimes(1);
    act(() => result.current.cancel());
    expect(done).toHaveBeenCalledTimes(2);
  });

  it('keeps the signature on the session: a viewer mounted again under the same store still has it', async () => {
    const { result: store } = renderHook(() => useSignatureStore());
    const wrapper = ({ children }: { children: ReactNode }) => (
      <SignatureContext.Provider value={store.current}>{children}</SignatureContext.Provider>
    );
    const first = renderHook(() => useSignature(vi.fn(), vi.fn()), { wrapper });
    await act(() => first.result.current.accept(STROKES));
    first.unmount();
    await waitFor(() => expect(store.current.signature).not.toBeNull());
    const arm = vi.fn();
    const second = renderHook(() => useSignature(arm, vi.fn()), { wrapper });
    expect(second.result.current.hasLast).toBe(true);
    act(() => second.result.current.reuse());
    expect(arm).toHaveBeenCalledTimes(1);
  });
});
