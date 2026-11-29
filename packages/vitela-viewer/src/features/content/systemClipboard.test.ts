import { afterEach, describe, expect, it, vi } from 'vitest';
import { writeSystemText } from './systemClipboard';

afterEach(() => vi.restoreAllMocks());

describe('writeSystemText', () => {
  it('hands the text to the writer', () => {
    const writer = vi.fn(async () => {});
    writeSystemText('Hello', writer);
    expect(writer).toHaveBeenCalledWith('Hello');
  });

  it('writes nothing for empty text, so the user’s clipboard is left alone', () => {
    const writer = vi.fn(async () => {});
    writeSystemText('', writer);
    expect(writer).not.toHaveBeenCalled();
  });

  it('swallows a refused write (permission denied, page not focused) with a debug line only', async () => {
    const debug = vi.spyOn(console, 'debug').mockImplementation(() => {});
    const writer = vi.fn(() => Promise.reject(new DOMException('Document is not focused.', 'NotAllowedError')));
    expect(() => writeSystemText('Hello', writer)).not.toThrow();
    await vi.waitFor(() => expect(debug).toHaveBeenCalledTimes(1));
  });

  it('swallows a writer that throws at once', () => {
    vi.spyOn(console, 'debug').mockImplementation(() => {});
    expect(() =>
      writeSystemText('Hello', () => {
        throw new TypeError('no clipboard');
      }),
    ).not.toThrow();
  });

  it('does nothing when the browser has no Clipboard API', () => {
    vi.spyOn(console, 'debug').mockImplementation(() => {});
    vi.stubGlobal('navigator', {});
    try {
      expect(() => writeSystemText('Hello')).not.toThrow();
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
