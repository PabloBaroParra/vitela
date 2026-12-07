// Starts crash recovery for this window (T-275): its session's lock, the
// copies in IndexedDB, autosave, and the flush when the page is hidden.
//
// Off where the browser lacks Web Locks or IndexedDB: without the lock no
// window could tell a crashed window's copy from a live one's (liveness.ts),
// and without IndexedDB there is nowhere to keep one. Every engine the app
// supports has both.
//
// `navigator.storage.persist()` is not asked for: a copy matters for minutes,
// until the user saves or recovers it, and Firefox would put a permission
// prompt in front of the user for it. Best-effort storage keeps it unless the
// browser runs short of space, which `status` already reports.

import { createAutosave, flushWhenHidden, recoveryOffers, type Autosave, type RecoveryOffers } from './autosave';
import { indexedDbRecovery } from './indexedDbRecovery';
import { webLocksLiveness, type SessionLocks } from './liveness';

/** The parts of `Window` crash recovery uses. */
export interface RecoveryHost extends EventTarget {
  readonly navigator: { readonly locks?: SessionLocks };
  readonly indexedDB?: IDBFactory;
  readonly document: EventTarget & { readonly visibilityState: string };
}

export function startRecovery(win: RecoveryHost): { readonly autosave: Autosave; readonly offers: RecoveryOffers } | undefined {
  const { locks } = win.navigator;
  if (!locks || !win.indexedDB) return undefined;
  const liveness = webLocksLiveness(locks);
  const storage = indexedDbRecovery(win.indexedDB);
  const autosave = createAutosave({ storage, session: liveness.session });
  flushWhenHidden(win, autosave);
  return { autosave, offers: recoveryOffers(storage, liveness) };
}
