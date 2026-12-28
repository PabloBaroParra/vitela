import { describe, expect, it } from 'vitest';
import { fileOf, findOpen, sameFile } from './fileIdentity';

/** A stand-in for a `FileSystemFileHandle`: entries are the same when they share a path. */
const handle = (path: string, withCheck = true) =>
  withCheck
    ? { path, isSameEntry: async (other: { path?: string }) => other.path === path }
    : { path };

describe('the file a tab holds', () => {
  it('is named, sized and stamped from a File', () => {
    const file = new File([new Uint8Array(3)], 'a.pdf', { lastModified: 42 });
    expect(fileOf(file)).toEqual({ name: 'a.pdf', size: 3, lastModified: 42, handle: undefined });
    const fromHandle = handle('/a.pdf');
    expect(fileOf(file, fromHandle).handle).toBe(fromHandle);
  });

  it('is only named for a source that is not a File (bytes a host handed over)', () => {
    expect(fileOf({ name: 'b.pdf', arrayBuffer: async () => new ArrayBuffer(0) })).toEqual({ name: 'b.pdf' });
  });
});

describe('the same file', () => {
  it('is the same entry on disk, where the browser hands out handles', async () => {
    const a = { name: 'a.pdf', size: 1, lastModified: 1, handle: handle('/docs/a.pdf') };
    const renamedCopy = { name: 'a.pdf', size: 1, lastModified: 1, handle: handle('/other/a.pdf') };
    const again = { name: 'a.pdf', size: 2, lastModified: 9, handle: handle('/docs/a.pdf') };
    // Same name, size and time, but another file on disk: not the same.
    expect(await sameFile(a, renamedCopy)).toBe(false);
    // Saved over since (new size and time): still the same file.
    expect(await sameFile(a, again)).toBe(true);
  });

  it('is the same name, size and modified time without handles', async () => {
    const a = { name: 'a.pdf', size: 1, lastModified: 1 };
    expect(await sameFile(a, { name: 'a.pdf', size: 1, lastModified: 1 })).toBe(true);
    expect(await sameFile(a, { name: 'a.pdf', size: 2, lastModified: 1 })).toBe(false);
    expect(await sameFile(a, { name: 'a.pdf', size: 1, lastModified: 2 })).toBe(false);
    expect(await sameFile(a, { name: 'b.pdf', size: 1, lastModified: 1 })).toBe(false);
    // With a handle on one side only, or one without isSameEntry, the stamp decides.
    expect(await sameFile({ ...a, handle: handle('/a.pdf') }, a)).toBe(true);
    expect(await sameFile({ ...a, handle: handle('/a.pdf', false) }, { ...a, handle: handle('/b.pdf', false) })).toBe(true);
  });

  it('is never a source known by name alone', async () => {
    expect(await sameFile({ name: 'a.pdf' }, { name: 'a.pdf' })).toBe(false);
  });

  it('falls back to the stamp when the browser cannot compare the handles', async () => {
    const broken = { path: '/a.pdf', isSameEntry: async () => Promise.reject(new Error('gone')) };
    const a = { name: 'a.pdf', size: 1, lastModified: 1, handle: broken };
    expect(await sameFile(a, { name: 'a.pdf', size: 1, lastModified: 1, handle: handle('/a.pdf') })).toBe(true);
  });

  it('finds the tab that holds a file, if any', async () => {
    const tabs = [
      { key: 1, file: null },
      { key: 2, file: { name: 'a.pdf', size: 1, lastModified: 1 } },
      { key: 3, file: { name: 'b.pdf', size: 1, lastModified: 1 } },
    ];
    expect(await findOpen(tabs, { name: 'b.pdf', size: 1, lastModified: 1 })).toBe(3);
    // Of two tabs on one file, the one that wrote it last; the other while it is the only one.
    const again = { ...tabs[2]!, key: 4 };
    expect(await findOpen([{ ...tabs[2]!, displaced: true }, again], tabs[2]!.file!)).toBe(4);
    expect(await findOpen([{ ...tabs[2]!, displaced: true }], tabs[2]!.file!)).toBe(3);
    expect(await findOpen(tabs, { name: 'c.pdf', size: 1, lastModified: 1 })).toBeNull();
  });
});
