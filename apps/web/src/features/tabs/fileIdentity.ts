// Which file a document tab holds, so opening that file again focuses its
// tab instead of opening it twice (the native apps' rule, T-274).
//
// Where the browser hands out file handles (Chromium's picker, a drop, an OS
// launch, a Recent entry), two handles are the same file when
// `FileSystemHandle.isSameEntry` says so: a file saved over since (new size
// and time) is still the one open, a copy elsewhere with the same name is
// not. Without handles (Firefox, WebKit) a file is its name, size and
// modified time: the closest a page can get, and a saved copy is a download,
// never the opened file itself.

import type { PdfSource } from '@vitela/viewer';

/** A handle the browser can compare with another (`FileSystemFileHandle`). Structural so tests can fake it. */
interface ComparableHandle {
  isSameEntry(other: unknown): Promise<boolean>;
}

/** What a tab knows of the file it opened. */
export interface TabFile {
  readonly name: string;
  /** Unknown for a source that is not a `File` (bytes a host handed over). */
  readonly size?: number;
  readonly lastModified?: number;
  /** The browser's handle on the file, when it gave one. */
  readonly handle?: unknown;
}

/** The file `source` is, as a tab keeps it. */
export function fileOf(source: PdfSource, handle?: unknown): TabFile {
  if (typeof File !== 'undefined' && source instanceof File) {
    return { name: source.name, size: source.size, lastModified: source.lastModified, handle };
  }
  return handle === undefined ? { name: source.name } : { name: source.name, handle };
}

const comparable = (handle: unknown): handle is ComparableHandle =>
  typeof handle === 'object' && handle !== null && typeof (handle as Partial<ComparableHandle>).isSameEntry === 'function';

/** Whether `a` and `b` are one file (see the top of this file). */
export async function sameFile(a: TabFile, b: TabFile): Promise<boolean> {
  if (comparable(a.handle) && comparable(b.handle)) {
    try {
      return await a.handle.isSameEntry(b.handle);
    } catch {
      // The browser could not compare them (a file gone since): the stamp decides.
    }
  }
  return (
    a.name === b.name &&
    a.size !== undefined &&
    a.lastModified !== undefined &&
    a.size === b.size &&
    a.lastModified === b.lastModified
  );
}

/** The key of the tab holding `file`, or `null`: of two, the one that wrote it last. */
export async function findOpen(
  tabs: readonly { readonly key: number; readonly file: TabFile | null; readonly displaced?: boolean }[],
  file: TabFile,
): Promise<number | null> {
  for (const tab of [...tabs].sort((a, b) => Number(a.displaced ?? false) - Number(b.displaced ?? false))) {
    if (tab.file && (await sameFile(tab.file, file))) return tab.key;
  }
  return null;
}
