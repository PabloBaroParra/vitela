// The document tabs' bookkeeping (T-274): which tabs are open, in what
// order, which one is active, and what each holds. No React and no engine,
// so every rule is tested on its own; `DocumentTabs` renders it.
//
// The rules mirror the native apps (apps/linux-gtk/src/app/tabs/list.rs):
// a new tab goes last and becomes active; closing the active tab hands over
// to its right-hand neighbour, or its left one when it was last; keys are
// never reused, so a stale key names nothing.
//
// The page starts with one empty tab: the home page (or a tool's page). The
// first file opens in that tab itself; every later one opens in a tab of its
// own. Closing the last tab leaves a fresh empty one: home again. The strip
// shows once two tabs are open (`showsStrip`): with one there is nothing to
// switch to, and the editor's bar keeps every row of height it had.
//
// An open that ends without a document (its password prompt cancelled, or
// the open failed) closes the tab made for it and goes back to the tab it was
// asked from; in the home tab it just forgets the file, and the home page
// shows why, as before tabs.

import type { TabFile } from './fileIdentity';

export type { TabFile } from './fileIdentity';

export interface Tab {
  /** The tab's identity for the page's lifetime; never reused. */
  readonly key: number;
  /** The file it opened (or is opening); `null` for an empty tab. */
  readonly file: TabFile | null;
  /** Its open document (the workspace's id for it); `null` until it is open. */
  readonly documentId: number | null;
  /** Whether its document has unsaved edits. */
  readonly dirty: boolean;
  /** Another tab wrote its file since: opening that file goes to the other one, while it is open. */
  readonly displaced: boolean;
  /** The tab that was active when this one was made for a file; `null` for the home tab. */
  readonly origin: number | null;
}

export interface TabsState {
  /** In strip order; never empty. */
  readonly tabs: readonly Tab[];
  readonly active: number;
}

export interface Tabs {
  state(): TabsState;
  /** Told after every change. Returns the unsubscribe. */
  subscribe(listener: () => void): () => void;
  /**
   * Where `file`, asked for from tab `from`, opens: in `from` itself while it
   * is empty (`fresh: false`), else in a new tab, last and made active.
   */
  place(from: number, file: TabFile): { readonly key: number; readonly fresh: boolean };
  activate(key: number): void;
  /** Activates the next tab (`1`) or the previous one (`-1`), wrapping round. */
  step(delta: 1 | -1): void;
  /** Closes `key`, unsaved edits and all (the caller asks first). */
  close(key: number): void;
  /** Tab `key`'s document opened (its id), or closed (`null`). */
  documentChanged(key: number, documentId: number | null): void;
  dirtyChanged(key: number, dirty: boolean): void;
  /**
   * Tab `key` wrote a file, or is about to (Save as). `holders` are the tabs
   * whose file it is: `key`, if among them, is the one that has it now; it no
   * longer holds the documents of the others, which are unsaved.
   */
  fileWritten(key: number, holders: readonly number[]): void;
  /** Tab `key`'s document is another file now (Save as). */
  fileChanged(key: number, file: TabFile): void;
  /** An open in tab `key` ended without a document (see the top of this file). */
  abandoned(key: number): void;
}

const emptyTab = (key: number): Tab => ({ key, file: null, documentId: null, dirty: false, displaced: false, origin: null });

/** The active tab. */
export function activeTab(state: TabsState): Tab {
  return state.tabs.find((tab) => tab.key === state.active) ?? state.tabs[0]!;
}

/** Whether the strip shows: two tabs or more. */
export function showsStrip(state: TabsState): boolean {
  return state.tabs.length > 1;
}

/** Whether Back has a tab to close: a document is open, or more than one tab is. */
export function documentsOpen(state: TabsState): boolean {
  return state.tabs.length > 1 || state.tabs[0]!.documentId !== null;
}

/**
 * What the page history keys on: the active tab while documents are open
 * (Back closes it), else `null` (the home page, nothing to close).
 */
export function viewKey(state: TabsState): number | null {
  return documentsOpen(state) ? state.active : null;
}

/** Whether any tab, shown or not, has unsaved edits. */
export function anyDirty(state: TabsState): boolean {
  return state.tabs.some((tab) => tab.dirty);
}

export function createTabs(): Tabs {
  let nextKey = 1;
  let state: TabsState = { tabs: [emptyTab(nextKey)], active: nextKey++ };
  const listeners = new Set<() => void>();

  const set = (next: TabsState) => {
    if (next === state) return;
    state = next;
    for (const listener of [...listeners]) listener();
  };
  const indexOf = (key: number) => state.tabs.findIndex((tab) => tab.key === key);
  const update = (key: number, change: (tab: Tab) => Tab) => {
    const index = indexOf(key);
    if (index < 0) return;
    const tab = state.tabs[index]!;
    const next = change(tab);
    if (next === tab) return;
    set({ ...state, tabs: state.tabs.map((each) => (each.key === key ? next : each)) });
  };
  /** Removes `key`; `then` names the tab to activate when it was the active one. */
  const remove = (key: number, then?: number) => {
    const index = indexOf(key);
    if (index < 0) return;
    const tabs = state.tabs.filter((tab) => tab.key !== key);
    if (tabs.length === 0) {
      const home = emptyTab(nextKey++);
      set({ tabs: [home], active: home.key });
      return;
    }
    if (state.active !== key) {
      set({ ...state, tabs });
      return;
    }
    const neighbour = tabs[Math.min(index, tabs.length - 1)]!.key;
    const active = then !== undefined && tabs.some((tab) => tab.key === then) ? then : neighbour;
    set({ tabs, active });
  };

  return {
    state: () => state,
    subscribe(listener) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    place(from, file) {
      const tab = state.tabs.find((each) => each.key === from);
      if (tab && tab.file === null && tab.documentId === null) {
        update(from, (each) => ({ ...each, file }));
        return { key: from, fresh: false };
      }
      const key = nextKey++;
      set({ tabs: [...state.tabs, { ...emptyTab(key), file, origin: state.active }], active: key });
      return { key, fresh: true };
    },
    activate(key) {
      if (key === state.active || indexOf(key) < 0) return;
      set({ ...state, active: key });
    },
    step(delta) {
      const count = state.tabs.length;
      if (count < 2) return;
      const index = indexOf(state.active);
      set({ ...state, active: state.tabs[(index + delta + count) % count]!.key });
    },
    close: (key) => remove(key),
    documentChanged(key, documentId) {
      update(key, (tab) => (tab.documentId === documentId ? tab : { ...tab, documentId }));
    },
    dirtyChanged(key, dirty) {
      update(key, (tab) => (tab.dirty === dirty ? tab : { ...tab, dirty }));
    },
    fileWritten(key, holders) {
      for (const holder of holders) {
        if (holder !== key) update(holder, (tab) => ({ ...tab, displaced: true, dirty: true }));
        else update(key, (tab) => (tab.displaced ? { ...tab, displaced: false } : tab));
      }
    },
    fileChanged: (key, file) => update(key, (tab) => ({ ...tab, file, displaced: false })),
    abandoned(key) {
      const tab = state.tabs.find((each) => each.key === key);
      if (!tab || tab.documentId !== null) return;
      if (tab.origin !== null) remove(key, tab.origin);
      else update(key, (each) => (each.file === null ? each : { ...each, file: null }));
    },
  };
}
