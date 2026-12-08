// What the app's IndexedDB stores share (recovery copies, trusted
// certificates): a request or a transaction as a promise, opening a
// database within a time limit, and one connection per store, opened on
// first use.
//
// The time limit is for opens that never settle (WebKit's IndexedDB has
// been known to hang an open on first use): without it, whatever waits on
// the store waits forever, and every retry waits on the same open.

/** How long an open (and a trusted-certificates list) may take before it fails. */
export const STORAGE_TIMEOUT_MS = 10_000;

/** The error message when the browser's storage does not answer in time. */
export const STORAGE_TIMED_OUT = "The browser's storage did not answer in time.";

function timedOut(): DOMException {
  return new DOMException(STORAGE_TIMED_OUT, 'TimeoutError');
}

/** `work`'s outcome, or a `TimeoutError` when `ms` pass first. */
export function withTimeout<T>(work: Promise<T>, ms: number): Promise<T> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(timedOut()), ms);
    work.then(
      (value) => {
        clearTimeout(timer);
        resolve(value);
      },
      (error: unknown) => {
        clearTimeout(timer);
        reject(error);
      },
    );
  });
}

/** A request's result, or its error. */
export function request<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

/** Settles when `transaction` commits; rejects when it fails or is aborted. */
export function done(transaction: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onerror = () => reject(transaction.error);
    transaction.onabort = () => reject(transaction.error ?? new DOMException('The write was aborted.', 'AbortError'));
  });
}

/** A database: its name, its version and how to bring an older one up to it. */
export interface DatabaseSpec {
  readonly name: string;
  readonly version: number;
  readonly upgrade: (db: IDBDatabase) => void;
  /** The error message when another tab holds the database at an older version. */
  readonly blocked: string;
}

/**
 * Opens `spec`'s database; an open another tab holds up waits for it, up
 * to `timeoutMs` like any other open (then fails with a `TimeoutError`).
 */
export function openDatabase(
  factory: IDBFactory,
  spec: Pick<DatabaseSpec, 'name' | 'version' | 'upgrade'>,
  timeoutMs = STORAGE_TIMEOUT_MS,
): Promise<IDBDatabase> {
  return open(factory, spec, timeoutMs, null);
}

/**
 * Opens `spec`'s database without ever waiting on another tab: an upgrade
 * another connection holds up fails at once (the caller tries again later),
 * and the connection closes itself, calling `onClosed`, when another tab
 * wants a newer version. `onClosed` is also called when the browser closes
 * the connection on its own (storage cleared or evicted, or WebKit
 * dropping its IndexedDB server), after which it can do nothing. An open
 * that does not answer within `timeoutMs` fails with a `TimeoutError`.
 */
export function openYielding(
  factory: IDBFactory,
  spec: DatabaseSpec,
  onClosed: () => void,
  timeoutMs = STORAGE_TIMEOUT_MS,
): Promise<IDBDatabase> {
  return open(factory, spec, timeoutMs, { blocked: spec.blocked, onClosed });
}

/**
 * Opens `spec`'s database, failing after `timeoutMs`; yielding to other
 * tabs when `yielding` says how. An open that was given up on (timed out,
 * or held up) can still complete later; that late connection is closed at
 * once, or it would hold up the next upgrade in turn.
 */
function open(
  factory: IDBFactory,
  spec: Pick<DatabaseSpec, 'name' | 'version' | 'upgrade'>,
  timeoutMs: number,
  yielding: { readonly blocked: string; readonly onClosed: () => void } | null,
): Promise<IDBDatabase> {
  const opening = factory.open(spec.name, spec.version);
  opening.onupgradeneeded = () => spec.upgrade(opening.result);
  return new Promise((resolve, reject) => {
    let givenUp = false;
    const giveUp = (error: unknown) => {
      if (givenUp) return;
      givenUp = true;
      clearTimeout(timer);
      reject(error);
    };
    const timer = setTimeout(() => giveUp(timedOut()), timeoutMs);
    opening.onsuccess = () => {
      const db = opening.result;
      if (givenUp) {
        db.close();
        return;
      }
      clearTimeout(timer);
      if (yielding) {
        db.onversionchange = () => {
          db.close();
          yielding.onClosed();
        };
        db.onclose = () => yielding.onClosed();
      }
      resolve(db);
    };
    opening.onerror = () => giveUp(opening.error);
    if (yielding) opening.onblocked = () => giveUp(new DOMException(yielding.blocked, 'AbortError'));
  });
}

/**
 * One connection, opened by `open` on first use and shared after. A failed
 * (or timed-out) open is tried again next use, and so is one whose
 * connection closed (`open`'s `onClosed`).
 */
export function sharedConnection(open: (onClosed: () => void) => Promise<IDBDatabase>): () => Promise<IDBDatabase> {
  let database: Promise<IDBDatabase> | null = null;
  return () => {
    if (database) return database;
    const current: Promise<IDBDatabase> = open(() => {
      if (database === current) database = null;
    }).catch((error: unknown) => {
      if (database === current) database = null;
      throw error;
    });
    database = current;
    return current;
  };
}
