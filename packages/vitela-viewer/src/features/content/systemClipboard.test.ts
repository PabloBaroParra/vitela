import { afterEach, describe, expect, it, vi } from 'vitest';
import { beginSystemText, writeSystemText } from './systemClipboard';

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

/** A Clipboard API with promise-valued `ClipboardItem`s: what each write was handed, and what it read. */
function promiseClipboard() {
  const items: Record<string, Promise<Blob>>[] = [];
  class FakeItem {
    constructor(readonly entries: Record<string, Promise<Blob>>) {
      items.push(entries);
    }
  }
  const writes: Promise<string>[] = [];
  const clipboard = {
    write: vi.fn(async (data: ClipboardItem[]) => {
      const read = (data[0] as unknown as FakeItem).entries['text/plain']!.then((blob) => blob.text());
      writes.push(read);
      await read;
    }),
    writeText: vi.fn(async () => {}),
  };
  return { clipboard, Item: FakeItem as unknown as typeof ClipboardItem, items, writes };
}

describe('beginSystemText', () => {
  it('starts the write at once, before the text is known, and writes the text it is given', async () => {
    const { clipboard, Item, writes } = promiseClipboard();
    const write = beginSystemText(clipboard, Item);
    expect(clipboard.write).toHaveBeenCalledTimes(1);
    write.resolve('Hello');
    await expect(writes[0]).resolves.toBe('Hello');
    expect(clipboard.writeText).not.toHaveBeenCalled();
  });

  it('hands the write a text/plain item', () => {
    const { clipboard, Item, items } = promiseClipboard();
    beginSystemText(clipboard, Item).resolve('Hello');
    expect(Object.keys(items[0]!)).toEqual(['text/plain']);
  });

  it('fails the write when the copy is refused, so the clipboard is left as it was', async () => {
    const debug = vi.spyOn(console, 'debug').mockImplementation(() => {});
    const { clipboard, Item, writes } = promiseClipboard();
    beginSystemText(clipboard, Item).reject(new Error('this document does not permit copying its text'));
    await expect(writes[0]).rejects.toThrow('does not permit copying');
    await vi.waitFor(() => expect(debug).toHaveBeenCalled());
  });

  it('fails the write when the copy holds no text', async () => {
    vi.spyOn(console, 'debug').mockImplementation(() => {});
    const { clipboard, Item, writes } = promiseClipboard();
    beginSystemText(clipboard, Item).resolve('');
    await expect(writes[0]).rejects.toThrow();
  });

  it('keeps the first answer: a later reject or resolve changes nothing', async () => {
    const { clipboard, Item, writes } = promiseClipboard();
    const write = beginSystemText(clipboard, Item);
    write.resolve('Hello');
    write.reject(new Error('late'));
    write.resolve('Other');
    await expect(writes[0]).resolves.toBe('Hello');
  });

  it('tells whether the text got there, with and without ClipboardItem', async () => {
    vi.spyOn(console, 'debug').mockImplementation(() => {});
    const { clipboard, Item } = promiseClipboard();
    for (const item of [Item, undefined]) {
      const [given, refused] = [beginSystemText(clipboard, item), beginSystemText(clipboard, item)];
      given.resolve('Hello');
      refused.reject(new Error('refused'));
      expect([await given.written, await refused.written]).toEqual([true, false]);
    }
  });

  it('swallows a write the browser refuses at once (no user gesture) with a debug line only', async () => {
    const debug = vi.spyOn(console, 'debug').mockImplementation(() => {});
    const { Item } = promiseClipboard();
    const clipboard = { write: () => Promise.reject(new DOMException('Not allowed.', 'NotAllowedError')) };
    const write = beginSystemText(clipboard, Item);
    expect(() => write.resolve('Hello')).not.toThrow();
    await vi.waitFor(() => expect(debug).toHaveBeenCalledTimes(1));
  });

  it('swallows a write that throws at once', () => {
    vi.spyOn(console, 'debug').mockImplementation(() => {});
    const { Item } = promiseClipboard();
    const clipboard = {
      write: () => {
        throw new TypeError('no clipboard');
      },
    };
    expect(() => beginSystemText(clipboard, Item).reject(new Error('refused'))).not.toThrow();
  });

  it('falls back to writing the text once known when there is no ClipboardItem', () => {
    const { clipboard } = promiseClipboard();
    const write = beginSystemText(clipboard, undefined);
    expect(clipboard.writeText).not.toHaveBeenCalled();
    write.resolve('Hello');
    expect(clipboard.write).not.toHaveBeenCalled();
    expect(clipboard.writeText).toHaveBeenCalledWith('Hello');
  });

  it('falls back to writeText when the clipboard has no write, and writes nothing on a refusal or no text', () => {
    const writeText = vi.fn(async () => {});
    const { Item } = promiseClipboard();
    beginSystemText({ writeText }, Item).reject(new Error('refused'));
    beginSystemText({ writeText }, Item).resolve('');
    expect(writeText).not.toHaveBeenCalled();
    const write = beginSystemText({ writeText }, Item);
    write.resolve('Hello');
    write.resolve('Again');
    expect(writeText).toHaveBeenCalledTimes(1);
  });

  it('does nothing when the browser has no Clipboard API', () => {
    expect(() => beginSystemText(undefined, undefined).resolve('Hello')).not.toThrow();
  });
});
