// The trust list as the signatures panel shows and changes it: the stored
// certificates (sorted by name), importing certificate files, trusting a
// signer's certificate, and removing one. Every change reloads the list, and
// a new list is a new `trusted` array, which re-verifies the signatures.

import { useCallback, useEffect, useMemo, useState } from 'react';
import { errorMessage } from '@vitela/core';
import type { Engine } from '@vitela/core';
import { certificatesInFile } from './certificateFile';
import { certificateId, type TrustedCertificate, type TrustedCertificateStorage } from './trustStore';

/** A file picked for import: its name (for a refusal) and its bytes. */
export interface PickedFile {
  readonly name: string;
  readonly bytes: Uint8Array;
}

export type TrustListState =
  | { readonly status: 'loading' }
  | { readonly status: 'ready'; readonly certificates: readonly TrustedCertificate[] }
  | { readonly status: 'failed'; readonly message: string };

const NOTHING_TRUSTED: readonly Uint8Array[] = [];

export function useTrustList(engine: Engine, storage: TrustedCertificateStorage) {
  const [state, setState] = useState<TrustListState>({ status: 'loading' });
  /** Files the last import found no certificate in. */
  const [rejected, setRejected] = useState<readonly string[]>([]);
  const [busy, setBusy] = useState(false);
  /** Why the last change failed; it outlives the reload that follows. */
  const [failure, setFailure] = useState<string | null>(null);

  const reload = useCallback(async () => {
    try {
      const certificates = await storage.list();
      setState({ status: 'ready', certificates: [...certificates].sort(byName) });
    } catch (error) {
      setState({ status: 'failed', message: errorMessage(error) });
    }
  }, [storage]);
  useEffect(() => {
    void reload();
  }, [reload]);

  /** Adds each certificate the core recognises; `false` when none was. */
  const add = useCallback(
    async (ders: readonly Uint8Array[]) => {
      let added = false;
      for (const der of ders) {
        const info = await engine.describeCertificate(der);
        if (!info) continue;
        await storage.put({
          id: await certificateId(info.der),
          der: info.der,
          commonName: info.commonName,
          subject: info.subject,
          notAfter: info.notAfter,
        });
        added = true;
      }
      return added;
    },
    [engine, storage],
  );

  const change = useCallback(
    async (work: () => Promise<readonly string[]>) => {
      setBusy(true);
      setFailure(null);
      try {
        setRejected(await work());
      } catch (error) {
        setFailure(errorMessage(error));
      } finally {
        await reload();
        setBusy(false);
      }
    },
    [reload],
  );

  const importFiles = useCallback(
    (files: readonly PickedFile[]) =>
      change(async () => {
        const refused: string[] = [];
        for (const file of files) {
          if (!(await add(certificatesInFile(file.bytes)))) refused.push(file.name);
        }
        return refused;
      }),
    [add, change],
  );
  const trust = useCallback((der: Uint8Array) => change(async () => ((await add([der])) ? [] : [''])), [add, change]);
  const remove = useCallback(
    (id: string) =>
      change(async () => {
        await storage.remove(id);
        return [];
      }),
    [change, storage],
  );

  const certificates = state.status === 'ready' ? state.certificates : null;
  // Only a reloaded list is a new one: what the signatures re-verify on.
  const trusted = useMemo(() => certificates?.map((certificate) => certificate.der) ?? NOTHING_TRUSTED, [certificates]);
  return { state, rejected, failure, busy, trusted, ready: certificates !== null, importFiles, trust, remove, retry: reload };
}

function byName(a: TrustedCertificate, b: TrustedCertificate): number {
  return (a.commonName ?? a.subject).localeCompare(b.commonName ?? b.subject);
}
