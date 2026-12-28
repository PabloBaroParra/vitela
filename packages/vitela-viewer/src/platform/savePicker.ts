// The browser's "save as" picker (File System Access API, Chromium only).
//
// Chromium EMPTIES the file as it is picked, an existing one included (the
// user agreed to replace it in the picker): show it only with the bytes to
// write already made.

import type { WritableFileHandle } from './fileHandle';

/**
 * The file chosen; or the user dismissed the picker; or this browser (or an
 * embedding frame) has none; or it wants a click fresher than the last one.
 */
export type FileChoice = WritableFileHandle | 'cancelled' | 'unavailable' | 'needsGesture';

interface SavePickerWindow {
  showSaveFilePicker?: (options: unknown) => Promise<WritableFileHandle>;
  readonly navigator?: { readonly userActivation?: { readonly isActive: boolean } };
}

/** Shows the picker with `suggestedName`, in the folder of `near` when given. */
export async function pickSaveFile(
  suggestedName: string,
  near?: WritableFileHandle,
  win: object = window,
): Promise<FileChoice> {
  const { showSaveFilePicker: picker, navigator } = win as SavePickerWindow;
  if (typeof picker !== 'function') return 'unavailable';
  if (navigator?.userActivation?.isActive === false) return 'needsGesture';
  try {
    return await picker.call(win, {
      suggestedName,
      types: [{ description: 'PDF', accept: { 'application/pdf': ['.pdf'] } }],
      ...(near ? { startIn: near } : {}),
    });
  } catch (error) {
    if (!(error instanceof DOMException)) return 'unavailable';
    if (error.name === 'AbortError') return 'cancelled';
    // A frame that may show no picker is a SecurityError too: only its words tell them apart.
    return error.name === 'SecurityError' && /gesture|activation/i.test(error.message) ? 'needsGesture' : 'unavailable';
  }
}
