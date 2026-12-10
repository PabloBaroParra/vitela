import { describe, expect, it, vi } from 'vitest';
import { DOCUMENT_HASH, NO_HISTORY, documentHistory, isDocumentState, type HistoryWindow } from './documentHistory';

interface Entry {
  state: unknown;
  url: string;
}

/**
 * A browser tab's session history, as far as the controller uses it. The
 * user's Back and Forward fire `popstate` at once; the page's own
 * `history.back()` fires it later (`settle`), as a browser's does.
 */
function fakeWindow(url = 'https://vitela.test/') {
  const entries: Entry[] = [{ state: null, url }];
  let index = 0;
  const listeners = new Set<(event: PopStateEvent) => void>();
  const queued: (() => void)[] = [];
  const current = () => entries[index]!;
  const resolve = (next: string) => new URL(next, current().url).href;
  const fire = () => {
    for (const listener of [...listeners]) listener({ state: current().state } as PopStateEvent);
  };
  const go = (delta: number) => {
    const target = index + delta;
    if (target < 0 || target >= entries.length) return;
    index = target;
    fire();
  };
  const win: HistoryWindow = {
    history: {
      get state() {
        return current().state;
      },
      pushState(state: unknown, _title: string, next?: string | URL | null) {
        entries.splice(index + 1);
        entries.push({ state: structuredClone(state), url: next == null ? current().url : resolve(String(next)) });
        index = entries.length - 1;
      },
      replaceState(state: unknown, _title: string, next?: string | URL | null) {
        entries[index] = { state: structuredClone(state), url: next == null ? current().url : resolve(String(next)) };
      },
      back() {
        queued.push(() => go(-1));
      },
    },
    get location() {
      const { pathname, search, hash } = new URL(current().url);
      return { pathname, search, hash };
    },
    addEventListener: (_type: 'popstate', listener: (event: PopStateEvent) => void) => void listeners.add(listener),
    removeEventListener: (_type: 'popstate', listener: (event: PopStateEvent) => void) => void listeners.delete(listener),
  };
  return {
    win,
    /** The user's Back button. */
    userBack: () => go(-1),
    /** The user's Forward button. */
    userForward: () => go(1),
    /** Runs the traversals the page asked for. */
    settle: () => {
      while (queued.length > 0) queued.shift()!();
    },
    get url() {
      return current().url;
    },
    get state() {
      return current().state;
    },
    get length() {
      return entries.length;
    },
    get index() {
      return index;
    },
    get canGoForward() {
      return index < entries.length - 1;
    },
  };
}

function setUp(url?: string) {
  const tab = fakeWindow(url);
  const history = documentHistory(tab.win, () => 'load-1');
  const close = vi.fn(() => history.documentChanged(null));
  history.connect(close);
  return { tab, history, close };
}

describe('documentHistory', () => {
  it('gives an opened document its own history entry, on the same page with a #document hash', () => {
    const { tab, history } = setUp('https://vitela.test/edit?x=1');

    history.documentChanged(7);

    expect(tab.length).toBe(2);
    expect(tab.url).toBe(`https://vitela.test/edit?x=1${DOCUMENT_HASH}`);
    expect(tab.state).toEqual({ vitela: 'document', id: 7, load: 'load-1' });
    expect(isDocumentState(tab.state)).toBe(true);
  });

  it('replaces the entry when another document replaces the open one: Back still goes to the page', () => {
    const { tab, history } = setUp();
    history.documentChanged(1);

    history.documentChanged(2);

    expect(tab.length).toBe(2);
    expect(tab.state).toEqual({ vitela: 'document', id: 2, load: 'load-1' });
  });

  it('closes a clean document on Back and leaves the page where the document was opened from', () => {
    const { tab, history, close } = setUp('https://vitela.test/organize');
    history.documentChanged(1);

    tab.userBack();

    expect(close).toHaveBeenCalledTimes(1);
    expect(tab.url).toBe('https://vitela.test/organize');
    expect(history.confirming()).toBe(false);
  });

  it('keeps a document with unsaved edits open on Back, back on its entry, and asks', () => {
    const { tab, history, close } = setUp();
    const notified = vi.fn();
    history.subscribe(notified);
    history.documentChanged(1);
    history.dirtyChanged(true);

    tab.userBack();

    expect(close).not.toHaveBeenCalled();
    expect(history.confirming()).toBe(true);
    expect(notified).toHaveBeenCalled();
    expect(tab.url).toBe(`https://vitela.test/${DOCUMENT_HASH}`);
    expect(tab.state).toEqual({ vitela: 'document', id: 1, load: 'load-1' });
    // The re-pushed entry is the last: there is no Forward into a copy of it.
    expect(tab.canGoForward).toBe(false);
  });

  it('keeps editing: the dialog goes, the document and its entry stay', () => {
    const { tab, history, close } = setUp();
    history.documentChanged(1);
    history.dirtyChanged(true);
    tab.userBack();

    history.keep();
    tab.settle();

    expect(history.confirming()).toBe(false);
    expect(close).not.toHaveBeenCalled();
    expect(tab.url).toBe(`https://vitela.test/${DOCUMENT_HASH}`);
  });

  it('asks once while the question is open, however often Back is pressed', () => {
    const { tab, history } = setUp();
    history.documentChanged(1);
    history.dirtyChanged(true);
    tab.userBack();
    tab.userBack();

    expect(history.confirming()).toBe(true);
    expect(tab.state).toEqual({ vitela: 'document', id: 1, load: 'load-1' });
    expect(tab.length).toBe(2);
  });

  it('discards: closes the document and goes back to the page it was opened from', () => {
    const { tab, history, close } = setUp();
    history.documentChanged(1);
    history.dirtyChanged(true);
    tab.userBack();

    history.discard();
    history.dirtyChanged(false);
    tab.settle();

    expect(close).toHaveBeenCalledTimes(1);
    expect(history.confirming()).toBe(false);
    expect(tab.url).toBe('https://vitela.test/');
    expect(tab.index).toBe(0);
  });

  it('does not bring a closed document back on Forward', () => {
    const { tab, history, close } = setUp();
    history.documentChanged(1);
    tab.userBack();
    expect(close).toHaveBeenCalledTimes(1);

    tab.userForward();
    tab.settle();

    expect(close).toHaveBeenCalledTimes(1);
    expect(tab.url).toBe('https://vitela.test/');
    expect(history.confirming()).toBe(false);
  });

  it('opens the next document on a fresh entry once one was closed', () => {
    const { tab, history } = setUp();
    history.documentChanged(1);
    tab.userBack();

    history.documentChanged(2);

    expect(tab.length).toBe(2);
    expect(tab.index).toBe(1);
    expect(tab.state).toEqual({ vitela: 'document', id: 2, load: 'load-1' });
  });

  it('falls back to the page on a reload of a document URL: the document itself is not kept', () => {
    const tab = fakeWindow(`https://vitela.test/edit${DOCUMENT_HASH}`);
    tab.win.history.replaceState({ vitela: 'document', id: 3, load: 'earlier' }, '');

    documentHistory(tab.win, () => 'load-2');

    expect(tab.url).toBe('https://vitela.test/edit');
    expect(tab.state).toBeNull();
    expect(tab.length).toBe(1);
  });

  it('leaves entries that are not its own alone at load', () => {
    const tab = fakeWindow('https://vitela.test/#install');
    tab.win.history.replaceState({ other: true }, '');

    documentHistory(tab.win, () => 'load-1');

    expect(tab.url).toBe('https://vitela.test/#install');
    expect(tab.state).toEqual({ other: true });
  });

  it('steps back off a document entry an earlier load of the page left ahead', () => {
    const tab = fakeWindow();
    // An earlier load pushed it, then the user went Back and reloaded.
    tab.win.history.pushState({ vitela: 'document', id: 1, load: 'load-1' }, '', DOCUMENT_HASH);
    tab.userBack();
    const history = documentHistory(tab.win, () => 'load-2');
    const close = vi.fn(() => history.documentChanged(null));
    history.connect(close);

    tab.userForward();
    tab.settle();

    expect(close).not.toHaveBeenCalled();
    expect(tab.url).toBe('https://vitela.test/');
  });

  describe('leave (the in-app way home)', () => {
    it('goes back through the history like Back, then runs what follows', () => {
      const { tab, history, close } = setUp('https://vitela.test/split');
      const then = vi.fn();
      history.documentChanged(1);

      expect(history.leave(then)).toBe(true);
      expect(close).toHaveBeenCalledTimes(1);
      expect(then).not.toHaveBeenCalled();
      tab.settle();

      expect(tab.url).toBe('https://vitela.test/split');
      expect(then).toHaveBeenCalledTimes(1);
    });

    it('asks first when the document has unsaved edits, and stays on Keep editing', () => {
      const { tab, history, close } = setUp();
      const then = vi.fn();
      history.documentChanged(1);
      history.dirtyChanged(true);

      expect(history.leave(then)).toBe(true);
      expect(history.confirming()).toBe(true);
      history.keep();
      tab.settle();

      expect(close).not.toHaveBeenCalled();
      expect(then).not.toHaveBeenCalled();
      expect(tab.state).toEqual({ vitela: 'document', id: 1, load: 'load-1' });
    });

    it('on Discard, runs what follows only once the document is clean, so no unload warning fires', () => {
      const { tab, history } = setUp();
      const then = vi.fn();
      history.documentChanged(1);
      history.dirtyChanged(true);
      history.leave(then);

      history.discard();
      tab.settle();
      expect(then).not.toHaveBeenCalled();
      history.dirtyChanged(false);

      expect(then).toHaveBeenCalledTimes(1);
      expect(tab.url).toBe('https://vitela.test/');
    });

    it('does nothing and says so when no document is open', () => {
      const { tab, history } = setUp();
      const then = vi.fn();

      expect(history.leave(then)).toBe(false);
      expect(then).not.toHaveBeenCalled();
      expect(tab.length).toBe(1);
    });
  });

  describe('with document tabs (T-274)', () => {
    /** Tabs `ids`, the last one active: `close` closes the active one and names the next, as the app's tabs do. */
    function withTabs(...ids: number[]) {
      const tab = fakeWindow();
      const history = documentHistory(tab.win, () => 'load-1');
      const open = [...ids];
      const close = vi.fn(() => {
        open.pop();
        return open.at(-1) ?? null;
      });
      history.connect(close);
      for (const id of ids) history.documentChanged(id);
      return { tab, history, close };
    }

    it('keeps one entry for every tab: switching tabs replaces it', () => {
      const { tab, history } = withTabs(1, 2);
      history.documentChanged(1);
      expect(tab.length).toBe(2);
      expect(tab.state).toEqual({ vitela: 'document', id: 1, load: 'load-1' });
    });

    it('Back closes the active tab and stays on a document entry while others are open; the last one goes home', () => {
      const { tab, history, close } = withTabs(1, 2);

      tab.userBack();
      expect(close).toHaveBeenCalledTimes(1);
      expect(tab.url).toBe(`https://vitela.test/${DOCUMENT_HASH}`);
      expect(tab.state).toEqual({ vitela: 'document', id: 1, load: 'load-1' });
      // The app reports the tab now active: still the one entry.
      history.documentChanged(1);
      expect(tab.length).toBe(2);

      tab.userBack();
      tab.settle();
      expect(close).toHaveBeenCalledTimes(2);
      expect(tab.url).toBe('https://vitela.test/');
      // Never further back than the page: Vitela is still there.
      expect(tab.index).toBe(0);
    });

    it('Back on a tab with unsaved edits asks; Discard closes only that tab and stays on the document entry', () => {
      const { tab, history, close } = withTabs(1, 2);
      history.dirtyChanged(true);

      tab.userBack();
      expect(history.confirming()).toBe(true);
      expect(close).not.toHaveBeenCalled();

      history.discard();
      tab.settle();
      history.dirtyChanged(false);
      expect(close).toHaveBeenCalledTimes(1);
      expect(tab.url).toBe(`https://vitela.test/${DOCUMENT_HASH}`);
      expect(tab.state).toEqual({ vitela: 'document', id: 1, load: 'load-1' });

      // Back again closes the one left, and goes home.
      tab.userBack();
      tab.settle();
      expect(close).toHaveBeenCalledTimes(2);
      expect(tab.url).toBe('https://vitela.test/');
    });

    it("the header's way home closes the active tab only, and does not leave while others are open", () => {
      const { tab, history, close } = withTabs(1, 2);
      const then = vi.fn();

      expect(history.leave(then)).toBe(true);
      tab.settle();
      expect(close).toHaveBeenCalledTimes(1);
      expect(then).not.toHaveBeenCalled();
      expect(tab.state).toEqual({ vitela: 'document', id: 1, load: 'load-1' });
    });

    it('Back after a tab switch steps back a mode: the modes belong to the workspace, not to one tab', () => {
      const { tab, history, close } = withTabs(1, 2);
      history.documentChanged(1);
      history.navigate('/edit');
      history.documentChanged(2);

      tab.userBack();

      expect(close).not.toHaveBeenCalled();
      expect(history.confirming()).toBe(false);
      expect(history.path()).toBe('/');
      expect(tab.url).toBe(`https://vitela.test/${DOCUMENT_HASH}`);
      // The entry names the tab on screen.
      expect(tab.state).toEqual({ vitela: 'document', id: 2, load: 'load-1' });
    });

    it('Back after a tab switch steps back a mode without asking, even with unsaved edits', () => {
      const { tab, history, close } = withTabs(1, 2);
      history.documentChanged(1);
      history.navigate('/edit');
      history.documentChanged(2);
      history.dirtyChanged(true);

      tab.userBack();

      expect(close).not.toHaveBeenCalled();
      expect(history.confirming()).toBe(false);
      expect(history.path()).toBe('/');
    });

    it('Back past the first entry after a tab switch still closes the active tab, then goes home', () => {
      const { tab, history, close } = withTabs(1, 2);
      history.documentChanged(1);
      history.navigate('/edit');
      history.documentChanged(2);
      tab.userBack();

      tab.userBack();
      expect(close).toHaveBeenCalledTimes(1);
      expect(tab.state).toEqual({ vitela: 'document', id: 1, load: 'load-1' });

      tab.userBack();
      tab.settle();
      expect(close).toHaveBeenCalledTimes(2);
      expect(tab.url).toBe('https://vitela.test/');
      expect(tab.index).toBe(0);
    });
  });

  describe('modes', () => {
    /** The app's landing mode for a document opened on the home page. */
    function withModes(url = 'https://vitela.test/') {
      const tab = fakeWindow(url);
      const history = documentHistory(tab.win, () => 'load-1', { documentPath: (path) => (path === '/' ? '/annotate' : path) });
      const close = vi.fn(() => history.documentChanged(null));
      history.connect(close);
      const moved = vi.fn();
      history.subscribePath(moved);
      return { tab, history, close, moved };
    }

    it('goes to a mode as a new entry with no document open, and follows Back', () => {
      const { tab, history, moved } = withModes();
      expect(history.path()).toBe('/');
      history.navigate('/sign');
      expect(tab.url).toBe('https://vitela.test/sign');
      expect(tab.state).toBeNull();
      expect(history.path()).toBe('/sign');
      expect(moved).toHaveBeenCalledTimes(1);
      // The same mode again is no new entry.
      history.navigate('/sign');
      expect(tab.length).toBe(2);
      tab.userBack();
      expect(history.path()).toBe('/');
      expect(moved).toHaveBeenCalledTimes(2);
    });

    it("lands a document opened on the home page on the landing mode's entry; Back is home", () => {
      const { tab, history, close } = withModes();
      history.documentChanged(1);
      expect(tab.url).toBe(`https://vitela.test/annotate${DOCUMENT_HASH}`);
      expect(history.path()).toBe('/annotate');
      tab.userBack();
      expect(close).toHaveBeenCalledTimes(1);
      expect(history.path()).toBe('/');
    });

    it("steps back through a document's modes before closing it", () => {
      const { tab, history, close } = withModes();
      history.documentChanged(1);
      history.navigate('/sign');
      history.navigate('/protect');
      expect(tab.url).toBe(`https://vitela.test/protect${DOCUMENT_HASH}`);
      expect(tab.state).toEqual({ vitela: 'document', id: 1, load: 'load-1' });
      tab.userBack();
      expect(history.path()).toBe('/sign');
      tab.userBack();
      expect(history.path()).toBe('/annotate');
      expect(close).not.toHaveBeenCalled();
      tab.userBack();
      expect(close).toHaveBeenCalledTimes(1);
      expect(history.path()).toBe('/');
    });

    it('asks on Back off the first entry with unsaved edits, staying on the mode it was in', () => {
      const { tab, history, close } = withModes();
      history.documentChanged(1);
      history.navigate('/sign');
      history.dirtyChanged(true);
      tab.userBack();
      tab.userBack();
      expect(history.confirming()).toBe(true);
      expect(close).not.toHaveBeenCalled();
      expect(tab.url).toBe(`https://vitela.test/annotate${DOCUMENT_HASH}`);
      expect(history.path()).toBe('/annotate');
    });

    it('walks back off every mode entry when the document closes', () => {
      const { tab, history } = withModes();
      history.documentChanged(1);
      history.navigate('/sign');
      history.navigate('/edit');
      history.documentChanged(null);
      tab.settle();
      expect(tab.url).toBe('https://vitela.test/');
      expect(history.path()).toBe('/');
    });

    it('keeps the document open on the home page, and a document opened there leaves it', () => {
      const { tab, history, close } = withModes();
      history.documentChanged(1);
      history.navigate('/');
      expect(tab.url).toBe(`https://vitela.test/${DOCUMENT_HASH}`);
      expect(close).not.toHaveBeenCalled();
      history.documentChanged(2);
      expect(history.path()).toBe('/annotate');
      expect(tab.state).toEqual({ vitela: 'document', id: 2, load: 'load-1' });
    });

    it('leaves the path alone where history is not kept', () => {
      expect(NO_HISTORY.path()).toBeNull();
    });
  });

  it('stops listening once disposed', () => {
    const { tab, history, close } = setUp();
    history.documentChanged(1);
    history.dispose();

    tab.userBack();

    expect(close).not.toHaveBeenCalled();
  });
});
