// The trust list (T-279): one per engine and storage, shared by every
// signatures panel — every tab's workspace stays mounted (T-274), so two
// panels can be open at once and must never disagree about whom the user
// trusts. A change made in one panel reloads the list for all; a change made
// in another window reaches it through the storage's `subscribe`.
//
// What it lists is the core's description of each kept certificate's DER
// (sorted by name); `trusted` is those certificates, what the signatures
// are checked against. Importing certificate files, trusting a signer's
// certificate and removing one are changes; one runs at a time, from the
// moment it is asked for, so a second click while a file is still being
// read is refused rather than raced. Framework-free; `useTrustList` is the
// React side.

import { errorMessage } from '@vitela/core';
import type { Engine } from '@vitela/core';
import { certificatesInFile } from './certificateFile';
import { certificateId, type TrustedCertificate, type TrustedCertificateStorage } from './trustStore';

/** A file picked for import: a `File` is one. */
export interface PickedFile {
  readonly name: string;
  arrayBuffer(): Promise<ArrayBuffer>;
}

export type TrustListState =
  | { readonly status: 'loading' }
  | { readonly status: 'ready'; readonly certificates: readonly TrustedCertificate[] }
  | { readonly status: 'failed'; readonly message: string };

export interface TrustListSnapshot {
  readonly state: TrustListState;
  /** A change is running. */
  readonly busy: boolean;
  /**
   * The trusted certificates (DER): `null` while the list is first loading
   * (not known yet), empty when it could not be read.
   */
  readonly trusted: readonly Uint8Array[] | null;
}

/** What became of a change, for the panel that asked for it. */
export type TrustFeedback =
  | { readonly kind: 'none' }
  /** `refused`: files with no certificate in them; `partly`: files with some certificates that could not be read. */
  | { readonly kind: 'imported'; readonly refused: readonly string[]; readonly partly: readonly string[] }
  /** The signer's certificate is not one the core can read. */
  | { readonly kind: 'unreadableSigner' }
  | { readonly kind: 'failed'; readonly message: string };

export const NO_FEEDBACK: TrustFeedback = { kind: 'none' };

const NOTHING_TRUSTED: readonly Uint8Array[] = [];

export class TrustList {
  private snapshot: TrustListSnapshot = { state: { status: 'loading' }, busy: false, trusted: null };
  private readonly listeners = new Set<() => void>();
  private stopWatching: (() => void) | null = null;
  private loading: Promise<void> | null = null;
  private loadAgain = false;
  private readonly engine: Engine;
  private readonly storage: TrustedCertificateStorage;

  constructor(engine: Engine, storage: TrustedCertificateStorage) {
    this.engine = engine;
    this.storage = storage;
  }

  /**
   * Watches the list. The first watcher loads it (again: a list nobody
   * watched may have changed in another window meanwhile) and listens for
   * changes made elsewhere; the last one to go stops listening. Until
   * that load lands, what it trusts is not known: the list read before
   * may be stale.
   */
  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    if (this.listeners.size === 1) {
      if (this.snapshot.trusted !== null) this.set({ ...this.snapshot, trusted: null });
      this.stopWatching = this.storage.subscribe?.(() => void this.reload()) ?? null;
      void this.reload();
    }
    return () => {
      this.listeners.delete(listener);
      if (this.listeners.size > 0) return;
      this.stopWatching?.();
      this.stopWatching = null;
    };
  };

  readonly getSnapshot = (): TrustListSnapshot => this.snapshot;

  /**
   * Reads the list again; the list read before stays until then. A load
   * already running takes in every call made meanwhile, and runs once more
   * after it ends: the storage may have changed since it read it.
   */
  readonly reload = (): Promise<void> => {
    if (this.loading) {
      this.loadAgain = true;
      return this.loading;
    }
    this.loading = (async () => {
      try {
        do {
          this.loadAgain = false;
          await this.load();
        } while (this.loadAgain);
      } finally {
        this.loading = null;
      }
    })();
    return this.loading;
  };

  private async load(): Promise<void> {
    let state: TrustListState;
    try {
      const stored = await this.storage.list();
      const described = await Promise.all(
        stored.map(async ({ id, der }) => {
          const info = await this.engine.describeCertificate(der);
          return info ? { ...info, id } : null;
        }),
      );
      const certificates = described.filter((certificate) => certificate !== null).sort(byName);
      state = { status: 'ready', certificates };
    } catch (error) {
      state = { status: 'failed', message: errorMessage(error) };
    }
    const read = state.status === 'ready' ? state.certificates.map((certificate) => certificate.der) : NOTHING_TRUSTED;
    // The same certificates keep the same list: the signatures are not checked again.
    const trusted = this.snapshot.trusted && sameCertificates(this.snapshot.trusted, read) ? this.snapshot.trusted : read;
    this.set({ ...this.snapshot, state, trusted });
  }

  /** Adds every certificate in `files`; `null` when another change is running. */
  importFiles(files: readonly PickedFile[]): Promise<TrustFeedback | null> {
    return this.change(async () => {
      const refused: string[] = [];
      const partly: string[] = [];
      for (const file of files) {
        const { certificates, unreadable } = certificatesInFile(new Uint8Array(await file.arrayBuffer()));
        let added = 0;
        for (const der of certificates) if (await this.add(der)) added += 1;
        if (added === 0) refused.push(file.name);
        else if (added < certificates.length + unreadable) partly.push(file.name);
      }
      return { kind: 'imported', refused, partly };
    });
  }

  /** Trusts a signer's certificate; `null` when another change is running. */
  trust(der: Uint8Array): Promise<TrustFeedback | null> {
    return this.change(async () => ((await this.add(der)) ? NO_FEEDBACK : { kind: 'unreadableSigner' }));
  }

  /** Stops trusting a certificate; `null` when another change is running. */
  remove(id: string): Promise<TrustFeedback | null> {
    return this.change(async () => {
      await this.storage.remove(id);
      return NO_FEEDBACK;
    });
  }

  private async change(work: () => Promise<TrustFeedback>): Promise<TrustFeedback | null> {
    if (this.snapshot.busy) return null;
    this.set({ ...this.snapshot, busy: true });
    let feedback: TrustFeedback;
    try {
      feedback = await work();
    } catch (error) {
      feedback = { kind: 'failed', message: errorMessage(error) };
    }
    // What was stored before a failure stays: the list shows it, and the
    // other windows hear of it once, however many certificates it was.
    this.storage.announce?.();
    await this.reload();
    this.set({ ...this.snapshot, busy: false });
    return feedback;
  }

  /** Keeps `der` when the core recognises it as a certificate. */
  private async add(der: Uint8Array): Promise<boolean> {
    const info = await this.engine.describeCertificate(der);
    if (!info) return false;
    await this.storage.put({ id: await certificateId(info.der), der: info.der });
    return true;
  }

  private set(snapshot: TrustListSnapshot) {
    this.snapshot = snapshot;
    for (const listener of this.listeners) listener();
  }
}

const lists = new WeakMap<Engine, WeakMap<TrustedCertificateStorage, TrustList>>();

/** The one trust list of `engine` and `storage`. */
export function trustListFor(engine: Engine, storage: TrustedCertificateStorage): TrustList {
  let byStorage = lists.get(engine);
  if (!byStorage) lists.set(engine, (byStorage = new WeakMap()));
  let list = byStorage.get(storage);
  if (!list) byStorage.set(storage, (list = new TrustList(engine, storage)));
  return list;
}

function sameCertificates(a: readonly Uint8Array[], b: readonly Uint8Array[]): boolean {
  return a.length === b.length && a.every((der, index) => sameBytes(der, b[index]!));
}

function sameBytes(a: Uint8Array, b: Uint8Array): boolean {
  return a.length === b.length && a.every((byte, index) => byte === b[index]);
}

function byName(a: TrustedCertificate, b: TrustedCertificate): number {
  return (a.commonName ?? a.subject).localeCompare(b.commonName ?? b.subject);
}
