// The operating system's clipboard, best effort: a content copy or cut also
// puts its plain text there so it pastes into other apps. The in-app clip is
// the copy; this never fails it. A browser with no Clipboard API, a refused
// permission or a page without focus leaves the system clipboard as it was,
// with a debug line only. Empty text is never written, so a copy of images
// or paths does not clobber what the user had there.

/** Puts text on the system clipboard (`navigator.clipboard.writeText` by default). */
export type SystemTextWriter = (text: string) => Promise<void>;

/** The browser's own writer, or `null` when it has no Clipboard API. */
function browserWriter(): SystemTextWriter | null {
  const clipboard = typeof navigator === 'undefined' ? undefined : navigator.clipboard;
  return clipboard?.writeText ? (text) => clipboard.writeText(text) : null;
}

/** Writes `text` to the system clipboard without waiting on it or letting it fail. */
export function writeSystemText(text: string, writer: SystemTextWriter | null = browserWriter()): void {
  if (!text || !writer) return;
  const skipped = (error: unknown) => console.debug('The copied text was not put on the system clipboard:', error);
  try {
    writer(text).catch(skipped);
  } catch (error) {
    skipped(error);
  }
}
