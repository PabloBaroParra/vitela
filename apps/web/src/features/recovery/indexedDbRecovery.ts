// The recovery copies in the browser's IndexedDB (T-275): a database of their
// own, one store for the details (small, listed on every start) and one for
// the bytes (read only to recover), both written in one transaction so a copy
// never has details without bytes. The file handle goes in as it is
// (IndexedDB structured-clones a `FileSystemFileHandle`).
//
// Why IndexedDB and not the origin private file system (OPFS): OPFS writes
// from the page need `FileSystemFileHandle.createWritable`, which WebKit
// shipped only recently (its long-standing way is a sync handle in a worker),
// and the details and the handle would still need IndexedDB, in a second
// store that a crash between the two writes could leave out of step.
// IndexedDB is in every engine the app runs in, and one transaction keeps a
// copy whole. The bytes are stored as an `ArrayBuffer`, the most portable of
// IndexedDB's binary values.
//
// Thin on purpose: the rules are in recoveryStore.ts and autosave.ts (tested
// with `memoryRecoveryStorage`); this file is covered by e2e/recovery.spec.ts,
// where a copy outlives the page that wrote it.

import type { RecoveryMeta, RecoveryStorage } from './recoveryStore';

export const RECOVERY_DATABASE = 'vitela-recovery';
const COPIES = 'copies';
const BYTES = 'bytes';

function request<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

function done(transaction: IDBTransaction): Promise<void> {
  return new Promise((resolve, reject) => {
    transaction.oncomplete = () => resolve();
    transaction.onerror = () => reject(transaction.error);
    transaction.onabort = () => reject(transaction.error ?? new DOMException('The write was aborted.', 'AbortError'));
  });
}

function openDatabase(factory: IDBFactory): Promise<IDBDatabase> {
  const opening = factory.open(RECOVERY_DATABASE, 1);
  opening.onupgradeneeded = () => {
    const db = opening.result;
    if (!db.objectStoreNames.contains(COPIES)) db.createObjectStore(COPIES);
    if (!db.objectStoreNames.contains(BYTES)) db.createObjectStore(BYTES);
  };
  return request(opening);
}

export function indexedDbRecovery(factory: IDBFactory): RecoveryStorage {
  // Opened once, on first use; a failed open is tried again next time.
  let database: Promise<IDBDatabase> | null = null;
  const db = () => {
    database ??= openDatabase(factory).catch((error: unknown) => {
      database = null;
      throw error;
    });
    return database;
  };
  const both = async (mode: IDBTransactionMode) => (await db()).transaction([COPIES, BYTES], mode);

  return {
    async put(meta, bytes) {
      const transaction = await both('readwrite');
      const buffer = bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength);
      transaction.objectStore(COPIES).put(meta, meta.id);
      transaction.objectStore(BYTES).put(buffer, meta.id);
      await done(transaction);
    },
    async list() {
      const store = (await db()).transaction(COPIES, 'readonly').objectStore(COPIES);
      const stored = (await request(store.getAll())) as unknown[];
      return stored.filter((entry): entry is RecoveryMeta => typeof (entry as Partial<RecoveryMeta> | null)?.id === 'string');
    },
    async bytes(id) {
      const store = (await db()).transaction(BYTES, 'readonly').objectStore(BYTES);
      const stored: unknown = await request(store.get(id));
      return stored instanceof ArrayBuffer ? new Uint8Array(stored) : null;
    },
    async setOwner(id, owner) {
      const transaction = await both('readwrite');
      const copies = transaction.objectStore(COPIES);
      const stored = (await request(copies.get(id))) as RecoveryMeta | undefined;
      if (stored) copies.put({ ...stored, owner }, id);
      await done(transaction);
      return stored !== undefined;
    },
    async remove(id) {
      const transaction = await both('readwrite');
      transaction.objectStore(COPIES).delete(id);
      transaction.objectStore(BYTES).delete(id);
      await done(transaction);
    },
  };
}
