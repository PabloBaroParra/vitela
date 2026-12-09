import { describe, expect, it, vi } from 'vitest';
import type { CertificateInfo } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { memoryTrustStorage, type TrustedCertificateStorage } from './trustStore';
import { trustListFor, type PickedFile } from './trustList';

/** A "certificate" is any DER SEQUENCE; its common name is its second byte. */
const describeCertificate = async (der: Uint8Array): Promise<CertificateInfo | null> =>
  der[0] === 0x30 ? { commonName: `Signer ${der[1]}`, subject: `CN=Signer ${der[1]}`, notAfter: 1_000, der } : null;

const file = (name: string, bytes: Uint8Array | string): PickedFile => ({
  name,
  arrayBuffer: async () => (typeof bytes === 'string' ? new TextEncoder().encode(bytes) : bytes).slice().buffer as ArrayBuffer,
});

const pem = (...seconds: number[]) =>
  seconds
    .map((second) => `-----BEGIN CERTIFICATE-----\n${btoa(String.fromCharCode(0x30, second))}\n-----END CERTIFICATE-----\n`)
    .join('');

function setup(storage: TrustedCertificateStorage = memoryTrustStorage()) {
  const engine = fakeEngine({ describeCertificate });
  const list = trustListFor(engine, storage);
  const changed = vi.fn();
  const stop = list.subscribe(changed);
  const names = () => {
    const { state } = list.getSnapshot();
    return state.status === 'ready' ? state.certificates.map((certificate) => certificate.commonName) : state.status;
  };
  const loaded = () => vi.waitFor(() => expect(list.getSnapshot().state.status).not.toBe('loading'));
  return { engine, storage, list, changed, stop, names, loaded };
}

describe('the trust list', () => {
  it('is one list for every panel of the same engine and storage', async () => {
    const { engine, storage, list, loaded } = setup();
    await loaded();
    const other = trustListFor(engine, storage);
    expect(other).toBe(list);
    await other.trust(new Uint8Array([0x30, 7]));
    expect(list.getSnapshot().trusted).toEqual([new Uint8Array([0x30, 7])]);
  });

  it('is not known while it loads, and knows nothing when it cannot be read', async () => {
    const broken = { ...memoryTrustStorage(), list: () => Promise.reject(new Error('blocked')) };
    const { list, loaded } = setup(broken);
    expect(list.getSnapshot()).toMatchObject({ state: { status: 'loading' }, trusted: null });
    await loaded();
    expect(list.getSnapshot()).toMatchObject({ state: { status: 'failed', message: 'blocked' }, trusted: [] });
  });

  it('names each certificate from its DER as kept, leaving out any that no longer reads', async () => {
    const storage = memoryTrustStorage([
      { id: 'b', der: new Uint8Array([0x30, 2]) },
      { id: 'a', der: new Uint8Array([0x30, 1]) },
      { id: 'garbage', der: new Uint8Array([0x99]) },
    ]);
    const { names, loaded, list } = setup(storage);
    await loaded();
    expect(names()).toEqual(['Signer 1', 'Signer 2']);
    expect(list.getSnapshot().trusted).toHaveLength(2);
  });

  it('loads again when the storage says another window changed it', async () => {
    let changedElsewhere = () => {};
    const storage = memoryTrustStorage();
    const watched: TrustedCertificateStorage = {
      ...storage,
      subscribe: (onChange) => {
        changedElsewhere = onChange;
        return () => {
          changedElsewhere = () => {};
        };
      },
    };
    const { names, loaded, stop } = setup(watched);
    await loaded();
    await storage.put({ id: 'x', der: new Uint8Array([0x30, 4]) });
    changedElsewhere();
    await vi.waitFor(() => expect(names()).toEqual(['Signer 4']));
    stop();
    changedElsewhere();
  });

  it('imports every certificate of DER and PEM files, and says which held none and which only some', async () => {
    const { list, names, loaded } = setup();
    await loaded();
    const feedback = await list.importFiles([
      file('b.cer', new Uint8Array([0x30, 2])),
      file('a.pem', pem(1)),
      file('bundle.pem', `${pem(3)}-----BEGIN CERTIFICATE-----\n!!!\n-----END CERTIFICATE-----\n`),
      file('notes.txt', 'hello'),
    ]);
    expect(feedback).toEqual({ kind: 'imported', refused: ['notes.txt'], partly: ['bundle.pem'] });
    expect(names()).toEqual(['Signer 1', 'Signer 2', 'Signer 3']);
  });

  it('counts a certificate the core does not recognise as a part not imported', async () => {
    const { list, loaded } = setup();
    await loaded();
    // 0x31 is not a certificate to the fake core.
    const bundle = `${pem(1)}-----BEGIN CERTIFICATE-----\n${btoa('\x31\x01')}\n-----END CERTIFICATE-----\n`;
    expect(await list.importFiles([file('bundle.pem', bundle)])).toEqual({ kind: 'imported', refused: [], partly: ['bundle.pem'] });
  });

  it("trusts a signer's certificate once, however often it is added, and removes it", async () => {
    const { list, names, loaded, storage } = setup();
    await loaded();
    expect(await list.trust(new Uint8Array([0x30, 7]))).toEqual({ kind: 'none' });
    await list.trust(new Uint8Array([0x30, 7]));
    expect(names()).toEqual(['Signer 7']);
    const [kept] = await storage.list();
    await list.remove(kept!.id);
    expect(names()).toEqual([]);
    expect(list.getSnapshot().trusted).toEqual([]);
  });

  it("says when a signer's certificate is not one", async () => {
    const { list, loaded } = setup();
    await loaded();
    expect(await list.trust(new Uint8Array([0x01]))).toEqual({ kind: 'unreadableSigner' });
  });

  it('is busy from the moment a change starts, and takes no other change until it ends', async () => {
    const { list, loaded } = setup();
    await loaded();
    let read = (_: ArrayBuffer) => {};
    const slow: PickedFile = { name: 'slow.cer', arrayBuffer: () => new Promise((resolve) => (read = resolve)) };
    const importing = list.importFiles([slow]);
    expect(list.getSnapshot().busy).toBe(true);
    expect(await list.trust(new Uint8Array([0x30, 9]))).toBeNull();
    read(new Uint8Array([0x30, 2]).buffer);
    await importing;
    expect(list.getSnapshot().busy).toBe(false);
  });

  it('reports a file that cannot be read, and a write that fails, as a failed change', async () => {
    const { list, loaded } = setup({ ...memoryTrustStorage(), put: () => Promise.reject(new Error('quota exceeded')) });
    await loaded();
    const unreadable: PickedFile = { name: 'gone.cer', arrayBuffer: () => Promise.reject(new Error('file is gone')) };
    expect(await list.importFiles([unreadable])).toEqual({ kind: 'failed', message: 'file is gone' });
    expect(await list.trust(new Uint8Array([0x30, 1]))).toEqual({ kind: 'failed', message: 'quota exceeded' });
    expect(list.getSnapshot().state.status).toBe('ready');
    expect(list.getSnapshot().busy).toBe(false);
  });

  it('is not known again when a panel reopens until it has loaded again', async () => {
    const storage = memoryTrustStorage([{ id: 'a', der: new Uint8Array([0x30, 1]) }]);
    const { list, loaded, stop } = setup(storage);
    await loaded();
    stop();
    await storage.remove('a');
    list.subscribe(() => {});
    expect(list.getSnapshot().trusted).toBeNull();
    await vi.waitFor(() => expect(list.getSnapshot().trusted).toEqual([]));
  });

  it('folds the notices that arrive while it loads into one more load', async () => {
    const storage = memoryTrustStorage();
    const list = vi.spyOn(storage, 'list');
    const { list: trustList, loaded } = setup(storage);
    await loaded();
    list.mockClear();
    await Promise.all([trustList.reload(), trustList.reload(), trustList.reload(), trustList.reload()]);
    expect(list).toHaveBeenCalledTimes(2);
  });

  it('keeps the same trusted list when a load finds the same certificates', async () => {
    const { list, loaded } = setup(memoryTrustStorage([{ id: 'a', der: new Uint8Array([0x30, 1]) }]));
    await loaded();
    const before = list.getSnapshot().trusted;
    await list.reload();
    expect(list.getSnapshot().trusted).toBe(before);
  });

  it('announces a change to other windows once, however many certificates it stores', async () => {
    const announce = vi.fn();
    const { list, loaded } = setup({ ...memoryTrustStorage(), announce });
    await loaded();
    await list.importFiles([file('bundle.pem', pem(1, 2, 3))]);
    expect(announce).toHaveBeenCalledOnce();
  });
});
