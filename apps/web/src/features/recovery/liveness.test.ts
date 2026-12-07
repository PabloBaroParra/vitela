import { describe, expect, it } from 'vitest';
import { SESSION_LOCK_PREFIX, webLocksLiveness, type SessionLocks } from './liveness';

/** One origin's lock manager, shared by the "windows" made from it; `release` ends a window. */
function origin() {
  const held = new Map<string, () => void>();
  const locks = (): SessionLocks => ({
    request(name, callback) {
      return new Promise<void>((resolve) => {
        held.set(name, resolve);
        void callback();
      });
    },
    query: async () => ({ held: [...held.keys()].map((name) => ({ name })), pending: [] }),
  });
  const release = (session: string) => {
    held.get(SESSION_LOCK_PREFIX + session)?.();
    held.delete(SESSION_LOCK_PREFIX + session);
  };
  return { locks, release, held };
}

describe('web locks liveness', () => {
  it('holds a lock named for its own session for as long as the window lives', async () => {
    const { locks, held } = origin();
    const window = webLocksLiveness(locks(), 'one');
    expect(window.session).toBe('one');
    expect([...held.keys()]).toEqual([SESSION_LOCK_PREFIX + 'one']);
  });

  it("lists the sessions of every window still open, its own included, and not a closed one's", async () => {
    const { locks, release, held } = origin();
    const first = webLocksLiveness(locks(), 'one');
    webLocksLiveness(locks(), 'two');
    webLocksLiveness(locks(), 'three');
    held.set('some-other-lock', () => {});
    release('three');
    expect([...(await first.liveSessions())].sort()).toEqual(['one', 'two']);
  });

  it('makes up a session id of its own when given none, different per window', () => {
    const { locks } = origin();
    const a = webLocksLiveness(locks());
    const b = webLocksLiveness(locks());
    expect(a.session).not.toBe('');
    expect(a.session).not.toBe(b.session);
  });
});
