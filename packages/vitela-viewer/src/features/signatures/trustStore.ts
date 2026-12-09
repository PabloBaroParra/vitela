// The certificates the user trusts to vouch for signers (T-279): where they
// are kept is the host's choice (apps/web keeps them in IndexedDB), handed
// to the editor through `SignatureTrustProvider`. Without one the list lives
// in memory for the page's life.
//
// Only each certificate's DER is kept: what the list shows of it (its name,
// its expiry) is the core's description of those very bytes, read again
// every time the list loads, so the name shown is always the name of the
// key that is trusted.

import { createContext, createElement, useContext, type ReactNode } from 'react';
import type { CertificateInfo } from '@vitela/core';

/** One certificate as it is kept. */
export interface StoredCertificate {
  /** The SHA-256 of `der`, hex: adding the same certificate again replaces it. */
  readonly id: string;
  /** The certificate, canonical DER. */
  readonly der: Uint8Array;
}

/**
 * One trusted certificate as the list shows it: the core's description
 * (`CertificateInfo`, see there for its names in other layers) of a kept
 * certificate, and the id it is kept under.
 */
export interface TrustedCertificate extends CertificateInfo {
  readonly id: string;
}

/** Where the trusted certificates are kept. */
export interface TrustedCertificateStorage {
  list(): Promise<StoredCertificate[]>;
  /** Adds `certificate`, or replaces the one with its id. */
  put(certificate: StoredCertificate): Promise<void>;
  remove(id: string): Promise<void>;
  /**
   * Calls `onChange` whenever the certificates are changed from elsewhere
   * (another window of the app); returns how to stop. Optional: a storage
   * nothing else changes needs none.
   */
  subscribe?(onChange: () => void): () => void;
  /**
   * Tells the other windows the certificates changed: called once per
   * change, after all of it is stored. Optional, as `subscribe`.
   */
  announce?(): void;
}

/** A storage that keeps the certificates in memory: for tests, and a host that keeps none. */
export function memoryTrustStorage(initial: readonly StoredCertificate[] = []): TrustedCertificateStorage {
  const kept = new Map(initial.map((certificate) => [certificate.id, certificate]));
  return {
    list: async () => [...kept.values()],
    put: async (certificate) => {
      kept.set(certificate.id, { id: certificate.id, der: certificate.der });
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
