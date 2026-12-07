import { describe, expect, it } from 'vitest';
import { SESSION_LOCK_PREFIX, type SessionLocks } from './liveness';
import { startRecovery, type RecoveryHost } from './startRecovery';

function host(parts: { locks?: SessionLocks; indexedDB?: IDBFactory }): RecoveryHost {
  return Object.assign(new EventTarget(), {
    navigator: { locks: parts.locks },
    indexedDB: parts.indexedDB,
    document: Object.assign(new EventTarget(), { visibilityState: 'visible' }),
  });
}

describe('startRecovery', () => {
  it('stays off without Web Locks: a crashed window could not be told from a live one', () => {
    expect(startRecovery(host({ indexedDB: {} as IDBFactory }))).toBeUndefined();
  });

  it('stays off without IndexedDB: there is nowhere to keep a copy', () => {
    const locks: SessionLocks = { request: () => new Promise(() => {}), query: async () => ({ held: [] }) };
    expect(startRecovery(host({ locks }))).toBeUndefined();
  });

  it("starts with both, holding this window's session lock", () => {
    const requested: string[] = [];
    const locks: SessionLocks = {
      request: (name) => (requested.push(name), new Promise(() => {})),
      query: async () => ({ held: [] }),
    };
    const started = startRecovery(host({ locks, indexedDB: {} as IDBFactory }));
    expect(started).toBeDefined();
    expect(requested).toEqual([SESSION_LOCK_PREFIX + started!.autosave.session]);
  });
});
