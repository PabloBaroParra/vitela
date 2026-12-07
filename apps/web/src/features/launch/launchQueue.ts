// PDFs the OS opens with the installed app (T-266).
//
// The manifest's `file_handlers` offer the installed app for PDFs ("Open
// with", double-click once it is the default); Chromium then starts it and
// hands the files over through `window.launchQueue`, as FileSystemFileHandles.
// Other browsers have no launch queue and install no file handlers: there is
// nothing to watch.
//
// The consumer is set once, at startup, and keeps every launch's files, in
// the order the launches came, until the page can open them (the engine loads
// after the first launch arrives; a later one may come while a dialog is
// open, see App.tsx). A
// launched file opens as a picked one does: the same open, with the handle so
// Save writes back over it. Several files launched together open one
// document tab each (T-274): every PDF, in the order the OS listed them;
// with no PDF among them, the first file (the engine then says why it is not
// a PDF). The page takes them one at a time (`pending`, then `take`), the
// next one offered as the last is taken. A launch with no file it can read
// is not dropped: it is offered as an open that fails with the read's error,
// so the page says "Could not open …" as for any other file.
//
// Each file is read once, when the launch arrives, and stamped (modified
// time and size) from that same snapshot: the changed-on-disk check on Save
// compares against the bytes that were opened, so a change made while the
// engine loaded is caught rather than written over.
//
// The manifest's `launch_handler` (T-276) sends a launch to the window
// already open, where Chromium supports it: the consumer is then called again
// for each one, for as long as the page is open, and each launched file opens
// in a tab of its own (or focuses the tab that has it). A launched file never
// replaces a document: only the empty home tab takes it in place. Browsers
// without `launch_handler` open a new window per launch, as before.

/** The handle Chromium launches the app with: a `FileSystemFileHandle`. Structural so tests can fake it. */
export interface LaunchFileHandle {
  readonly kind: string;
  readonly name: string;
  getFile(): Promise<File>;
  /** Present on a file the app may write back to (Save then saves over it). */
  createWritable?: () => Promise<{ write(data: Uint8Array): Promise<void>; close(): Promise<void> }>;
}

/** The launch's parameters; `files` is empty when the app was started without a file. */
export interface LaunchParams {
  readonly files: readonly LaunchFileHandle[];
}
export type LaunchConsumer = (params: LaunchParams) => void;
export interface LaunchQueue {
  setConsumer(consumer: LaunchConsumer): void;
}

/** What a launched file opens from: a `File`, or a stand-in whose read fails with why it could not be read. */
export interface LaunchedSource {
  readonly name: string;
  arrayBuffer(): Promise<ArrayBuffer>;
}

/** A file's modified time and size, as Save's changed-on-disk check compares them. */
export interface LaunchStamp {
  readonly lastModified: number;
  readonly size: number;
}

/** A launched file, ready to open; `handle` when the browser lets Save write back to it. */
export interface LaunchedFile {
  readonly file: LaunchedSource;
  readonly handle?: LaunchFileHandle & { readonly createWritable: NonNullable<LaunchFileHandle['createWritable']> };
  /** With `handle`: the stamp of the very snapshot `file` is, the baseline Save compares the disk with. */
  readonly stamp?: LaunchStamp;
}

/** What the page reads of the launches (`useSyncExternalStore`-shaped). */
export interface AppLaunches {
  subscribe(listener: () => void): () => void;
  /** The launched file the page has not opened yet; `null` when there is none. */
  pending(): LaunchedFile | null;
  /** Hands `launched` over: `true` the first time, so the page opens it once. */
  take(launched: LaunchedFile): boolean;
}

/** For browsers without a launch queue, dev and tests: nothing is ever launched. */
export const NO_LAUNCHES: AppLaunches = {
  subscribe: () => () => {},
  pending: () => null,
  take: () => false,
};

/** The browser's launch queue, where it has one (Chromium). */
export function launchQueueOf(win: object): LaunchQueue | undefined {
  const queue = (win as { launchQueue?: Partial<LaunchQueue> }).launchQueue;
  return typeof queue?.setConsumer === 'function' ? (queue as LaunchQueue) : undefined;
}

const isPdf = (file: File): boolean => file.type === 'application/pdf' || file.name.toLowerCase().endsWith('.pdf');

const writable = (handle: LaunchFileHandle): handle is NonNullable<LaunchedFile['handle']> =>
  typeof handle.createWritable === 'function';

/** A handle's file, or why it cannot be read. */
type Read = { readonly file: File; readonly handle: LaunchFileHandle } | { readonly name: string; readonly error: unknown };

/** Each file handle's file, or the reason it cannot be read. */
function readAll(handles: readonly LaunchFileHandle[]): Promise<Read[]> {
  return Promise.all(
    handles.map(async (handle): Promise<Read> => {
      if (handle.kind !== 'file') return { name: handle.name, error: new Error('it is a folder, not a file') };
      try {
        return { file: await handle.getFile(), handle };
      } catch (error) {
        return { name: handle.name, error };
      }
    }),
  );
}

/** The launched file `read` opens as: with its handle and that snapshot's stamp where Save can write back. */
function launchedFrom(read: Read): LaunchedFile {
  if (!('file' in read)) return { file: { name: read.name, arrayBuffer: () => Promise.reject(read.error) } };
  const { file, handle } = read;
  return writable(handle) ? { file, handle, stamp: { lastModified: file.lastModified, size: file.size } } : { file };
}

/** What a launch opens: its PDFs, else its first readable file, else its first file's read error. */
function choose(reads: readonly Read[]): LaunchedFile[] {
  const files = reads.filter((read): read is Extract<Read, { file: File }> => 'file' in read);
  const pdfs = files.filter((read) => isPdf(read.file));
  const chosen = pdfs.length > 0 ? pdfs : [files[0] ?? reads[0]].filter((read) => read !== undefined);
  return chosen.map(launchedFrom);
}

/** Takes the app's launches from `queue`, from the start. */
export function watchLaunches(queue: LaunchQueue): AppLaunches {
  const listeners = new Set<() => void>();
  /** Every launch's files not taken yet, in the order the launches came; the first one offered. */
  let waiting: LaunchedFile[] = [];
  /** The launches read so far, in order: a launch read quickly still waits for the one before it. */
  let arrived: Promise<void> = Promise.resolve();

  queue.setConsumer(({ files }) => {
    if (files.length === 0) return;
    // Read now, so the stamp is the file as it was launched; queued in order.
    const read = readAll(files);
    arrived = arrived.then(async () => {
      const chosen = choose(await read);
      if (chosen.length === 0) return;
      waiting = [...waiting, ...chosen];
      for (const listener of listeners) listener();
    });
  });

  return {
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    pending: () => waiting[0] ?? null,
    take(launched) {
      if (waiting[0] !== launched) return false;
      waiting = waiting.slice(1);
      for (const listener of listeners) listener();
      return true;
    },
  };
}
