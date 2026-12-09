// The certificates the user trusts to vouch for signers (T-279), kept in this
// origin's IndexedDB so the list outlives the page: a database of its own,
// one store, keyed by each certificate's id (the SHA-256 of its DER). Only
// the DER is kept — the list names each certificate from it, so a name
// shown is always that of the key trusted — and goes in as an
// `ArrayBuffer`, the most portable of IndexedDB's binary values. Nothing
// leaves the device.
//
// Other windows of the app hear of each change over a `BroadcastChannel`
// and reload their list: one message per change, once it is all stored
// (`announce`), not one per certificate. A window does not hear its own
// changes (its list reloads after them anyway). The connection yields to another tab's
// upgrade and never waits on one (`openYielding`); one the browser closes
// on its own is opened again next use. An open, and a list, that does not
// answer in time fails (`STORAGE_TIMEOUT_MS`), so the list shows a failure
// with a retry rather than loading forever.
//
// The rules are the viewer's (trustList.ts, tested with
// `memoryTrustStorage`); this file is tested against fake-indexeddb, and
// e2e/signatures.spec.ts shows a trusted certificate outliving a reload.

import type { StoredCertificate, TrustedCertificateStorage } from '@vitela/viewer';
import {
  done,
  openYielding,
  request,
  sharedConnection,
  STORAGE_TIMEOUT_MS,
  withTimeout,
  type DatabaseSpec,
} from '../storage/indexedDb';

export const TRUST_DATABASE = 'vitela-trusted-certificates';
const CERTIFICATES = 'certificates';

const DATABASE: DatabaseSpec = {
  name: TRUST_DATABASE,
  version: 1,
  upgrade: (db) => {
    if (!db.objectStoreNames.contains(CERTIFICATES)) db.createObjectStore(CERTIFICATES);
  },
  // Held open elsewhere: fail (and retry next time), never load forever.
  blocked: 'The trusted certificates are open in another tab.',
};

/** What is stored per certificate. */
interface Stored {
  readonly id: string;
  readonly der: ArrayBuffer;
}

function isStored(value: unknown): value is Stored {
  const entry = value as Partial<Stored> | null;
  // Not `instanceof`: a value IndexedDB cloned may come from another realm.
  return typeof entry?.id === 'string' && Object.prototype.toString.call(entry.der) === '[object ArrayBuffer]';
}

export interface TrustStorageOptions {
  /** How long opening the database, and listing, may take. */
  readonly timeoutMs?: number;
}

/**
 * The trust list in `factory`'s IndexedDB. Changes are announced on the
 * `BroadcastChannel` named `channel` (none when `null`, or where the
 * browser has no `BroadcastChannel`).
 */
export function indexedDbTrust(
  factory: IDBFactory,
  channel: string | null = TRUST_DATABASE,
  { timeoutMs = STORAGE_TIMEOUT_MS }: TrustStorageOptions = {},
): TrustedCertificateStorage {
  // Opened once, on first use; a failed or timed-out open, or a connection
  // closed for another tab's upgrade or by the browser, is opened again
  // next time.
  const db = sharedConnection((onClosed) => openYielding(factory, DATABASE, onClosed, timeoutMs));
  const store = async (mode: IDBTransactionMode) => (await db()).transaction(CERTIFICATES, mode);
  const broadcast = channel !== null && typeof BroadcastChannel === 'function' ? new BroadcastChannel(channel) : null;
  const listeners = new Set<() => void>();
  if (broadcast) {
    broadcast.onmessage = () => {
      for (const listener of listeners) listener();
    };
  }

  return {
    list() {
      const listing = (async () => {
        const transaction = await store('readonly');
        const stored = (await request(transaction.objectStore(CERTIFICATES).getAll())) as unknown[];
        return stored.filter(isStored).map((entry): StoredCertificate => ({ id: entry.id, der: new Uint8Array(entry.der) }));
      })();
      return withTimeout(listing, timeoutMs);
    },
    async put({ id, der }) {
      const transaction = await store('readwrite');
      const stored: Stored = { id, der: der.buffer.slice(der.byteOffset, der.byteOffset + der.byteLength) as ArrayBuffer };
      transaction.objectStore(CERTIFICATES).put(stored, id);
      await done(transaction);
    },
    async remove(id) {
      const transaction = await store('readwrite');
      transaction.objectStore(CERTIFICATES).delete(id);
      await done(transaction);
    },
    announce() {
      broadcast?.postMessage('changed');
    },
    subscribe(onChange) {
      listeners.add(onChange);
      return () => listeners.delete(onChange);
    },
  };
}
