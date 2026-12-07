// What a crash-recovery copy is, where copies are kept, and the rules over
// them (T-275): the cap on how many and how big, and which ones are offered
// back. Container logic, no markup; the storage is an interface (IndexedDB in
// the browser, `memoryRecoveryStorage` in tests).

import type { FileStamp } from '@vitela/viewer';

/** One kept copy, without its bytes. */
export interface RecoveryMeta {
  /** Stable for the copy's life: a tab's later copies replace it under the same id. */
  readonly id: string;
  /** The session (one app window) that wrote it, or claimed it back (see liveness.ts). */
  readonly owner: string;
  /** The document's name, as its tab showed it. */
  readonly name: string;
  readonly pageCount: number;
  /** When the copy was written, in ms since the epoch. */
  readonly savedAt: number;
  /** The bytes' length. */
  readonly size: number;
  /**
   * The file Save wrote over (a `FileSystemFileHandle`, structured-cloned by
   * IndexedDB), so the recovered document still saves over it (Chromium).
   */
  readonly fileHandle?: unknown;
  /** That file as the user opened it: Save then notices a change made on disk since. */
  readonly opened?: FileStamp;
  /** Whether the bytes break a signature the file carries (Save asks before writing over it). */
  readonly breaksSignatures: boolean;
}

/** Where the copies are kept. Each call is one transaction: a copy's meta and bytes go together. */
export interface RecoveryStorage {
  /** Writes (or replaces) copy `meta.id`. Rejects with the browser's `QuotaExceededError` when full. */
  put(meta: RecoveryMeta, bytes: Uint8Array): Promise<void>;
  list(): Promise<readonly RecoveryMeta[]>;
  /** A copy's bytes; `null` once it is gone. */
  bytes(id: string): Promise<Uint8Array | null>;
  /** Hands copy `id` to `owner`; `false` when it is gone. */
  setOwner(id: string, owner: string): Promise<boolean>;
  remove(id: string): Promise<void>;
}

/** How much the copies may take together; the oldest give way. */
export interface RecoveryLimits {
  readonly entries: number;
  readonly bytes: number;
}

/**
 * A handful of tabs' work, and well under any browser's quota for an origin
 * (at least hundreds of MB on a desktop): a copy is the size of its PDF.
 */
export const RECOVERY_LIMITS: RecoveryLimits = { entries: 8, bytes: 200 * 1024 * 1024 };

/** Whether `error` is the browser saying the origin's storage is full. */
export function isQuotaError(error: unknown): boolean {
  return typeof error === 'object' && error !== null && (error as { name?: unknown }).name === 'QuotaExceededError';
}

/**
 * Drops the oldest copies until at most `limits.entries` are kept and they
 * take at most `limits.bytes` together; copy `keep` (just written) is never
 * dropped, even alone over the budget: it is the newest work there is.
 */
export async function keepWithinLimits(storage: RecoveryStorage, keep: string, limits: RecoveryLimits): Promise<void> {
  const entries = [...(await storage.list())].sort((a, b) => b.savedAt - a.savedAt);
  const kept = entries.find((entry) => entry.id === keep);
  let count = kept ? 1 : 0;
  let total = kept?.size ?? 0;
  for (const entry of entries) {
    if (entry.id === keep) continue;
    if (count + 1 <= limits.entries && total + entry.size <= limits.bytes) {
      count++;
      total += entry.size;
    } else {
      await storage.remove(entry.id);
    }
  }
}

/**
 * The copies to offer back: those whose window is gone (no live session holds
 * them, see liveness.ts) and not this window's own, newest first.
 */
export function orphansOf(entries: readonly RecoveryMeta[], own: string, live: ReadonlySet<string>): RecoveryMeta[] {
  return entries.filter((entry) => entry.owner !== own && !live.has(entry.owner)).sort((a, b) => b.savedAt - a.savedAt);
}

/** Copies in memory only: the tests. `quota` makes a write past it fail as the browser's would. */
export function memoryRecoveryStorage({ quota = Infinity }: { readonly quota?: number } = {}): RecoveryStorage {
  const kept = new Map<string, { meta: RecoveryMeta; bytes: Uint8Array }>();
  const used = (except: string) => [...kept.values()].reduce((sum, entry) => sum + (entry.meta.id === except ? 0 : entry.bytes.length), 0);
  return {
    async put(meta, bytes) {
      if (used(meta.id) + bytes.length > quota) throw new DOMException('The quota has been exceeded.', 'QuotaExceededError');
      kept.set(meta.id, { meta, bytes: bytes.slice() });
    },
    list: async () => [...kept.values()].map((entry) => entry.meta),
    bytes: async (id) => kept.get(id)?.bytes.slice() ?? null,
    async setOwner(id, owner) {
      const entry = kept.get(id);
      if (!entry) return false;
      kept.set(id, { ...entry, meta: { ...entry.meta, owner } });
      return true;
    },
    remove: async (id) => void kept.delete(id),
  };
}
