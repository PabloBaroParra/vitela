import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { WorkspaceSnapshot } from '@vitela/viewer';
import { createAutosave, flushWhenHidden, recoveryOffers, type Autosave } from './autosave';
import { memoryRecoveryStorage, type RecoveryMeta, type RecoveryStorage } from './recoveryStore';

const DELAY = 2000;
const bytes = new Uint8Array([37, 80, 68, 70]);
const handle = { kind: 'file', name: 'a.pdf' };
const copy = (overrides: Partial<Extract<WorkspaceSnapshot, { kind: 'document' }>> = {}): WorkspaceSnapshot => ({
  kind: 'document',
  bytes,
  name: 'a.pdf',
  pageCount: 3,
  breaksSignatures: false,
  ...overrides,
});

function setup(storage: RecoveryStorage = memoryRecoveryStorage(), limits = { entries: 8, bytes: 1000 }) {
  const snapshots = new Map<number, WorkspaceSnapshot | (() => Promise<WorkspaceSnapshot>)>();
  const autosave = createAutosave({ storage, session: 'me', delay: DELAY, maxWait: 15000, limits });
  autosave.connect(async (tab) => {
    const snapshot = snapshots.get(tab) ?? { kind: 'clean' };
    return typeof snapshot === 'function' ? snapshot() : snapshot;
  });
  return { storage, autosave, snapshots };
}

const ids = async (storage: RecoveryStorage) => (await storage.list()).map((entry) => entry.id);
const wait = (ms = DELAY) => vi.advanceTimersByTimeAsync(ms);

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date(2026, 11, 7, 10, 0));
});
afterEach(() => vi.useRealTimers());

describe('autosave', () => {
  it('writes the tab’s copy a delay after its edit, with what reopening it needs', async () => {
    const { storage, autosave, snapshots } = setup();
    snapshots.set(1, copy({ fileHandle: handle as never, opened: { lastModified: 5, size: 4 } }));
    autosave.edited(1);
    await wait(DELAY - 1);
    expect(await storage.list()).toEqual([]);
    await wait(1);

    const [entry] = await storage.list();
    expect(entry).toMatchObject<Partial<RecoveryMeta>>({
      owner: 'me',
      name: 'a.pdf',
      pageCount: 3,
      size: 4,
      savedAt: new Date(2026, 11, 7, 10, 0, 2).getTime(),
      fileHandle: handle,
      opened: { lastModified: 5, size: 4 },
      breaksSignatures: false,
    });
    expect(await storage.bytes(entry!.id)).toEqual(bytes);
  });

  it('replaces the same copy on later edits, one copy per tab', async () => {
    const { storage, autosave, snapshots } = setup();
    snapshots.set(1, copy());
    snapshots.set(2, copy({ name: 'b.pdf' }));
    autosave.edited(1);
    autosave.edited(2);
    await wait();
    snapshots.set(1, copy({ bytes: new Uint8Array([1, 2]) }));
    autosave.edited(1);
    await wait();
    const entries = await storage.list();
    expect(entries.map((entry) => entry.name).sort()).toEqual(['a.pdf', 'b.pdf']);
    const a = entries.find((entry) => entry.name === 'a.pdf')!;
    expect(await storage.bytes(a.id)).toEqual(new Uint8Array([1, 2]));
  });

  it('never writes a document holding encrypted content, and drops the copy it had', async () => {
    const { storage, autosave, snapshots } = setup();
    snapshots.set(1, copy());
    autosave.edited(1);
    await wait();
    expect(await ids(storage)).toHaveLength(1);

    // Content pasted from an encrypted PDF since.
    snapshots.set(1, { kind: 'protected' });
    autosave.edited(1);
    await wait();
    expect(await storage.list()).toEqual([]);
  });

  it('drops the copy of a tab with nothing unsaved left, and leaves it alone while busy', async () => {
    const { storage, autosave, snapshots } = setup();
    snapshots.set(1, copy());
    autosave.edited(1);
    await wait();
    snapshots.set(1, { kind: 'busy' });
    autosave.edited(1);
    await wait();
    expect(await ids(storage)).toHaveLength(1);
    snapshots.set(1, { kind: 'clean' });
    autosave.edited(1);
    await wait();
    expect(await storage.list()).toEqual([]);
  });

  it('forgets a tab (saved, discarded, closed): its copy goes, other tabs keep theirs', async () => {
    const { storage, autosave, snapshots } = setup();
    snapshots.set(1, copy());
    snapshots.set(2, copy({ name: 'b.pdf' }));
    autosave.edited(1);
    autosave.edited(2);
    await wait();
    await autosave.forget(1);
    expect((await storage.list()).map((entry) => entry.name)).toEqual(['b.pdf']);
  });

  it('a forget while the copy is being written leaves no copy behind', async () => {
    const { storage, autosave, snapshots } = setup();
    let release: (snapshot: WorkspaceSnapshot) => void = () => {};
    snapshots.set(1, () => new Promise<WorkspaceSnapshot>((resolve) => (release = resolve)));
    autosave.edited(1);
    await wait();
    const forgotten = autosave.forget(1);
    release(copy());
    await forgotten;
    await wait(0);
    expect(await storage.list()).toEqual([]);
  });

  it('a waiting edit is dropped by a forget', async () => {
    const { storage, autosave, snapshots } = setup();
    snapshots.set(1, copy());
    autosave.edited(1);
    await autosave.forget(1);
    await wait();
    expect(await storage.list()).toEqual([]);
  });

  it('flush writes waiting tabs at once (the page is being hidden)', async () => {
    const { storage, autosave, snapshots } = setup();
    snapshots.set(1, copy());
    autosave.edited(1);
    autosave.flush();
    await wait(0);
    expect(await ids(storage)).toHaveLength(1);
  });

  it('keeps the copies within their limits, the newest first', async () => {
    const { storage, autosave, snapshots } = setup(memoryRecoveryStorage(), { entries: 2, bytes: 1000 });
    for (const tab of [1, 2, 3]) {
      snapshots.set(tab, copy({ name: `${tab}.pdf` }));
      autosave.edited(tab);
      await wait();
    }
    expect((await storage.list()).map((entry) => entry.name).sort()).toEqual(['2.pdf', '3.pdf']);
  });

  it('says the storage is full, keeps editing going, and says so no more once a copy fits again', async () => {
    const storage = memoryRecoveryStorage({ quota: 3 });
    const { autosave, snapshots } = setup(storage);
    const statuses: string[] = [];
    autosave.subscribe(() => statuses.push(autosave.status()));
    expect(autosave.status()).toBe('ok');
    snapshots.set(1, copy());
    autosave.edited(1);
    await wait();
    expect(autosave.status()).toBe('full');

    snapshots.set(1, copy({ bytes: new Uint8Array([1]) }));
    autosave.edited(1);
    await wait();
    expect(autosave.status()).toBe('ok');
    expect(statuses).toEqual(['full', 'ok']);
  });

  it('says autosave failed when the storage fails another way', async () => {
    const storage: RecoveryStorage = {
      ...memoryRecoveryStorage(),
      put: async () => {
        throw new DOMException('closed', 'InvalidStateError');
      },
    };
    const { autosave, snapshots } = setup(storage);
    snapshots.set(1, copy());
    autosave.edited(1);
    await wait();
    expect(autosave.status()).toBe('failed');
  });

  it('a snapshot the engine fails to take writes nothing and keeps the status', async () => {
    const { storage, autosave, snapshots } = setup();
    snapshots.set(1, () => Promise.reject(new Error('engine gone')));
    autosave.edited(1);
    await wait();
    expect(await storage.list()).toEqual([]);
    expect(autosave.status()).toBe('ok');
  });

  it('a recovered tab carries on in the copy it came from', async () => {
    const { storage, autosave, snapshots } = setup();
    await storage.put({ id: 'old', owner: 'me', name: 'a.pdf', pageCount: 1, savedAt: 1, size: 1, breaksSignatures: false }, new Uint8Array([1]));
    autosave.adopt(4, 'old');
    snapshots.set(4, copy());
    autosave.edited(4);
    await wait();
    expect(await ids(storage)).toEqual(['old']);
    expect(await storage.bytes('old')).toEqual(bytes);
    await autosave.forget(4);
    expect(await storage.list()).toEqual([]);
  });

  it('writes nothing before a source is connected', async () => {
    const storage = memoryRecoveryStorage();
    const autosave: Autosave = createAutosave({ storage, session: 'me', delay: DELAY, maxWait: 15000 });
    autosave.edited(1);
    await wait();
    expect(await storage.list()).toEqual([]);
  });
});

describe('recovery offers', () => {
  const entry = (id: string, owner: string, savedAt: number): RecoveryMeta => ({
    id,
    owner,
    name: `${id}.pdf`,
    pageCount: 2,
    savedAt,
    size: 1,
    breaksSignatures: false,
  });

  async function stored() {
    const storage = memoryRecoveryStorage();
    await storage.put(entry('crashed', 'dead', 1), new Uint8Array([1]));
    await storage.put(entry('elsewhere', 'alive', 3), new Uint8Array([2]));
    await storage.put(entry('mine', 'me', 4), new Uint8Array([3]));
    await storage.put(entry('closed', 'gone', 2), new Uint8Array([4]));
    let live = new Set(['me', 'alive']);
    const offers = recoveryOffers(storage, { session: 'me', liveSessions: async () => live });
    return { storage, offers, setLive: (next: string[]) => (live = new Set(next)) };
  }

  it("lists the copies of windows that are gone, newest first, never a live window's", async () => {
    const { offers } = await stored();
    expect((await offers.list()).map((offer) => offer.id)).toEqual(['closed', 'crashed']);
  });

  it('claims a copy for this window, with its bytes, so no other window offers it again', async () => {
    const { storage, offers } = await stored();
    const claimed = await offers.claim('crashed');
    expect(claimed?.meta).toMatchObject({ id: 'crashed', owner: 'me', name: 'crashed.pdf' });
    expect(claimed?.bytes).toEqual(new Uint8Array([1]));
    expect((await storage.list()).find((each) => each.id === 'crashed')?.owner).toBe('me');
    expect((await offers.list()).map((offer) => offer.id)).toEqual(['closed']);
  });

  it('claims nothing that another live window took meanwhile, or that is gone', async () => {
    const { storage, offers, setLive } = await stored();
    await storage.setOwner('crashed', 'other');
    setLive(['me', 'alive', 'other']);
    expect(await offers.claim('crashed')).toBeNull();
    expect(await offers.claim('missing')).toBeNull();
  });

  it('discards a copy for good', async () => {
    const { storage, offers } = await stored();
    await offers.discard('closed');
    expect((await storage.list()).map((each) => each.id).sort()).toEqual(['crashed', 'elsewhere', 'mine']);
  });

  it('lists nothing when the storage cannot be read', async () => {
    const offers = recoveryOffers(
      { ...memoryRecoveryStorage(), list: () => Promise.reject(new Error('blocked')) },
      { session: 'me', liveSessions: async () => new Set() },
    );
    expect(await offers.list()).toEqual([]);
  });
});

describe('flushWhenHidden', () => {
  it('flushes when the page is hidden or goes away, and not when it is shown again', () => {
    const target = new EventTarget() as EventTarget & { document: { visibilityState: string } & EventTarget };
    const doc = Object.assign(new EventTarget(), { visibilityState: 'visible' });
    target.document = doc;
    let flushes = 0;
    const stop = flushWhenHidden(target, { flush: () => flushes++ });

    doc.dispatchEvent(new Event('visibilitychange'));
    expect(flushes).toBe(0);
    doc.visibilityState = 'hidden';
    doc.dispatchEvent(new Event('visibilitychange'));
    target.dispatchEvent(new Event('pagehide'));
    expect(flushes).toBe(2);

    stop();
    target.dispatchEvent(new Event('pagehide'));
    expect(flushes).toBe(2);
  });
});
