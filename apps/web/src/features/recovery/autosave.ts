// Autosave for crash recovery (T-275), the web twin of Linux's
// apps/linux-gtk/src/app/recovery: while a document tab has unsaved edits,
// a copy of what Save would write is kept on this device, one per tab; a
// Save, a Discard or a close deletes it; a crash, or a page closed with
// unsaved edits, leaves it, and the next start offers it back
// (`recoveryOffers`, the home page's Recover section).
//
// - When: `scheduler.ts` — a little after the last edit (`edited`), at most
//   once at a time per tab, at once when the page is hidden (`flush`).
// - What: the tab's `WorkspaceSnapshot` (the viewer settles the queued edits
//   and asks the engine; the bytes come over from its worker by transfer).
//   A document that holds encrypted content is never written — the core's
//   rule, `holdsEncryptedContent` — and any copy it had goes: a recovery copy
//   is stored decrypted, somewhere the user never chose.
// - Where: `RecoveryStorage` (IndexedDB), within `RECOVERY_LIMITS`. A full
//   storage is said (`status`), and editing carries on.
// - Whose: every copy carries this window's session (liveness.ts), so a
//   window still open never has its copies offered as left behind.
//
// The undo history is not kept: a recovered document starts a fresh one, as
// on Linux. Container logic, no markup, no React.

import type { WorkspaceSnapshot } from '@vitela/viewer';
import { createScheduler } from './scheduler';
import type { Liveness } from './liveness';
import {
  RECOVERY_LIMITS,
  isQuotaError,
  keepWithinLimits,
  orphansOf,
  type RecoveryLimits,
  type RecoveryMeta,
  type RecoveryStorage,
} from './recoveryStore';

/** `full`: the browser refused the last copy for want of space; `failed`: the storage failed another way. */
export type AutosaveStatus = 'ok' | 'full' | 'failed';

/** How long after the last edit a copy is written, and the longest an edited tab goes without one. */
export const AUTOSAVE_DELAY = 2000;
export const AUTOSAVE_MAX_WAIT = 15000;

export interface Autosave {
  /** This window's session: the owner every copy it writes carries. */
  readonly session: string;
  /** Where a tab's copy comes from (the tabs, once mounted). Returns the disconnect. */
  connect(source: (tab: number) => Promise<WorkspaceSnapshot>): () => void;
  /** Tab `tab` recorded an edit. */
  edited(tab: number): void;
  /** Tab `tab` has nothing to recover any more (saved, discarded or closed): its copy goes. */
  forget(tab: number): Promise<void>;
  /** Tab `tab` holds a recovered copy: its later copies replace that one. */
  adopt(tab: number, id: string): void;
  /** Writes every waiting copy now: the page is being hidden, or going away. */
  flush(): void;
  status(): AutosaveStatus;
  subscribe(listener: () => void): () => void;
}

interface AutosaveOptions {
  readonly storage: RecoveryStorage;
  readonly session: string;
  readonly delay?: number;
  readonly maxWait?: number;
  readonly limits?: RecoveryLimits;
}

let counter = 0;
const newId = () => `${Date.now().toString(36)}-${(counter++).toString(36)}-${Math.random().toString(36).slice(2, 8)}`;

export function createAutosave({
  storage,
  session,
  delay = AUTOSAVE_DELAY,
  maxWait = AUTOSAVE_MAX_WAIT,
  limits = RECOVERY_LIMITS,
}: AutosaveOptions): Autosave {
  let source: ((tab: number) => Promise<WorkspaceSnapshot>) | null = null;
  /** Each tab's copy, once it has one. */
  const copies = new Map<number, string>();
  /** Bumped by every forget: a write that started before one must not leave a copy behind. */
  const epochs = new Map<number, number>();
  const epochOf = (tab: number) => epochs.get(tab) ?? 0;
  let status: AutosaveStatus = 'ok';
  const listeners = new Set<() => void>();
  const setStatus = (next: AutosaveStatus) => {
    if (next === status) return;
    status = next;
    for (const listener of [...listeners]) listener();
  };

  const drop = async (tab: number) => {
    const id = copies.get(tab);
    copies.delete(tab);
    if (id !== undefined) await storage.remove(id).catch(() => {});
  };

  const write = async (tab: number) => {
    if (!source) return;
    const epoch = epochOf(tab);
    let snapshot: WorkspaceSnapshot;
    try {
      snapshot = await source(tab);
    } catch {
      // The engine could not take it (the document went meanwhile): the next edit tries again.
      return;
    }
    if (epochOf(tab) !== epoch || snapshot.kind === 'busy') return;
    if (snapshot.kind !== 'document') {
      await drop(tab);
      return;
    }
    const id = copies.get(tab) ?? newId();
    const meta: RecoveryMeta = {
      id,
      owner: session,
      name: snapshot.name,
      pageCount: snapshot.pageCount,
      savedAt: Date.now(),
      size: snapshot.bytes.byteLength,
      breaksSignatures: snapshot.breaksSignatures,
      ...(snapshot.fileHandle ? { fileHandle: snapshot.fileHandle } : {}),
      ...(snapshot.opened ? { opened: snapshot.opened } : {}),
    };
    try {
      await storage.put(meta, snapshot.bytes);
    } catch (error) {
      setStatus(isQuotaError(error) ? 'full' : 'failed');
      return;
    }
    // Forgotten while it was written: the copy must not outlive the forget.
    if (epochOf(tab) !== epoch) {
      await storage.remove(id).catch(() => {});
      return;
    }
    copies.set(tab, id);
    setStatus('ok');
    await keepWithinLimits(storage, id, limits).catch(() => {});
  };

  const scheduler = createScheduler({ delay, maxWait, run: write });

  return {
    session,
    connect(next) {
      source = next;
      return () => {
        if (source === next) source = null;
      };
    },
    edited: (tab) => scheduler.touch(tab),
    async forget(tab) {
      epochs.set(tab, epochOf(tab) + 1);
      const settled = scheduler.cancel(tab);
      const id = copies.get(tab);
      copies.delete(tab);
      await settled;
      if (id !== undefined) await storage.remove(id).catch(() => {});
    },
    adopt(tab, id) {
      copies.set(tab, id);
    },
    flush: () => scheduler.flush(),
    status: () => status,
    subscribe(listener) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
}

/** A copy taken back to reopen: its details and its bytes. */
export interface ClaimedCopy {
  readonly meta: RecoveryMeta;
  readonly bytes: Uint8Array;
}

/** The copies left by windows that are gone: what the home page offers to recover. */
export interface RecoveryOffers {
  /** Newest first; empty when the storage cannot be read. */
  list(): Promise<readonly RecoveryMeta[]>;
  /**
   * Takes copy `id` for this window (another window starting now no longer
   * offers it) and reads its bytes. `null` when it is gone, or a live window
   * took it meanwhile.
   */
  claim(id: string): Promise<ClaimedCopy | null>;
  /** Deletes copy `id`: the user chose not to recover it. */
  discard(id: string): Promise<void>;
}

export function recoveryOffers(storage: RecoveryStorage, liveness: Liveness): RecoveryOffers {
  const orphans = async () => orphansOf(await storage.list(), liveness.session, await liveness.liveSessions());
  return {
    list: () => orphans().catch(() => []),
    async claim(id) {
      const offered = (await orphans()).find((entry) => entry.id === id);
      if (!offered || !(await storage.setOwner(id, liveness.session))) return null;
      const bytes = await storage.bytes(id);
      return bytes ? { meta: { ...offered, owner: liveness.session }, bytes } : null;
    },
    discard: (id) => storage.remove(id),
  };
}

/** The part of `Window` `flushWhenHidden` listens to. */
type HidingPage = EventTarget & { readonly document: EventTarget & { readonly visibilityState: string } };

/**
 * Writes the waiting copies when the page is hidden (switched away from,
 * minimised: the last moment a mobile browser promises) or goes away.
 * Returns the stop.
 */
export function flushWhenHidden(page: HidingPage, autosave: Pick<Autosave, 'flush'>): () => void {
  const onVisibility = () => {
    if (page.document.visibilityState === 'hidden') autosave.flush();
  };
  const onPageHide = () => autosave.flush();
  page.document.addEventListener('visibilitychange', onVisibility);
  page.addEventListener('pagehide', onPageHide);
  return () => {
    page.document.removeEventListener('visibilitychange', onVisibility);
    page.removeEventListener('pagehide', onPageHide);
  };
}
