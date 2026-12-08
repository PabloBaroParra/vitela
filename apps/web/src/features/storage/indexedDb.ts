// What the app's IndexedDB stores share (recovery copies, trusted
// certificates): a request or a transaction as a promise, opening a
// database, and one connection per store, opened on first use.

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

/** Opens `spec`'s database; an open another tab holds up waits for it. */
export function openDatabase(factory: IDBFactory, spec: Pick<DatabaseSpec, 'name' | 'version' | 'upgrade'>): Promise<IDBDatabase> {
  const opening = factory.open(spec.name, spec.version);
  opening.onupgradeneeded = () => spec.upgrade(opening.result);
  return request(opening);
}

/**
 * Opens `spec`'s database without ever waiting on another tab: an upgrade
 * another connection holds up fails at once (the caller tries again later),
 * and the connection closes itself, calling `onClosed`, when another tab
 * wants a newer version. An open that fails as held up still completes
 * once the other tab lets go; that late connection is closed at once, or
 * it would hold up the next upgrade in turn.
 */
export function openYielding(factory: IDBFactory, spec: DatabaseSpec, onClosed: () => void): Promise<IDBDatabase> {
  const opening = factory.open(spec.name, spec.version);
  opening.onupgradeneeded = () => spec.upgrade(opening.result);
  return new Promise((resolve, reject) => {
    let refused = false;
    opening.onsuccess = () => {
      const db = opening.result;
      if (refused) {
        db.close();
        return;
      }
      db.onversionchange = () => {
        db.close();
        onClosed();
      };
      resolve(db);
    };
    opening.onerror = () => reject(opening.error);
    opening.onblocked = () => {
      refused = true;
      reject(new DOMException(spec.blocked, 'AbortError'));
    };
  });
}

/**
 * One connection, opened by `open` on first use and shared after. A failed
 * open is tried again next use, and so is one whose connection closed
 * (`open`'s `onClosed`).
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
