import { IDBFactory } from 'fake-indexeddb';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { request } from '../storage/indexedDb';
import { indexedDbTrust, TRUST_DATABASE } from './indexedDbTrust';

const der = (second: number) => new Uint8Array([0x30, second]);

const channels: BroadcastChannel[] = [];
/** A channel per window, closed after each test. */
const channel = () => {
  const opened = new BroadcastChannel(`trust-test-${channels.length}-${Math.random()}`);
  channels.push(opened);
  return opened.name;
};
afterEach(() => {
  for (const opened of channels.splice(0)) opened.close();
});

describe('indexedDbTrust', () => {
  it('keeps each certificate by id, replaces it by id, and removes it', async () => {
    const storage = indexedDbTrust(new IDBFactory(), null);
    await storage.put({ id: 'a', der: der(1) });
    await storage.put({ id: 'b', der: der(2) });
    await storage.put({ id: 'a', der: der(3) });
    expect(await storage.list()).toEqual([
      { id: 'a', der: der(3) },
      { id: 'b', der: der(2) },
    ]);
    await storage.remove('a');
    expect(await storage.list()).toEqual([{ id: 'b', der: der(2) }]);
  });

  it('keeps only the DER of a slice, not the buffer around it', async () => {
    const storage = indexedDbTrust(new IDBFactory(), null);
    const buffer = new Uint8Array([9, 0x30, 4, 9]);
    await storage.put({ id: 'a', der: buffer.subarray(1, 3) });
    expect(await storage.list()).toEqual([{ id: 'a', der: der(4) }]);
  });

  it('tells the other windows of a change once it is announced, and not itself', async () => {
    const factory = new IDBFactory();
    const name = channel();
    const here = indexedDbTrust(factory, name);
    const there = indexedDbTrust(factory, name);
    const heardHere = vi.fn();
    const heardThere = vi.fn();
    here.subscribe!(heardHere);
    const stop = there.subscribe!(heardThere);

    await here.put({ id: 'a', der: der(1) });
    await here.put({ id: 'b', der: der(2) });
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(heardThere).not.toHaveBeenCalled();
    here.announce!();
    await vi.waitFor(() => expect(heardThere).toHaveBeenCalledOnce());
    await here.remove('a');
    here.announce!();
    await vi.waitFor(() => expect(heardThere).toHaveBeenCalledTimes(2));
    stop();
    here.announce!();
    await new Promise((resolve) => setTimeout(resolve, 20));

    expect(heardThere).toHaveBeenCalledTimes(2);
    expect(heardHere).not.toHaveBeenCalled();
  });

  it("lets go of its connection for another tab's upgrade, and opens again on next use", async () => {
    const factory = new IDBFactory();
    const storage = indexedDbTrust(factory, null);
    await storage.put({ id: 'a', der: der(1) });

    const upgrade = factory.open(TRUST_DATABASE, 2);
    const blocked = vi.fn();
    upgrade.onblocked = blocked;
    (await request(upgrade)).close();
    expect(blocked).not.toHaveBeenCalled();

    // The newer tab went away and took its database with it.
    await request(factory.deleteDatabase(TRUST_DATABASE));
    expect(await storage.list()).toEqual([]);
  });

});
