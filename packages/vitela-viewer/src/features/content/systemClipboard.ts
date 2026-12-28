// The operating system's clipboard, best effort: a content copy or cut also
// puts its plain text there so it pastes into other apps. The in-app clip is
// the copy; this never fails it. A browser with no Clipboard API, a refused
// permission or a page without focus leaves the system clipboard as it was,
// with a debug line only. Empty text is never written, so a copy of images
// or paths does not clobber what the user had there.
//
// Safari, and Firefox once the press is a moment old, refuse a write that
// does not start inside the user's gesture, yet the text is known only once
// the core's copy (and a cut's removal) is in. So the write starts in the
// press (`beginSystemText`) with a `ClipboardItem` whose text is a promise,
// settled later: resolved with the text, or rejected (the copy refused or
// holding no text), which fails the write before anything reaches the
// clipboard: the Clipboard API's write() rejects and aborts on a rejected
// representation, and writes only once every one has resolved. A browser
// without promise items writes the text once known (`writeSystemText`)
// instead, never both.

/** Puts text on the system clipboard (`navigator.clipboard.writeText` by default). */
export type SystemTextWriter = (text: string) => Promise<void>;

/** A system clipboard write begun inside the user's gesture, its text to come. Only the first answer counts. */
export interface SystemTextWrite {
  /** The text to put there; empty text leaves the clipboard as it was. */
  resolve(text: string): void;
  /** Leaves the clipboard as it was: the copy was refused, failed or holds no text. */
  reject(reason?: unknown): void;
  /** Whether the text got there, once known. */
  readonly written: Promise<boolean>;
}

/** Begins a system clipboard write; called from the press itself, before anything is waited on. */
export type SystemTextStarter = () => SystemTextWrite;

/** The part of the Clipboard API a write uses. */
export interface ClipboardLike {
  write?(data: ClipboardItem[]): Promise<void>;
  writeText?(text: string): Promise<void>;
}

const skipped = (error: unknown) => console.debug('The copied text was not put on the system clipboard:', error);

function browserClipboard(): ClipboardLike | undefined {
  return typeof navigator === 'undefined' ? undefined : navigator.clipboard;
}

function browserClipboardItem(): typeof ClipboardItem | undefined {
  return typeof ClipboardItem === 'undefined' ? undefined : ClipboardItem;
}

/** The browser's own writer, or `null` when it has no Clipboard API. */
function browserWriter(): SystemTextWriter | null {
  return textWriterOf(browserClipboard());
}

function textWriterOf(clipboard: ClipboardLike | undefined): SystemTextWriter | null {
  const writeText = clipboard?.writeText;
  return writeText ? (text) => writeText.call(clipboard, text) : null;
}

/** Writes `text` to the system clipboard without letting it fail; answers whether it got there. */
export function writeSystemText(text: string, writer: SystemTextWriter | null = browserWriter()): Promise<boolean> {
  return text && writer ? landed(() => writer(text)) : Promise.resolve(false);
}

/** Whether `write` put its text there; a refusal is a debug line only. */
async function landed(write: () => Promise<void>): Promise<boolean> {
  try {
    await write();
    return true;
  } catch (error) {
    skipped(error);
    return false;
  }
}

/**
 * Starts a write of text not known yet, synchronously, so it is inside the
 * gesture that called it. With `ClipboardItem` the write is asked for now and
 * fed later; without it, the text is written once given.
 */
export function beginSystemText(
  clipboard: ClipboardLike | undefined = browserClipboard(),
  Item: typeof ClipboardItem | undefined = browserClipboardItem(),
): SystemTextWrite {
  if (!clipboard?.write || !Item) {
    const writer = textWriterOf(clipboard);
    let settled = false;
    let answered: (there: boolean | Promise<boolean>) => void = () => {};
    const written = new Promise<boolean>((resolve) => {
      answered = resolve;
    });
    const settle = (text: string) => {
      if (settled) return;
      settled = true;
      answered(writeSystemText(text, writer));
    };
    return { resolve: settle, reject: () => settle(''), written };
  }
  let answer: Pick<SystemTextWrite, 'resolve' | 'reject'> = { resolve: () => {}, reject: () => {} };
  const text = new Promise<string>((resolve, reject) => {
    answer = { resolve, reject };
  });
  const blob = text.then((value) => (value ? new Blob([value], { type: 'text/plain' }) : Promise.reject(new Error('The copy holds no text.'))));
  // The browser handles the item's rejection; this only keeps it from being reported as unhandled.
  blob.catch(() => {});
  // Called at once (`landed` waits for nothing before it): still inside the gesture.
  const written = landed(() => clipboard.write!([new Item({ 'text/plain': blob })]));
  return { ...answer, written };
}
