import { describe, expect, it, vi } from 'vitest';
import type { WritableFileHandle } from './fileHandle';
import { pickSaveFile } from './savePicker';

const handle = (over: Partial<WritableFileHandle> = {}): WritableFileHandle => ({
  name: 'new.pdf',
  createWritable: async () => ({ write: async () => {}, close: async () => {} }),
  ...over,
});

describe('pickSaveFile', () => {
  it("suggests the name, beside the opened file, and hands back the user's choice", async () => {
    const chosen = handle();
    const showSaveFilePicker = vi.fn(async (_options: unknown) => chosen);
    const near = handle({ name: 'a.pdf' });
    expect(await pickSaveFile('a.pdf', near, { showSaveFilePicker })).toBe(chosen);
    expect(showSaveFilePicker.mock.calls[0]![0]).toMatchObject({ suggestedName: 'a.pdf', startIn: near });
  });

  it('tells a dismissed picker from one the browser does not have or will not show', async () => {
    const failing = (name: string) => ({ showSaveFilePicker: async () => Promise.reject(new DOMException('no', name)) });
    expect(await pickSaveFile('a.pdf', undefined, failing('AbortError'))).toBe('cancelled');
    expect(await pickSaveFile('a.pdf', undefined, failing('SecurityError'))).toBe('unavailable');
    expect(await pickSaveFile('a.pdf', undefined, {})).toBe('unavailable');
  });

  it('asks for a fresh click when the last one has gone stale, before the picker or because it refused', async () => {
    const showSaveFilePicker = vi.fn(async () => handle());
    const stale = { showSaveFilePicker, navigator: { userActivation: { isActive: false } } };
    expect(await pickSaveFile('a.pdf', undefined, stale)).toBe('needsGesture');
    expect(showSaveFilePicker).not.toHaveBeenCalled();
    const refusing = {
      showSaveFilePicker: async () => Promise.reject(new DOMException('Must be handling a user gesture to show a file picker.', 'SecurityError')),
      navigator: {},
    };
    expect(await pickSaveFile('a.pdf', undefined, refusing)).toBe('needsGesture');
  });
});
