// What a save did, for the status line.

/**
 * Why a save that had a file to write over was downloaded instead: the browser
 * refused the write permission, the write failed, or the file could not be
 * checked for changes made since it was opened.
 */
export type FallbackReason = 'permission' | 'write' | 'unverified';

export type SaveOutcome =
  /** Written over the file the document was opened from. */
  | { readonly how: 'wrote'; readonly name: string }
  /** Save as: written to a file the user chose, which is now the document's own. */
  | { readonly how: 'savedAs'; readonly name: string }
  /** Save as could not write the file chosen; its bytes were downloaded instead. */
  | { readonly how: 'rescued'; readonly name: string }
  /** Handed to the page the editor is embedded in (its `onSave`), which now has the edits. */
  | { readonly how: 'delivered'; readonly name: string }
  /** Downloaded as a new copy; the opened file is untouched. */
  | { readonly how: 'copied'; readonly name: string }
  /** Handed to the browser as a download; `fellBack` says why a file handle was not used. */
  | { readonly how: 'downloaded'; readonly name: string; readonly fellBack: FallbackReason | null }
  /** The user dismissed the save dialog: nothing was written. */
  | { readonly how: 'cancelled' };
