import { describe, expect, it, vi } from 'vitest';
import type { RecentHandle } from './recents';
import { recentsSupported, reopen } from './reopen';

function handle(overrides: Partial<RecentHandle> = {}): RecentHandle {
  return {
    kind: 'file',
    name: 'a.pdf',
    getFile: async () => new File([new Uint8Array(3)], 'a.pdf', { lastModified: 1234 }),
    createWritable: async () => ({ write: async () => {}, close: async () => {} }),
    isSameEntry: async () => false,
    ...overrides,
  };
}

const domError = (name: string) => new DOMException('nope', name);

describe('reopen', () => {
  it('opens a file the page may still write to, with the stamp of the snapshot it read', async () => {
    const requestPermission = vi.fn();
    const result = await reopen(handle({ queryPermission: async () => 'granted', requestPermission }));
    expect(result.kind).toBe('opened');
    if (result.kind !== 'opened') return;
    expect(result.file.name).toBe('a.pdf');
    expect(result.stamp).toEqual({ lastModified: 1234, size: 3 });
    expect(requestPermission).not.toHaveBeenCalled();
  });

  it('asks for read and write access when the browser no longer grants it, and opens once allowed', async () => {
    const requestPermission = vi.fn(async () => 'granted' as const);
    const result = await reopen(handle({ queryPermission: async () => 'prompt', requestPermission }));
    expect(requestPermission).toHaveBeenCalledWith({ mode: 'readwrite' });
    expect(result.kind).toBe('opened');
  });

  it('says access was refused when the user says no', async () => {
    const getFile = vi.fn();
    expect(
      await reopen(handle({ queryPermission: async () => 'prompt', requestPermission: async () => 'denied', getFile })),
    ).toEqual({ kind: 'denied' });
    expect(getFile).not.toHaveBeenCalled();
  });

  it('says access was refused when the browser will not even ask', async () => {
    expect(
      await reopen(handle({ queryPermission: async () => 'prompt', requestPermission: () => Promise.reject(domError('SecurityError')) })),
    ).toEqual({ kind: 'denied' });
  });

  it('says the file is gone when it was moved or deleted', async () => {
    expect(
      await reopen(handle({ queryPermission: async () => 'granted', getFile: () => Promise.reject(domError('NotFoundError')) })),
    ).toEqual({ kind: 'missing' });
  });

  it('says access was refused when reading is not allowed', async () => {
    expect(
      await reopen(handle({ queryPermission: async () => 'granted', getFile: () => Promise.reject(domError('NotAllowedError')) })),
    ).toEqual({ kind: 'denied' });
  });

  it('says why any other read failed', async () => {
    expect(await reopen(handle({ getFile: () => Promise.reject(new Error('disk on fire')) }))).toEqual({
      kind: 'unreadable',
      reason: 'disk on fire',
    });
  });

  it('opens straight away where a handle has no permission API', async () => {
    expect((await reopen(handle())).kind).toBe('opened');
  });
});

describe('recentsSupported', () => {
  it('needs the File System Access picker and IndexedDB, as only Chromium has both', () => {
    expect(recentsSupported({ showOpenFilePicker: () => {}, indexedDB: {} })).toBe(true);
    // Firefox and WebKit: no picker that hands out handles.
    expect(recentsSupported({ indexedDB: {} })).toBe(false);
    expect(recentsSupported({ showOpenFilePicker: () => {} })).toBe(false);
  });
});
