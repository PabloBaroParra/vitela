import { act, renderHook, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { CertificateInfo } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { memoryTrustStorage } from './trustStore';
import { useTrustList } from './useTrustList';

/** A "certificate" is any DER SEQUENCE; its common name is its second byte. */
const describeCertificate = vi.fn(
  async (der: Uint8Array): Promise<CertificateInfo | null> =>
    der[0] === 0x30 ? { commonName: `Signer ${der[1]}`, subject: `CN=Signer ${der[1]}`, notAfter: 1_000, der } : null,
);

function setup() {
  const storage = memoryTrustStorage();
  const engine = fakeEngine({ describeCertificate });
  const view = renderHook(() => useTrustList(engine, storage));
  const names = () => {
    const { state } = view.result.current;
    return state.status === 'ready' ? state.certificates.map((certificate) => certificate.commonName) : state.status;
  };
  return { ...view, storage, names };
}

const pem = (second: number) =>
  new TextEncoder().encode(`-----BEGIN CERTIFICATE-----\n${btoa(String.fromCharCode(0x30, second))}\n-----END CERTIFICATE-----\n`);

describe('useTrustList', () => {
  it('starts with what the storage keeps', async () => {
    const { names } = setup();
    await waitFor(() => expect(names()).toEqual([]));
  });

  it('imports every certificate of DER and PEM files, sorted by name, and reports files with none', async () => {
    const { result, names } = setup();
    await waitFor(() => expect(result.current.ready).toBe(true));
    const before = result.current.trusted;
    await act(() =>
      result.current.importFiles([
        { name: 'b.cer', bytes: new Uint8Array([0x30, 2]) },
        { name: 'a.pem', bytes: pem(1) },
        { name: 'notes.txt', bytes: new TextEncoder().encode('hello') },
      ]),
    );
    expect(names()).toEqual(['Signer 1', 'Signer 2']);
    expect(result.current.rejected).toEqual(['notes.txt']);
    expect(result.current.trusted).not.toBe(before);
    expect(result.current.trusted).toHaveLength(2);
  });

  it("trusts a signer's certificate once, however often it is added, and removes it", async () => {
    const { result, names, storage } = setup();
    await waitFor(() => expect(result.current.ready).toBe(true));
    await act(() => result.current.trust(new Uint8Array([0x30, 7])));
    await act(() => result.current.trust(new Uint8Array([0x30, 7])));
    expect(names()).toEqual(['Signer 7']);
    const [kept] = await storage.list();
    await act(() => result.current.remove(kept!.id));
    expect(names()).toEqual([]);
    expect(result.current.trusted).toEqual([]);
  });

  it('keeps a failed change on screen after the list reloads', async () => {
    const storage = { ...memoryTrustStorage(), put: () => Promise.reject(new Error('quota exceeded')) };
    const { result } = renderHook(() => useTrustList(fakeEngine({ describeCertificate }), storage));
    await waitFor(() => expect(result.current.ready).toBe(true));
    await act(() => result.current.trust(new Uint8Array([0x30, 1])));
    expect(result.current.failure).toBe('quota exceeded');
    expect(result.current.state.status).toBe('ready');
    await act(() => result.current.remove('none'));
    expect(result.current.failure).toBeNull();
  });

  it('says when the storage cannot be read', async () => {
    const engine = fakeEngine({ describeCertificate });
    const broken = { list: async () => Promise.reject(new Error('blocked')), put: async () => {}, remove: async () => {} };
    const { result } = renderHook(() => useTrustList(engine, broken));
    await waitFor(() => expect(result.current.state).toEqual({ status: 'failed', message: 'blocked' }));
    expect(result.current.trusted).toEqual([]);
  });
});
