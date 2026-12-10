// The browser's Back and Forward around an open document (T-273).
//
// Opening a document (picked, dropped, launched by the OS) swaps the page's
// intro for the editor in place. Without an entry of its own, the browser's
// Back then left Vitela altogether. So an opened document pushes one: the
// same page, with a `#document` hash, and a state that names the document
// (`{ vitela: 'document', id, load }`, `id` its generation; a later in-app
// tab per document would push one per tab). The hash, not a path: every app
// path is already a page (`/edit` is a tool), the host and the service
// worker route on the path alone, so a reload of any document URL loads the
// page it was opened from.
//
// - Back off the entry closes the document: the page it was opened from shows.
// - With unsaved edits (the workspace's `onDirtyChange`, as T-267's warning
//   and the PWA update's hold use), Back does not lose them: the entry is
//   pushed again, so the page stays on it, and the discard question shows.
//   Keep editing leaves things as they are; Discard closes the document and
//   goes back off the entry. `beforeunload` never fires for these.
// - A document's bytes are not kept anywhere, so a document entry with no
//   open document behind it (Forward after a close, a reload, an entry an
//   earlier load of the page pushed) has nothing to show. At load such an
//   entry is replaced by the plain page URL; reached by Forward, the page
//   steps back off it, so Forward does nothing.
// - The in-app way home (the header's Vitela link) goes through the same
//   question and the same Back, so the history reads the same either way.
// - Document tabs (T-274): the page keeps ONE document entry for all its
//   tabs, its `id` the active tab. Switching tabs replaces it. Back closes
//   the active tab (asking first when it has unsaved edits); while another
//   tab is still open the page stays on the entry, now naming the tab that
//   took over (`connect`'s close says which), so each Back closes one tab
//   and the last one goes home. The header's link closes the active tab the
//   same way, and only goes on home once no tab is left.
//   The mode entries (below) belong to the workspace, not to a tab: Back onto
//   one a tab switch left behind steps back a mode and relabels it with the
//   active tab; only Back off the first document entry closes a tab.
//
// - Modes (the mode bar): each mode is a path (`/edit`, `/annotate`…), and
//   `navigate` goes to one as a new entry, so Back and Forward step through
//   the modes and a mode's URL can be shared or reloaded. With a document
//   open the new entry is the document's (its state and hash), so Back steps
//   back through the modes first and closes the document only off its first
//   entry. A document opened on the home page (`/`) lands on the editor's
//   mode (`documentPath`, the app's landing mode): its entry is that mode's
//   path, and Back from it is home again.
//
// History is the app's: the embeddable viewer (@vitela/viewer) never touches
// its host page's history.

/** The hash of a document entry's URL. */
export const DOCUMENT_HASH = '#document';

/** A document entry's `history.state`. */
export interface DocumentState {
  readonly vitela: 'document';
  /** The open document (the workspace's generation for it), or the active document tab. */
  readonly id: number;
  /** Which load of the page pushed it: ids restart at every load. */
  readonly load: string;
}

export function isDocumentState(state: unknown): state is DocumentState {
  return (
    typeof state === 'object' &&
    state !== null &&
    (state as Partial<DocumentState>).vitela === 'document' &&
    typeof (state as Partial<DocumentState>).id === 'number'
  );
}

/** The parts of `window` the controller uses. Structural so tests can fake it. */
export interface HistoryWindow {
  readonly history: Pick<History, 'state' | 'pushState' | 'replaceState' | 'back'>;
  readonly location: Pick<Location, 'pathname' | 'search' | 'hash'>;
  addEventListener(type: 'popstate', listener: (event: PopStateEvent) => void): void;
  removeEventListener(type: 'popstate', listener: (event: PopStateEvent) => void): void;
}

export interface DocumentHistory {
  /** The workspace's open document changed: its id, or `null` once none is open. */
  documentChanged(id: number | null): void;
  /** Whether the open document has unsaved edits (the workspace's `onDirtyChange`). */
  dirtyChanged(dirty: boolean): void;
  /**
   * Sets what closes the open document; returns the undo. With document
   * tabs, `close` closes the active tab and returns the id of the tab that
   * took over (`null`, or nothing, when none is left).
   */
  connect(close: () => number | null | void): () => void;
  /**
   * Leaves the open document the in-app way: asks first when it has unsaved
   * edits, closes it, goes back off its entry, then runs `then` (once the
   * document is clean, so no unload warning fires). False when no document
   * is open: nothing to leave, `then` is not run.
   */
  leave(then?: () => void): boolean;
  /** Whether the discard question shows. */
  confirming(): boolean;
  /** Told when `confirming()` changes. Returns the unsubscribe. */
  subscribe(listener: () => void): () => void;
  /** The question's "Keep editing": the document stays open. */
  keep(): void;
  /** The question's "Discard": the document closes, its edits lost. */
  discard(): void;
  /** Stops listening to the window. */
  dispose(): void;
  /** The page's path now (it follows Back, Forward and `navigate`); null where history is left alone. */
  path(): string | null;
  /** Told when `path()` changes. Returns the unsubscribe. */
  subscribePath(listener: () => void): () => void;
  /** Goes to `path` (a mode's or a tool's) as a new entry: the open document's, when one is open. */
  navigate(path: string): void;
}

export interface DocumentHistoryOptions {
  /** The path a document opened on `path` lands on (the home page's documents land on a mode). Default: `path` itself. */
  readonly documentPath?: (path: string) => string;
}

/** History left alone: what the app uses when it is given none (tests, a host page). */
export const NO_HISTORY: DocumentHistory = {
  documentChanged: () => {},
  dirtyChanged: () => {},
  connect: () => () => {},
  leave: () => false,
  confirming: () => false,
  subscribe: () => () => {},
  keep: () => {},
  discard: () => {},
  dispose: () => {},
  path: () => null,
  subscribePath: () => () => {},
  navigate: () => {},
};

function newLoadId(): string {
  return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
}

export function documentHistory(
  win: HistoryWindow,
  loadId: () => string = newLoadId,
  { documentPath = (path) => path }: DocumentHistoryOptions = {},
): DocumentHistory {
  const load = loadId();
  const { history } = win;
  // Read live: the page moves between paths (modes) while it runs.
  const location = {
    get pathname() {
      return win.location.pathname;
    },
    get search() {
      return win.location.search;
    },
    get hash() {
      return win.location.hash;
    },
  };
  const pageUrl = () => `${location.pathname}${location.search}`;
  /** The URL of the open document's entry, on the page it is on now. */
  const documentUrl = () => `${documentPath(location.pathname)}${location.search}${DOCUMENT_HASH}`;
  const pathListeners = new Set<() => void>();
  let shownPath = location.pathname;
  const pathMoved = () => {
    if (shownPath === location.pathname) return;
    shownPath = location.pathname;
    for (const listener of [...pathListeners]) listener();
  };
  /** The URL of the document entry the page was last on: Back with unsaved edits stays there. */
  let entryUrl = '';
  const pushEntry = (state: DocumentState, url: string) => {
    history.pushState(state, '', url);
    entryUrl = url;
    pathMoved();
  };
  const replaceEntry = (state: DocumentState, url: string) => {
    history.replaceState(state, '', url);
    entryUrl = url;
    pathMoved();
  };
  const ours = (state: unknown): state is DocumentState => isDocumentState(state) && state.load === load;

  // A document entry this load did not push has no document behind it: the
  // reload of a document URL shows the page it was opened from.
  if (isDocumentState(history.state) || location.hash === DOCUMENT_HASH) history.replaceState(null, '', pageUrl());

  let open: number | null = null;
  let dirty = false;
  let close: () => number | null | void = () => {};
  let asking = false;
  /** What `leave` runs once the page is back off the entry and the document is clean. */
  let after: (() => void) | null = null;
  /** The page asked to go back off the entry and has not got there yet. */
  let leaving = false;
  const listeners = new Set<() => void>();

  const setAsking = (next: boolean) => {
    if (asking === next) return;
    asking = next;
    for (const listener of [...listeners]) listener();
  };
  const runAfter = () => {
    if (leaving || dirty || !after) return;
    const then = after;
    after = null;
    then();
  };
  const entry = (id: number): DocumentState => ({ vitela: 'document', id, load });
  /**
   * Closes the open document (the active tab) and, if none is left and the
   * page is on its entry, goes back off it; with a tab left, stays there.
   */
  const closeAndLeave = (then: (() => void) | null) => {
    open = null;
    after = then;
    const next = close() ?? null;
    if (next !== null) {
      open = next;
      after = null;
      if (ours(history.state)) replaceEntry(entry(next), pageUrl() + DOCUMENT_HASH);
      else pushEntry(entry(next), pageUrl() + DOCUMENT_HASH);
      return;
    }
    if (ours(history.state)) {
      leaving = true;
      history.back();
    }
    runAfter();
  };

  const onPopState = (event: PopStateEvent) => {
    pathMoved();
    const state: unknown = event.state;
    if (ours(state)) entryUrl = `${pageUrl()}${DOCUMENT_HASH}`;
    if (leaving && !ours(state)) {
      leaving = false;
      runAfter();
      return;
    }
    if (ours(state) && open !== null) {
      // A mode step: the modes belong to the workspace, not to one tab, so an
      // entry a tab switch left behind is a mode of the tab on screen now.
      if (state.id !== open) replaceEntry(entry(open), `${pageUrl()}${DOCUMENT_HASH}`);
      return;
    }
    if (open === null) {
      // Forward onto a closed document's entry: nothing to show, step back off it.
      if (isDocumentState(state)) history.back();
      return;
    }
    if (dirty) {
      // Back to the document's entry (the mode it was on), so the page stays put while it asks.
      pushEntry(entry(open), entryUrl || pageUrl() + DOCUMENT_HASH);
      setAsking(true);
      return;
    }
    open = null;
    const next = close() ?? null;
    if (next !== null) {
      // Another tab is still open: back onto an entry, naming it.
      open = next;
      pushEntry(entry(next), entryUrl || pageUrl() + DOCUMENT_HASH);
    }
  };
  win.addEventListener('popstate', onPopState);

  return {
    documentChanged(id) {
      if (id === null) {
        if (open !== null) closeAndLeave(null);
        setAsking(false);
        return;
      }
      const state = entry(id);
      // Another document in place of the open one keeps the one entry: Back
      // goes to the page, not to a document no longer there.
      open = id;
      if (ours(history.state)) replaceEntry(state, documentUrl());
      else pushEntry(state, documentUrl());
    },
    dirtyChanged(next) {
      dirty = next;
      runAfter();
    },
    connect(next) {
      close = next;
      return () => {
        if (close === next) close = () => {};
      };
    },
    leave(then) {
      if (open === null) return false;
      if (dirty) {
        after = then ?? null;
        setAsking(true);
      } else {
        closeAndLeave(then ?? null);
      }
      return true;
    },
    confirming: () => asking,
    subscribe(listener) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    keep() {
      after = null;
      setAsking(false);
    },
    discard() {
      if (!asking) return;
      const then = after;
      setAsking(false);
      closeAndLeave(then);
    },
    dispose() {
      win.removeEventListener('popstate', onPopState);
      listeners.clear();
      pathListeners.clear();
    },
    path: () => shownPath,
    subscribePath(listener) {
      pathListeners.add(listener);
      return () => void pathListeners.delete(listener);
    },
    navigate(path) {
      if (path === location.pathname) return;
      if (open !== null) {
        pushEntry(entry(open), `${path}${DOCUMENT_HASH}`);
        return;
      }
      history.pushState(null, '', path);
      pathMoved();
    },
  };
}
