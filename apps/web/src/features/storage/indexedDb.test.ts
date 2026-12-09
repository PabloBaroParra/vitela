import { forceCloseDatabase, IDBFactory } from 'fake-indexeddb';
import { describe, expect, it, vi } from 'vitest';
import { openDatabase, openYielding, request, sharedConnection, STORAGE_TIMED_OUT, withTimeout, type DatabaseSpec } from './indexedDb';

const spec = (version: number): DatabaseSpec => ({
  name: 'test',
  version,
  upgrade: (db) => {
    if (!db.objectStoreNames.contains('things')) db.createObjectStore('things');
  },
  blocked: 'Held open elsewhere.',
});

/** A connection that, like an old tab, never lets go when asked to. */
async function stubborn(factory: IDBFactory, version: number): Promise<IDBDatabase> {
  const db = await request(factory.open('test', version));
  db.onversionchange = () => {};
  return db;
}

describe('openYielding', () => {
  it('refuses an upgrade another connection holds up, and closes the connection that opens after', async () => {
    const factory = new IDBFactory();
    const old = await stubborn(factory, 1);

    const closed = vi.fn();
    const opening = openYielding(factory, spec(2), closed);
    await expect(opening).rejects.toThrow('Held open elsewhere.');

    // The old tab goes: the refused open completes, and must not stay open,
    // so a later upgrade finds no connection of it to ask to close.
    old.close();
    await vi.waitFor(async () => {
      const later = factory.open('test', 3);
      const blocked = vi.fn();
      later.onblocked = blocked;
      (await request(later)).close();
      expect(blocked).not.toHaveBeenCalled();
    });
    expect(closed).not.toHaveBeenCalled();
  });

  it('closes its connection when another wants a newer version, and says so', async () => {
    const factory = new IDBFactory();
    const closed = vi.fn();
    await openYielding(factory, spec(1), closed);

    const newer = factory.open('test', 2);
    const blocked = vi.fn();
    newer.onblocked = blocked;
    (await request(newer)).close();

    expect(blocked).not.toHaveBeenCalled();
    expect(closed).toHaveBeenCalledOnce();
  });
});

/**
 * A factory whose opens answer only when `answer` is called — or never,
 * like WebKit's IndexedDB on a bad day.
 */
function hangingFactory() {
  const pending: { request: Record<string, unknown>; db: { close: ReturnType<typeof vi.fn> } }[] = [];
  const factory = {
    open: () => {
      const opening: Record<string, unknown> = {};
      pending.push({ request: opening, db: { close: vi.fn() } });
      return opening;
    },
  } as unknown as IDBFactory;
  /** Lets the open at `index` succeed late. */
  const answer = (index: number) => {
    const { request: opening, db } = pending[index]!;
    opening.result = db;
    (opening.onsuccess as () => void)();
    return db;
  };
  return { factory, answer };
}

describe('opening with a time limit', () => {
  it('gives up on an open that does not answer, and closes the connection if it answers later', async () => {
    const { factory, answer } = hangingFactory();

    const opening = openDatabase(factory, spec(1), 20);
    await expect(opening).rejects.toThrow(STORAGE_TIMED_OUT);
    expect((await opening.catch((error: unknown) => error)) as DOMException).toMatchObject({ name: 'TimeoutError' });

    expect(answer(0).close).toHaveBeenCalledOnce();
  });

  it('gives up on a yielding open that does not answer, the same way', async () => {
    const { factory, answer } = hangingFactory();

    await expect(openYielding(factory, spec(1), () => {}, 20)).rejects.toThrow(STORAGE_TIMED_OUT);

    expect(answer(0).close).toHaveBeenCalledOnce();
  });

  it('keeps an open that answers in time', async () => {
    const db = await openDatabase(new IDBFactory(), spec(1), 1_000);
    expect(db.objectStoreNames.contains('things')).toBe(true);
    db.close();
  });

  it('rejects slow work, and passes on work done in time', async () => {
    await expect(withTimeout(new Promise<never>(() => {}), 20)).rejects.toThrow(STORAGE_TIMED_OUT);
    await expect(withTimeout(Promise.resolve(7), 1_000)).resolves.toBe(7);
    await expect(withTimeout(Promise.reject(new Error('broken')), 1_000)).rejects.toThrow('broken');
  });
});

describe('a connection the browser closes', () => {
  it('says so when the connection opened yielding', async () => {
    const factory = new IDBFactory();
    const closed = vi.fn();
    const db = await openYielding(factory, spec(1), closed);

    // fake-indexeddb types the connection as its class, not an instance.
    forceCloseDatabase(db as unknown as Parameters<typeof forceCloseDatabase>[0]);

    expect(closed).toHaveBeenCalledOnce();
  });
});

describe('sharedConnection', () => {
  it('opens once, opens again after a failure, and after the connection closed', async () => {
    let attempt = 0;
    let onClosed = () => {};
    const db = {} as IDBDatabase;
    const open = vi.fn((closed: () => void) => {
      onClosed = closed;
      attempt += 1;
      return attempt === 1 ? Promise.reject(new Error('blocked')) : Promise.resolve(db);
    });
    const connection = sharedConnection(open);

    await expect(connection()).rejects.toThrow('blocked');
    expect(await connection()).toBe(db);
    expect(await connection()).toBe(db);
    expect(open).toHaveBeenCalledTimes(2);
    onClosed();
    await connection();
    expect(open).toHaveBeenCalledTimes(3);
  });
});
