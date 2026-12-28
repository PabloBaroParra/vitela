import { describe, expect, it, vi } from 'vitest';
import { activeTab, anyDirty, createTabs, documentsOpen, showsStrip, viewKey, type TabFile } from './tabs';

const file = (name: string): TabFile => ({ name, size: 10, lastModified: 1 });

/** Tabs with `names` open, each from the one before, the last one active. */
function withOpen(...names: string[]) {
  const tabs = createTabs();
  for (const name of names) {
    const { key } = tabs.place(tabs.state().active, file(name));
    tabs.documentChanged(key, key * 100);
  }
  return tabs;
}

const names = (tabs: ReturnType<typeof createTabs>) => tabs.state().tabs.map((tab) => tab.file?.name ?? null);
const activeName = (tabs: ReturnType<typeof createTabs>) => activeTab(tabs.state()).file?.name ?? null;

describe('document tabs', () => {
  it('starts with one empty tab, the home page, and no strip', () => {
    const tabs = createTabs();
    expect(names(tabs)).toEqual([null]);
    expect(showsStrip(tabs.state())).toBe(false);
    expect(viewKey(tabs.state())).toBeNull();
  });

  it('opens the first file in the home tab itself, which Back then closes; no strip for one tab', () => {
    const tabs = createTabs();
    const home = tabs.state().active;
    const placed = tabs.place(home, file('a.pdf'));
    expect(placed).toEqual({ key: home, fresh: false });
    // Still opening: the home page stays as it is.
    expect(documentsOpen(tabs.state())).toBe(false);
    expect(viewKey(tabs.state())).toBeNull();
    tabs.documentChanged(home, 7);
    expect(documentsOpen(tabs.state())).toBe(true);
    expect(viewKey(tabs.state())).toBe(home);
    // One tab: nothing to switch to, no strip.
    expect(showsStrip(tabs.state())).toBe(false);
  });

  it('opens every later file in a new tab, last in the strip, made active', () => {
    const tabs = withOpen('a.pdf', 'b.pdf');
    const placed = tabs.place(tabs.state().tabs[0]!.key, file('c.pdf'));
    expect(placed.fresh).toBe(true);
    expect(names(tabs)).toEqual(['a.pdf', 'b.pdf', 'c.pdf']);
    expect(tabs.state().active).toBe(placed.key);
    expect(viewKey(tabs.state())).toBe(placed.key);
  });

  it('never reuses a key', () => {
    const tabs = withOpen('a.pdf', 'b.pdf');
    const second = tabs.state().tabs[1]!.key;
    tabs.close(second);
    const { key } = tabs.place(tabs.state().active, file('c.pdf'));
    expect(key).not.toBe(second);
    expect(new Set(tabs.state().tabs.map((tab) => tab.key)).size).toBe(2);
  });

  it('switches, and steps along the strip both ways, wrapping round', () => {
    const tabs = withOpen('a.pdf', 'b.pdf', 'c.pdf');
    const [a, b] = tabs.state().tabs.map((tab) => tab.key);
    tabs.activate(a!);
    expect(activeName(tabs)).toBe('a.pdf');
    tabs.step(1);
    expect(tabs.state().active).toBe(b);
    tabs.step(1);
    tabs.step(1);
    expect(activeName(tabs)).toBe('a.pdf');
    tabs.step(-1);
    expect(activeName(tabs)).toBe('c.pdf');
  });

  it('ignores a key that is not open', () => {
    const tabs = withOpen('a.pdf');
    const before = tabs.state();
    tabs.activate(999);
    tabs.close(999);
    tabs.dirtyChanged(999, true);
    expect(tabs.state()).toBe(before);
  });

  it('closing the active tab hands over to its right neighbour, or its left one when it was last', () => {
    const tabs = withOpen('a.pdf', 'b.pdf', 'c.pdf');
    const [, b, c] = tabs.state().tabs.map((tab) => tab.key);
    tabs.activate(b!);
    tabs.close(b!);
    expect(names(tabs)).toEqual(['a.pdf', 'c.pdf']);
    expect(tabs.state().active).toBe(c);
    tabs.close(c!);
    expect(activeName(tabs)).toBe('a.pdf');
  });

  it('closing a background tab keeps the active one', () => {
    const tabs = withOpen('a.pdf', 'b.pdf');
    const [a, b] = tabs.state().tabs.map((tab) => tab.key);
    tabs.close(a!);
    expect(tabs.state().active).toBe(b);
  });

  it('closing the last tab leaves a fresh home tab and no strip', () => {
    const tabs = withOpen('a.pdf');
    const only = tabs.state().active;
    tabs.close(only);
    expect(names(tabs)).toEqual([null]);
    expect(tabs.state().active).not.toBe(only);
    expect(showsStrip(tabs.state())).toBe(false);
    expect(viewKey(tabs.state())).toBeNull();
  });

  it('keeps each tab its own unsaved flag; any dirty tab makes the whole page dirty', () => {
    const tabs = withOpen('a.pdf', 'b.pdf');
    const [a, b] = tabs.state().tabs.map((tab) => tab.key);
    expect(anyDirty(tabs.state())).toBe(false);
    tabs.dirtyChanged(a!, true);
    // The dirty one is in the background: the page still has unsaved edits.
    expect(tabs.state().active).toBe(b);
    expect(anyDirty(tabs.state())).toBe(true);
    expect(activeTab(tabs.state()).dirty).toBe(false);
    tabs.close(a!);
    expect(anyDirty(tabs.state())).toBe(false);
  });

  it('an open that ends without a document closes the tab made for it, back to the tab it came from', () => {
    const tabs = withOpen('a.pdf', 'b.pdf');
    const [a] = tabs.state().tabs.map((tab) => tab.key);
    tabs.activate(a!);
    const { key } = tabs.place(a!, file('locked.pdf'));
    expect(tabs.state().active).toBe(key);
    tabs.abandoned(key);
    expect(names(tabs)).toEqual(['a.pdf', 'b.pdf']);
    expect(tabs.state().active).toBe(a);
  });

  it('in the home tab, an open that ends without a document leaves the home page as it was', () => {
    const tabs = createTabs();
    const home = tabs.state().active;
    tabs.place(home, file('broken.pdf'));
    tabs.abandoned(home);
    expect(names(tabs)).toEqual([null]);
    expect(tabs.state().active).toBe(home);
    expect(documentsOpen(tabs.state())).toBe(false);
  });

  it('an abandoned open in a tab that already has its document changes nothing', () => {
    const tabs = withOpen('a.pdf');
    const before = tabs.state();
    tabs.abandoned(before.active);
    expect(tabs.state()).toBe(before);
  });

  it('takes the new file of a tab saved as another one', () => {
    const tabs = withOpen('a.pdf', 'b.pdf');
    const [first] = tabs.state().tabs;
    tabs.fileChanged(first!.key, file('c.pdf'));
    expect(names(tabs)).toEqual(['c.pdf', 'b.pdf']);
    expect(activeName(tabs)).toBe('b.pdf');
    expect(tabs.state().tabs[0]!.documentId).toBe(first!.documentId);
  });

  it('knows which of two tabs on one file wrote it last', () => {
    const tabs = withOpen('a.pdf', 'b.pdf');
    const [first, second] = tabs.state().tabs;
    tabs.fileWritten(second!.key, [first!.key, second!.key]);
    expect(tabs.state().tabs.map((tab) => [tab.displaced, tab.dirty])).toEqual([[true, true], [false, false]]);
    // Another file it writes (Save as, before the tab becomes it) does not give it this one back.
    tabs.fileWritten(first!.key, []);
    expect(tabs.state().tabs[0]!.displaced).toBe(true);
    tabs.fileWritten(first!.key, [first!.key, second!.key]);
    expect(tabs.state().tabs.map((tab) => tab.displaced)).toEqual([false, true]);
  });

  it('tells its listeners of every change, and only of changes', () => {
    const tabs = withOpen('a.pdf');
    const listener = vi.fn();
    const stop = tabs.subscribe(listener);
    tabs.dirtyChanged(tabs.state().active, false);
    tabs.activate(tabs.state().active);
    expect(listener).not.toHaveBeenCalled();
    tabs.dirtyChanged(tabs.state().active, true);
    expect(listener).toHaveBeenCalledTimes(1);
    stop();
    tabs.dirtyChanged(tabs.state().active, false);
    expect(listener).toHaveBeenCalledTimes(1);
  });

  it('shows the strip with two tabs even while the second is still opening', () => {
    const tabs = withOpen('a.pdf');
    tabs.place(tabs.state().active, file('b.pdf'));
    expect(showsStrip(tabs.state())).toBe(true);
  });
});
