import { describe, expect, it } from 'vitest';
import { createRecents, memoryStorage, RECENT_CAP, type RecentHandle, type RecentStorage } from './recents';

/** A fake FileSystemFileHandle: two are the same entry when they share `path`. */
function handle(name: string, path = name, sameEntry = true): RecentHandle {
  const self: RecentHandle & { path: string } = {
    kind: 'file',
    name,
    path,
    getFile: async () => new File([], name),
    createWritable: async () => ({ write: async () => {}, close: async () => {} }),
    ...(sameEntry ? { isSameEntry: async (other: unknown) => (other as { path?: string }).path === path } : {}),
  };
  return self;
}

const opened = (name: string, h = handle(name), size = 10) => ({ handle: h, name, size, lastModified: 1, pageCount: 2 });

function clock(start = 1000) {
  let now = start;
  return () => now++;
}

describe('recents', () => {
  it('lists the newest first, with what was opened and when', async () => {
    const recents = createRecents(memoryStorage(), clock());
    await recents.loaded;
    await recents.remember(opened('a.pdf'));
    await recents.remember(opened('b.pdf'));
    expect(recents.entries()!.map((entry) => [entry.name, entry.openedAt, entry.pageCount, entry.size])).toEqual([
      ['b.pdf', 1001, 2, 10],
      ['a.pdf', 1000, 2, 10],
    ]);
  });

  it('is null until the stored list has loaded, then the stored list', async () => {
    const storage = memoryStorage();
    const first = createRecents(storage, clock());
    await first.remember(opened('a.pdf'));
    const second = createRecents(storage, clock());
    expect(second.entries()).toBeNull();
    await second.loaded;
    expect(second.entries()!.map((entry) => entry.name)).toEqual(['a.pdf']);
  });

  it('keeps one entry per file: the same entry again moves to the top, with its new stamp and page count', async () => {
    const recents = createRecents(memoryStorage(), clock());
    await recents.remember(opened('a.pdf', handle('a.pdf', '/docs/a.pdf')));
    await recents.remember(opened('b.pdf'));
    await recents.remember({ ...opened('a.pdf', handle('a.pdf', '/docs/a.pdf'), 99), pageCount: 7 });
    expect(recents.entries()!.map((entry) => [entry.name, entry.size, entry.pageCount])).toEqual([
      ['a.pdf', 99, 7],
      ['b.pdf', 10, 2],
    ]);
  });

  it('keeps two files of the same name and size apart when their handles say they differ', async () => {
    const recents = createRecents(memoryStorage(), clock());
    await recents.remember(opened('a.pdf', handle('a.pdf', '/one/a.pdf')));
    await recents.remember(opened('a.pdf', handle('a.pdf', '/two/a.pdf')));
    expect(recents.entries()).toHaveLength(2);
  });

  it('tells files apart by name and size where a handle cannot compare itself', async () => {
    const recents = createRecents(memoryStorage(), clock());
    await recents.remember(opened('a.pdf', handle('a.pdf', '/one/a.pdf', false)));
    await recents.remember(opened('a.pdf', handle('a.pdf', '/two/a.pdf', false)));
    await recents.remember(opened('a.pdf', handle('a.pdf', '/three/a.pdf', false), 11));
    expect(recents.entries()!.map((entry) => entry.size)).toEqual([11, 10]);
  });

  it(`keeps the ${RECENT_CAP} newest`, async () => {
    const recents = createRecents(memoryStorage(), clock());
    for (let i = 0; i < RECENT_CAP + 3; i++) await recents.remember(opened(`${i}.pdf`));
    const names = recents.entries()!.map((entry) => entry.name);
    expect(names).toHaveLength(RECENT_CAP);
    expect(names[0]).toBe(`${RECENT_CAP + 2}.pdf`);
    expect(names.at(-1)).toBe('3.pdf');
  });

  it('removes one entry from the list only, and clears the list', async () => {
    const storage = memoryStorage();
    const recents = createRecents(storage, clock());
    await recents.remember(opened('a.pdf'));
    await recents.remember(opened('b.pdf'));
    await recents.forget(recents.entries()!.find((entry) => entry.name === 'a.pdf')!.id);
    expect(recents.entries()!.map((entry) => entry.name)).toEqual(['b.pdf']);
    expect((await storage.load()).map((entry) => entry.name)).toEqual(['b.pdf']);
    await recents.clear();
    expect(recents.entries()).toEqual([]);
    expect(await storage.load()).toEqual([]);
  });

  it('tells its subscribers of every change', async () => {
    const recents = createRecents(memoryStorage(), clock());
    let calls = 0;
    const unsubscribe = recents.subscribe(() => calls++);
    await recents.loaded;
    await recents.remember(opened('a.pdf'));
    unsubscribe();
    await recents.clear();
    expect(calls).toBe(2);
  });

  it('runs changes one after another, so none is lost', async () => {
    const recents = createRecents(memoryStorage(), clock());
    await Promise.all([recents.remember(opened('a.pdf')), recents.remember(opened('b.pdf')), recents.remember(opened('c.pdf'))]);
    expect(recents.entries()!.map((entry) => entry.name)).toEqual(['c.pdf', 'b.pdf', 'a.pdf']);
  });

  it('starts from what another window stored meanwhile', async () => {
    const storage = memoryStorage();
    const one = createRecents(storage, clock(1000));
    const two = createRecents(storage, clock(2000));
    await Promise.all([one.loaded, two.loaded]);
    await one.remember(opened('a.pdf'));
    await two.remember(opened('b.pdf'));
    expect(two.entries()!.map((entry) => entry.name)).toEqual(['b.pdf', 'a.pdf']);
  });

  it('lists nothing, and keeps working in memory, when the storage fails', async () => {
    const broken: RecentStorage = {
      load: () => Promise.reject(new Error('blocked')),
      save: () => Promise.reject(new Error('blocked')),
    };
    const recents = createRecents(broken, clock());
    await recents.loaded;
    expect(recents.entries()).toEqual([]);
    await recents.remember(opened('a.pdf'));
    expect(recents.entries()!.map((entry) => entry.name)).toEqual(['a.pdf']);
  });
});
