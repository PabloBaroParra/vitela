import { describe, expect, it } from 'vitest';
import {
  isQuotaError,
  keepWithinLimits,
  memoryRecoveryStorage,
  orphansOf,
  type RecoveryMeta,
} from './recoveryStore';

const meta = (id: string, savedAt: number, size = 10, owner = 'gone'): RecoveryMeta => ({
  id,
  owner,
  name: `${id}.pdf`,
  pageCount: 1,
  savedAt,
  size,
  breaksSignatures: false,
});
const bytesOf = (size: number) => new Uint8Array(size).fill(7);

describe('memory recovery storage', () => {
  it('keeps each copy with its bytes, replaces one written again, and deletes', async () => {
    const storage = memoryRecoveryStorage();
    await storage.put(meta('a', 1, 3), bytesOf(3));
    await storage.put(meta('b', 2, 2), bytesOf(2));
    await storage.put({ ...meta('a', 3, 4), name: 'renamed.pdf' }, bytesOf(4));
    expect((await storage.list()).map((entry) => [entry.id, entry.name, entry.savedAt])).toEqual([
      ['a', 'renamed.pdf', 3],
      ['b', 'b.pdf', 2],
    ]);
    expect(await storage.bytes('a')).toEqual(bytesOf(4));

    await storage.remove('a');
    expect((await storage.list()).map((entry) => entry.id)).toEqual(['b']);
    expect(await storage.bytes('a')).toBeNull();
  });

  it('changes who owns a copy, and says when the copy is gone', async () => {
    const storage = memoryRecoveryStorage();
    await storage.put(meta('a', 1), bytesOf(1));
    expect(await storage.setOwner('a', 'me')).toBe(true);
    expect((await storage.list())[0]!.owner).toBe('me');
    expect(await storage.setOwner('missing', 'me')).toBe(false);
  });

  it('refuses a write past its quota as the browser does, keeping what it had', async () => {
    const storage = memoryRecoveryStorage({ quota: 10 });
    await storage.put(meta('a', 1, 6), bytesOf(6));
    const refused = await storage.put(meta('b', 2, 6), bytesOf(6)).catch((error: unknown) => error);
    expect(isQuotaError(refused)).toBe(true);
    expect((await storage.list()).map((entry) => entry.id)).toEqual(['a']);
  });
});

describe('isQuotaError', () => {
  it("knows the browser's quota failures and nothing else", () => {
    expect(isQuotaError(new DOMException('full', 'QuotaExceededError'))).toBe(true);
    expect(isQuotaError({ name: 'QuotaExceededError' })).toBe(true);
    expect(isQuotaError(new DOMException('gone', 'NotFoundError'))).toBe(false);
    expect(isQuotaError(new Error('x'))).toBe(false);
  });
});

describe('keepWithinLimits', () => {
  it('drops the oldest copies beyond the count, never the one just written', async () => {
    const storage = memoryRecoveryStorage();
    for (const [id, at] of [['a', 1], ['b', 2], ['c', 3], ['d', 4]] as const) await storage.put(meta(id, at), bytesOf(1));
    await keepWithinLimits(storage, 'a', { entries: 2, bytes: 1000 });
    expect((await storage.list()).map((entry) => entry.id).sort()).toEqual(['a', 'd']);
  });

  it('drops the oldest copies until the total fits the budget', async () => {
    const storage = memoryRecoveryStorage();
    await storage.put(meta('a', 1, 40), bytesOf(40));
    await storage.put(meta('b', 2, 40), bytesOf(40));
    await storage.put(meta('c', 3, 40), bytesOf(40));
    await keepWithinLimits(storage, 'c', { entries: 10, bytes: 90 });
    expect((await storage.list()).map((entry) => entry.id).sort()).toEqual(['b', 'c']);
  });

  it('keeps the copy just written even when it alone is over the budget', async () => {
    const storage = memoryRecoveryStorage();
    await storage.put(meta('a', 1, 10), bytesOf(10));
    await storage.put(meta('big', 2, 500), bytesOf(500));
    await keepWithinLimits(storage, 'big', { entries: 10, bytes: 100 });
    expect((await storage.list()).map((entry) => entry.id)).toEqual(['big']);
  });
});

describe('orphansOf', () => {
  it("offers only copies whose window is gone, never this window's, newest first", () => {
    const entries = [meta('old', 1, 1, 'crashed'), meta('mine', 5, 1, 'me'), meta('open', 4, 1, 'alive'), meta('new', 3, 1, 'closed')];
    expect(orphansOf(entries, 'me', new Set(['me', 'alive'])).map((entry) => entry.id)).toEqual(['new', 'old']);
  });
});
