// Opening a Recent entry's file again. Called from the click on the entry,
// so the browser can show its permission prompt (it needs the user's
// gesture). The file then opens as a picked one does: the same open, with
// the handle so Save writes back over it, and the stamp of the snapshot read
// here as the changed-on-disk baseline.

import type { FileStamp } from '@vitela/viewer';
import type { RecentHandle } from './recents';

export type Reopened =
  | { readonly kind: 'opened'; readonly file: File; readonly stamp: FileStamp }
  /** The browser, or the user, refused access to the file. */
  | { readonly kind: 'denied' }
  /** The file is no longer where it was (moved, renamed or deleted). */
  | { readonly kind: 'missing' }
  | { readonly kind: 'unreadable'; readonly reason: string };

const named = (error: unknown, name: string) => error instanceof DOMException && error.name === name;

/** Read and write access to `handle`, asking the user where the browser no longer grants it. */
async function access(handle: RecentHandle): Promise<boolean> {
  try {
    const now = (await handle.queryPermission?.({ mode: 'readwrite' })) ?? 'granted';
    if (now === 'granted') return true;
    return (await handle.requestPermission?.({ mode: 'readwrite' })) === 'granted';
  } catch {
    return false;
  }
}

export async function reopen(handle: RecentHandle): Promise<Reopened> {
  if (!(await access(handle))) return { kind: 'denied' };
  try {
    const file = await handle.getFile();
    return { kind: 'opened', file, stamp: { lastModified: file.lastModified, size: file.size } };
  } catch (error) {
    if (named(error, 'NotFoundError')) return { kind: 'missing' };
    if (named(error, 'NotAllowedError') || named(error, 'SecurityError')) return { kind: 'denied' };
    return { kind: 'unreadable', reason: error instanceof Error ? error.message : String(error) };
  }
}

/**
 * Whether this browser keeps a Recent list: only where files open with a
 * handle (Chromium's File System Access picker) and the handles can be
 * stored (IndexedDB). Firefox and WebKit hand out no handles, so nothing
 * could be opened again without the user picking it: they show no list.
 */
export function recentsSupported(win: object): boolean {
  const w = win as { showOpenFilePicker?: unknown; indexedDB?: unknown };
  return typeof w.showOpenFilePicker === 'function' && !!w.indexedDB;
}
