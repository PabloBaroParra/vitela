// Which app windows are still open (T-275), so a recovery copy another
// window is still keeping is never offered as left behind by a crash.
//
// Each window is a session with a random id, and holds a Web Lock named for
// it (`navigator.locks`) for as long as it lives: the browser releases a lock
// when its page goes away (closed, crashed, navigated off), with no message to
// send and no clock to trust. `locks.query()` lists the locks held across the
// origin, so the sessions holding one are the live ones. A copy whose owner
// holds none was left by a window that is gone.
//
// Chosen over a BroadcastChannel ping: a ping needs a timeout to call a
// window dead, and a busy or throttled background window can miss it, which
// would offer its copy as crashed while it is still editing. A lock cannot
// be missed, and costs nothing while held. Web Locks are in every engine the
// app supports (Chromium 69, Firefox 96, Safari 15.4); without them autosave
// stays off (main.tsx), rather than offer copies it cannot tell apart.

/** The part of `LockManager` this uses. Structural so tests can fake it. */
export interface SessionLocks {
  request(name: string, callback: () => Promise<unknown>): Promise<unknown>;
  query(): Promise<{ readonly held?: readonly { readonly name?: string }[] }>;
}

export interface Liveness {
  /** This window's session id. */
  readonly session: string;
  /** The sessions of every window of the app still open, this one included. */
  liveSessions(): Promise<ReadonlySet<string>>;
}

export const SESSION_LOCK_PREFIX = 'vitela-recovery-session:';

const randomSession = () =>
  typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
    ? crypto.randomUUID()
    : `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;

export function webLocksLiveness(locks: SessionLocks, session: string = randomSession()): Liveness {
  // Held until the page goes: the callback's promise never settles.
  void locks.request(SESSION_LOCK_PREFIX + session, () => new Promise<never>(() => {})).catch(() => {});
  return {
    session,
    async liveSessions() {
      const { held = [] } = await locks.query();
      const live = new Set<string>();
      for (const lock of held) {
        if (lock.name?.startsWith(SESSION_LOCK_PREFIX)) live.add(lock.name.slice(SESSION_LOCK_PREFIX.length));
      }
      return live;
    },
  };
}
