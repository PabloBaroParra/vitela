// Print, as text: the key that asks for it and every sentence the feature
// shows. Pure.

type KeyPress = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>;

/**
 * Whether a key press asks to print: ⌘+P on Apple platforms (`apple`), Ctrl+P
 * elsewhere, with no other modifier — the browser's own Print key, taken so
 * the editor prints its pages instead of the page around it.
 */
export function printKey(event: KeyPress, apple: boolean): boolean {
  if (event.key.toLowerCase() !== 'p' || event.shiftKey || event.altKey) return false;
  return apple ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
}

export const PRINT_STARTING = 'Preparing to print…';
export const PRINT_CANCELLED = 'Print cancelled.';
export const NO_PAGES = 'This document has no pages to print.';
/** Why Print is off on a document whose permissions withhold printing. */
export const PRINT_NOT_PERMITTED = 'This document does not permit printing.';

export function printProgress(page: number, total: number): string {
  return `Preparing page ${page} of ${total} for printing…`;
}

export function pageTooLarge(page: number): string {
  return `Page ${page} is too large to print.`;
}

/** `reason` is already a sentence. */
export function pageFailed(page: number, reason: string): string {
  return `Could not prepare page ${page} for printing: ${reason}`;
}

/** `reason` is already a sentence. */
export function printFailed(reason: string): string {
  return `Could not print: ${reason}`;
}
