import { describe, expect, it } from 'vitest';
import { certificateId, memoryTrustStorage, type StoredCertificate } from './trustStore';

const certificate = (id: string, second = 0): StoredCertificate => ({ id, der: new Uint8Array([0x30, second]) });

describe('memoryTrustStorage', () => {
  it('adds, replaces by id and removes', async () => {
    const storage = memoryTrustStorage([certificate('a')]);
    await storage.put(certificate('b'));
    await storage.put(certificate('a', 9));
    expect((await storage.list()).map((entry) => [entry.id, entry.der[1]])).toEqual([
      ['a', 9],
      ['b', 0],
    ]);
    await storage.remove('a');
    await storage.remove('missing');
    expect((await storage.list()).map((entry) => entry.id)).toEqual(['b']);
  });
});

describe('certificateId', () => {
  it('is the SHA-256 of the certificate in hex', async () => {
    // SHA-256 of the empty input.
    expect(await certificateId(new Uint8Array())).toBe('e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855');
    expect(await certificateId(new Uint8Array([1]))).not.toBe(await certificateId(new Uint8Array([2])));
  });
});
