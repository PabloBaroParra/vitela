// The certificates the user trusts to vouch for signers (T-279), kept in this
// origin's IndexedDB so the list outlives the page: a database of its own,
// one store, keyed by each certificate's id (the SHA-256 of its DER). The
// DER goes in as an `ArrayBuffer`, the most portable of IndexedDB's binary
// values. Nothing leaves the device.
//
// Thin on purpose, like recovery's store: the rules are the viewer's
// (useTrustList, tested with `memoryTrustStorage`); this file is covered by
// e2e/signatures.spec.ts, where a trusted certificate outlives a reload.

import type { TrustedCertificate, TrustedCertificateStorage } from '@vitela/viewer';
import { done, openYielding, request, sharedConnection, type DatabaseSpec } from '../storage/indexedDb';

export const TRUST_DATABASE = 'vitela-trusted-certificates';
const CERTIFICATES = 'certificates';

/** What is stored per certificate: its description, and its DER as a buffer. */
interface Stored {
  readonly id: string;
  readonly der: ArrayBuffer;
  readonly commonName: string | null;
  readonly subject: string;
  readonly notAfter: number;
}

const DATABASE: DatabaseSpec = {
  name: TRUST_DATABASE,
  version: 1,
  upgrade: (db) => {
    if (!db.objectStoreNames.contains(CERTIFICATES)) db.createObjectStore(CERTIFICATES);
  },
  // Held open elsewhere: fail (and retry next time), never load forever.
  blocked: 'The trusted certificates are open in another tab.',
};

function isStored(value: unknown): value is Stored {
  const entry = value as Partial<Stored> | null;
  return typeof entry?.id === 'string' && entry.der instanceof ArrayBuffer && typeof entry.subject === 'string';
}

export function indexedDbTrust(factory: IDBFactory): TrustedCertificateStorage {
  // Opened once, on first use; a failed open, or a connection closed for
  // another tab's upgrade, is opened again next time.
  const db = sharedConnection((onClosed) => openYielding(factory, DATABASE, onClosed));
  const store = async (mode: IDBTransactionMode) => (await db()).transaction(CERTIFICATES, mode);

  return {
    async list() {
      const transaction = await store('readonly');
      const stored = (await request(transaction.objectStore(CERTIFICATES).getAll())) as unknown[];
      return stored.filter(isStored).map(
        (entry): TrustedCertificate => ({
          id: entry.id,
          der: new Uint8Array(entry.der),
          commonName: entry.commonName ?? null,
          subject: entry.subject,
          notAfter: entry.notAfter,
        }),
      );
    },
    async put(certificate) {
      const transaction = await store('readwrite');
      const { der } = certificate;
      const stored: Stored = { ...certificate, der: der.buffer.slice(der.byteOffset, der.byteOffset + der.byteLength) as ArrayBuffer };
      transaction.objectStore(CERTIFICATES).put(stored, certificate.id);
      await done(transaction);
    },
    async remove(id) {
      const transaction = await store('readwrite');
      transaction.objectStore(CERTIFICATES).delete(id);
      await done(transaction);
    },
  };
}
