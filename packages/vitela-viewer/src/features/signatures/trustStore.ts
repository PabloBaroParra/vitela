// The certificates the user trusts to vouch for signers (T-279): where they
// are kept is the host's choice (apps/web keeps them in IndexedDB), handed
// to the editor through `SignatureTrustProvider`. Without one the list lives
// in memory for the page's life.
//
// Each entry keeps the core's description of the certificate from when it
// was added, so listing them needs no engine.

import { createContext, createElement, useContext, type ReactNode } from 'react';

/** One trusted certificate. */
export interface TrustedCertificate {
  /** The SHA-256 of `der`, hex: adding the same certificate again replaces it. */
  readonly id: string;
  /** The certificate, canonical DER. */
  readonly der: Uint8Array;
  readonly commonName: string | null;
  /** `CN=…,O=…`. */
  readonly subject: string;
  /** The end of its validity, ms since the epoch. */
  readonly notAfter: number;
}

/** Where the trusted certificates are kept. */
export interface TrustedCertificateStorage {
  list(): Promise<TrustedCertificate[]>;
  /** Adds `certificate`, or replaces the one with its id. */
  put(certificate: TrustedCertificate): Promise<void>;
  remove(id: string): Promise<void>;
}

/** A storage that keeps the certificates in memory: for tests, and a host that keeps none. */
export function memoryTrustStorage(initial: readonly TrustedCertificate[] = []): TrustedCertificateStorage {
  const kept = new Map(initial.map((certificate) => [certificate.id, certificate]));
  return {
    list: async () => [...kept.values()],
    put: async (certificate) => {
      kept.set(certificate.id, certificate);
    },
    remove: async (id) => {
      kept.delete(id);
    },
  };
}

/** The id a certificate is kept under: the SHA-256 of its DER, in hex. */
export async function certificateId(der: Uint8Array): Promise<string> {
  const digest = await crypto.subtle.digest('SHA-256', der.slice().buffer as ArrayBuffer);
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, '0')).join('');
}

const fallback = memoryTrustStorage();
const TrustStorageContext = createContext<TrustedCertificateStorage>(fallback);

/** Hands the editor where to keep the trusted certificates. */
export function SignatureTrustProvider({
  storage,
  children,
}: {
  readonly storage: TrustedCertificateStorage;
  readonly children: ReactNode;
}) {
  return createElement(TrustStorageContext.Provider, { value: storage }, children);
}

export function useTrustStorage(): TrustedCertificateStorage {
  return useContext(TrustStorageContext);
}
