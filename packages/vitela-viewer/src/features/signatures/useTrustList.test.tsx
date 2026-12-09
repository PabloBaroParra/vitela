import { act, renderHook, waitFor } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { CertificateInfo } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { memoryTrustStorage } from './trustStore';
import { useTrustList } from './useTrustList';

const describeCertificate = async (der: Uint8Array): Promise<CertificateInfo | null> =>
  der[0] === 0x30 ? { commonName: `Signer ${der[1]}`, subject: `CN=Signer ${der[1]}`, notAfter: 1_000, der } : null;

describe('useTrustList', () => {
  it('shows a change made through another panel, and keeps its own feedback to itself', async () => {
    const engine = fakeEngine({ describeCertificate });
    const storage = memoryTrustStorage();
    const first = renderHook(() => useTrustList(engine, storage));
    const second = renderHook(() => useTrustList(engine, storage));
    await waitFor(() => expect(first.result.current.state.status).toBe('ready'));

    await act(() => second.result.current.trust(new Uint8Array([0x01])));

    expect(second.result.current.feedback).toEqual({ kind: 'unreadableSigner' });
    expect(first.result.current.feedback).toEqual({ kind: 'none' });
    await act(() => second.result.current.trust(new Uint8Array([0x30, 5])));
    expect(first.result.current.trusted).toEqual([new Uint8Array([0x30, 5])]);
    expect(first.result.current.state).toMatchObject({ status: 'ready', certificates: [{ commonName: 'Signer 5' }] });
  });

  it('keeps a failed change on screen after the list reloads', async () => {
    const storage = { ...memoryTrustStorage(), put: () => Promise.reject(new Error('quota exceeded')) };
    const engine = fakeEngine({ describeCertificate });
    const { result } = renderHook(() => useTrustList(engine, storage));
    await waitFor(() => expect(result.current.state.status).toBe('ready'));
    await act(() => result.current.trust(new Uint8Array([0x30, 1])));
    expect(result.current.feedback).toEqual({ kind: 'failed', message: 'quota exceeded' });
    expect(result.current.state.status).toBe('ready');
    await act(() => result.current.remove('none'));
    expect(result.current.feedback).toEqual({ kind: 'none' });
  });
});
