// The Recent list in the browser's IndexedDB: one database of the page's
// origin, one object store, the whole list under one key. The entries'
// file handles go in as they are (IndexedDB structured-clones them); no
// file's bytes are ever stored. Thin on purpose: the list's rules are in
// recents.ts (tested with memoryStorage), and this file is covered by the
// Chromium E2E flow (e2e/recent.spec.ts), where the list outlives a reload.

import type { RecentEntry, RecentStorage } from './recents';

const DATABASE = 'vitela';
const STORE = 'recent';
const KEY = 'documents';

function request<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

function openDatabase(factory: IDBFactory): Promise<IDBDatabase> {
  const opening = factory.open(DATABASE, 1);
  opening.onupgradeneeded = () => {
    if (!opening.result.objectStoreNames.contains(STORE)) opening.result.createObjectStore(STORE);
  };
  return request(opening);
}

export function indexedDbStorage(factory: IDBFactory): RecentStorage {
  // Opened once, on first use; a failed open is tried again next time.
  let database: Promise<IDBDatabase> | null = null;
  const db = () => {
    database ??= openDatabase(factory).catch((error: unknown) => {
      database = null;
      throw error;
    });
    return database;
  };
  return {
    async load() {
      const store = (await db()).transaction(STORE, 'readonly').objectStore(STORE);
      const stored = (await request(store.get(KEY))) as readonly RecentEntry[] | undefined;
      return Array.isArray(stored) ? stored : [];
    },
    async save(entries) {
      const transaction = (await db()).transaction(STORE, 'readwrite');
      transaction.objectStore(STORE).put(entries, KEY);
      await new Promise<void>((resolve, reject) => {
        transaction.oncomplete = () => resolve();
        transaction.onerror = () => reject(transaction.error);
        transaction.onabort = () => reject(transaction.error);
      });
    },
  };
}
