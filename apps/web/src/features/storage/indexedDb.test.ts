import { IDBFactory } from 'fake-indexeddb';
import { describe, expect, it, vi } from 'vitest';
import { openYielding, request, sharedConnection, type DatabaseSpec } from './indexedDb';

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
