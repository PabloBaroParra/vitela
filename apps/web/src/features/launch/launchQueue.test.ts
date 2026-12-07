import { describe, expect, it, vi } from 'vitest';
import { launchQueueOf, watchLaunches, type LaunchConsumer, type LaunchFileHandle, type LaunchQueue } from './launchQueue';

/** A launchQueue that hands its consumer whatever the test launches. */
function fakeQueue() {
  let consumer: LaunchConsumer | undefined;
  const queue: LaunchQueue = { setConsumer: vi.fn((next: LaunchConsumer) => void (consumer = next)) };
  return {
    queue,
    launch(files: readonly LaunchFileHandle[]) {
      if (!consumer) throw new Error('no consumer');
      consumer({ files });
    },
  };
}

/** A FileSystemFileHandle as Chromium launches one: a file it can write back to. */
function fileHandle(
  name: string,
  options: { writable?: boolean; type?: string; fails?: boolean; lastModified?: number } = {},
): LaunchFileHandle {
  const { writable = true, type = name.endsWith('.pdf') ? 'application/pdf' : 'text/plain', fails = false, lastModified } = options;
  const handle: LaunchFileHandle = {
    kind: 'file',
    name,
    getFile: async () => {
      if (fails) throw new DOMException('gone', 'NotFoundError');
      return new File([new Uint8Array([37, 80, 68, 70])], name, { type, lastModified });
    },
  };
  return writable ? { ...handle, createWritable: async () => ({ write: async () => {}, close: async () => {} }) } : handle;
}

/** Waits until the launch's handles are read. */
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

describe('launchQueueOf', () => {
  it('finds the launch queue only where the browser has one (Chromium)', () => {
    expect(launchQueueOf({})).toBeUndefined();
    expect(launchQueueOf({ launchQueue: {} })).toBeUndefined();
    const queue: LaunchQueue = { setConsumer: () => {} };
    expect(launchQueueOf({ launchQueue: queue })).toBe(queue);
  });
});

describe('watchLaunches', () => {
  it('takes the launches once, from the start', () => {
    const { queue } = fakeQueue();
    watchLaunches(queue);
    expect(queue.setConsumer).toHaveBeenCalledTimes(1);
  });

  it('has nothing to open when the app was started without a file', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    launch([]);
    await settle();
    expect(launches.pending()).toBeNull();
  });

  it('offers a launched PDF with its handle, as the picker does, and tells the page', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    const listener = vi.fn();
    launches.subscribe(listener);
    const handle = fileHandle('report.pdf');
    launch([handle]);
    await settle();

    const launched = launches.pending();
    expect(launched?.file.name).toBe('report.pdf');
    expect(launched?.handle).toBe(handle);
    expect(listener).toHaveBeenCalledTimes(1);
  });

  // The changed-on-disk check on Save compares against the file as it was
  // read here, not as it is when the engine is ready to open it.
  it('stamps a launched file with the snapshot it read, for the changed-on-disk check', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    launch([fileHandle('report.pdf', { lastModified: 1234 })]);
    await settle();
    expect(launches.pending()?.stamp).toEqual({ lastModified: 1234, size: 4 });
  });

  it('offers a handle it cannot write back to without one: Save then downloads', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    launch([fileHandle('read-only.pdf', { writable: false })]);
    await settle();
    expect(launches.pending()?.file.name).toBe('read-only.pdf');
    expect(launches.pending()?.handle).toBeUndefined();
  });

  it('offers every PDF of several, in order, each with its own handle: one document tab each', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    const second = fileHandle('second.pdf');
    const third = fileHandle('third.pdf');
    launch([fileHandle('notes.txt'), second, third]);
    await settle();
    const first = launches.pending()!;
    expect(first.file.name).toBe('second.pdf');
    expect(first.handle).toBe(second);
    expect(launches.take(first)).toBe(true);
    const next = launches.pending()!;
    expect(next.file.name).toBe('third.pdf');
    expect(next.handle).toBe(third);
    expect(launches.take(next)).toBe(true);
    expect(launches.pending()).toBeNull();
  });

  it('opens the first file when none is a PDF, so the engine says why it cannot', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    launch([fileHandle('notes.txt'), fileHandle('more.txt')]);
    await settle();
    expect(launches.pending()?.file.name).toBe('notes.txt');
  });

  it('skips a launched file it cannot read', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    launch([fileHandle('gone.pdf', { fails: true }), fileHandle('here.pdf')]);
    await settle();
    expect(launches.pending()?.file.name).toBe('here.pdf');
  });

  // Not dropped silently: the page opens it, and the read's error is the
  // open's, so the user sees the usual "Could not open …" message.
  it('offers a launch with nothing readable as an open that fails with the read error', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    launch([fileHandle('gone.pdf', { fails: true }), fileHandle('lost.pdf', { fails: true })]);
    await settle();
    const launched = launches.pending();
    expect(launched?.file.name).toBe('gone.pdf');
    expect(launched?.handle).toBeUndefined();
    await expect(launched?.file.arrayBuffer()).rejects.toThrow('gone');
  });

  it('offers a launched directory as an open that fails, saying it is a folder', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    launch([{ ...fileHandle('folder.pdf'), kind: 'directory' }]);
    await settle();
    const launched = launches.pending();
    expect(launched?.file.name).toBe('folder.pdf');
    expect(launched?.handle).toBeUndefined();
    await expect(launched?.file.arrayBuffer()).rejects.toThrow('it is a folder, not a file');
  });

  it('hands each launched file over once', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    launch([fileHandle('once.pdf')]);
    await settle();
    const launched = launches.pending()!;

    expect(launches.take(launched)).toBe(true);
    expect(launches.pending()).toBeNull();
    // A second effect run (StrictMode) must not open it again.
    expect(launches.take(launched)).toBe(false);
  });

  // T-276: with `focus-existing`, every later launch comes to the window
  // already open, whatever it is doing: none may be lost.
  it('takes launches for as long as the page is open, each one telling the page', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    const listener = vi.fn();
    launches.subscribe(listener);
    launch([fileHandle('first.pdf')]);
    await settle();
    expect(launches.take(launches.pending()!)).toBe(true);
    expect(launches.pending()).toBeNull();

    launch([fileHandle('later.pdf')]);
    await settle();
    expect(launches.pending()?.file.name).toBe('later.pdf');
    expect(queue.setConsumer).toHaveBeenCalledTimes(1);
    expect(listener).toHaveBeenCalledTimes(3);
  });

  it('keeps a later launch behind the files not opened yet, rather than replacing them', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    launch([fileHandle('one.pdf'), fileHandle('two.pdf')]);
    await settle();
    launch([fileHandle('three.pdf')]);
    await settle();
    const names: string[] = [];
    for (let next = launches.pending(); next; next = launches.pending()) {
      names.push(next.file.name);
      launches.take(next);
    }
    expect(names).toEqual(['one.pdf', 'two.pdf', 'three.pdf']);
  });

  it('keeps launches in the order they came, even when an older one is read last', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    let release!: () => void;
    const slow: LaunchFileHandle = {
      ...fileHandle('older.pdf'),
      getFile: () =>
        new Promise((resolve) => (release = () => resolve(new File([], 'older.pdf', { type: 'application/pdf' })))),
    };
    launch([slow]);
    launch([fileHandle('newer.pdf')]);
    await settle();
    // Not offered ahead of the launch before it.
    expect(launches.pending()).toBeNull();
    release();
    await settle();
    expect(launches.pending()?.file.name).toBe('older.pdf');
    launches.take(launches.pending()!);
    expect(launches.pending()?.file.name).toBe('newer.pdf');
  });

  // The same file launched twice is offered twice: the tabs focus the tab
  // that has it (T-274) rather than opening it again.
  it('offers a file launched again, so the page can focus its tab', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    const handle = fileHandle('again.pdf');
    launch([handle]);
    await settle();
    launches.take(launches.pending()!);
    launch([handle]);
    await settle();
    expect(launches.pending()?.handle).toBe(handle);
  });

  it('stops telling a listener that unsubscribed', async () => {
    const { queue, launch } = fakeQueue();
    const launches = watchLaunches(queue);
    const listener = vi.fn();
    launches.subscribe(listener)();
    launch([fileHandle('quiet.pdf')]);
    await settle();
    expect(listener).not.toHaveBeenCalled();
  });
});
