// The Recent list of the home page (T-272): the PDFs opened with a file
// handle, newest first, so a click opens one again.
//
// Only Chromium hands out file handles (its picker, a drop, an OS launch),
// and only a handle can open a file again without the user picking it: so
// only Chromium keeps a list (see `recentsSupported`). An entry keeps the
// handle (structured-cloneable into IndexedDB), the file's name, size and
// modified time, the page count and when it was opened; never the file's
// bytes. Removing an entry, or clearing the list, removes it from Vitela's
// list only: the file is never touched.
//
// Container logic, no markup. The storage is an interface: IndexedDB in the
// browser, an in-memory one in tests.

/** A `FileSystemFileHandle` as the list uses it. Structural so tests can fake it. */
export interface RecentHandle {
  readonly kind: string;
  readonly name: string;
  getFile(): Promise<File>;
  createWritable(): Promise<{ write(data: Uint8Array): Promise<void>; close(): Promise<void> }>;
  /** Whether `other` is the same file; where absent, name and size tell files apart. */
  isSameEntry?(other: unknown): Promise<boolean>;
  queryPermission?(descriptor: { mode: 'readwrite' }): Promise<PermissionState>;
  requestPermission?(descriptor: { mode: 'readwrite' }): Promise<PermissionState>;
}

export interface RecentEntry {
  /** Stable for the entry's life in the list: what Remove names. */
  readonly id: string;
  readonly handle: RecentHandle;
  readonly name: string;
  /** The file's size and modified time when it was last opened. */
  readonly size: number;
  readonly lastModified: number;
  readonly pageCount: number;
  /** When it was last opened, in ms since the epoch. */
  readonly openedAt: number;
}

/** A file that has just opened, as the list remembers it. */
export type OpenedRecent = Omit<RecentEntry, 'id' | 'openedAt'>;

/** Where the list is kept: all of it, read and written as one. */
export interface RecentStorage {
  load(): Promise<readonly RecentEntry[]>;
  save(entries: readonly RecentEntry[]): Promise<void>;
}

/** How many entries the list keeps; an older one gives way. */
export const RECENT_CAP = 12;

export interface Recents {
  subscribe(listener: () => void): () => void;
  /** The list, newest first; `null` until the stored list has loaded. */
  entries(): readonly RecentEntry[] | null;
  /** Settles once the stored list has loaded (or failed to: the list is then empty). */
  readonly loaded: Promise<void>;
  /** Puts the file at the top: a new entry, or the one it already has, with its new details. */
  remember(opened: OpenedRecent): Promise<void>;
  /** Takes the entry off the list (only the list: the file is untouched). */
  forget(id: string): Promise<void>;
  /** Empties the list. */
  clear(): Promise<void>;
}

/** Whether a handle the editor reports can be kept: a real file handle the list can compare and open again. */
export function isRecentHandle(handle: unknown): handle is RecentHandle {
  const candidate = handle as Partial<RecentHandle> | null | undefined;
  return (
    candidate?.kind === 'file' &&
    typeof candidate.getFile === 'function' &&
    typeof candidate.createWritable === 'function' &&
    typeof candidate.isSameEntry === 'function'
  );
}

async function sameFile(a: RecentEntry, b: OpenedRecent): Promise<boolean> {
  if (a.handle.isSameEntry && b.handle.isSameEntry) {
    try {
      return await a.handle.isSameEntry(b.handle);
    } catch {
      return false;
    }
  }
  return a.name === b.name && a.size === b.size;
}

let counter = 0;
const newId = (openedAt: number) => `${openedAt.toString(36)}-${(counter++).toString(36)}-${Math.random().toString(36).slice(2, 8)}`;

export function createRecents(storage: RecentStorage, now: () => number = Date.now): Recents {
  const listeners = new Set<() => void>();
  let list: readonly RecentEntry[] | null = null;
  const publish = (next: readonly RecentEntry[]) => {
    list = next;
    for (const listener of listeners) listener();
  };

  /** The stored list, or the one in memory when the storage cannot be read. */
  const read = async (): Promise<readonly RecentEntry[]> => {
    try {
      return await storage.load();
    } catch {
      return list ?? [];
    }
  };

  const loaded = read().then(publish);
  /** One change at a time, each from what is stored then (another window may have changed it). */
  let queue: Promise<unknown> = loaded;
  const change = (edit: (current: readonly RecentEntry[]) => Promise<readonly RecentEntry[]>): Promise<void> => {
    const run = queue.then(async () => {
      const next = await edit(await read());
      publish(next);
      // A list that cannot be stored still serves this page.
      await storage.save(next).catch(() => {});
    });
    queue = run.catch(() => {});
    return run;
  };

  return {
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    entries: () => list,
    loaded,
    remember: (opened) =>
      change(async (current) => {
        const kept: RecentEntry[] = [];
        for (const entry of current) if (!(await sameFile(entry, opened))) kept.push(entry);
        const openedAt = now();
        return [{ ...opened, id: newId(openedAt), openedAt }, ...kept].slice(0, RECENT_CAP);
      }),
    forget: (id) => change(async (current) => current.filter((entry) => entry.id !== id)),
    clear: () => change(async () => []),
  };
}

/** Keeps the list in memory only: tests, and a page whose IndexedDB is unavailable. */
export function memoryStorage(): RecentStorage {
  let stored: readonly RecentEntry[] = [];
  return {
    load: async () => stored,
    save: async (entries) => void (stored = entries),
  };
}
