// The keys of the format painter, as in the Linux shell: Ctrl+Alt+C copies
// the format of the selected text and Ctrl+Alt+V gives it. Pure.
//
// - Control on a Mac too, where ⌘ with Option and C or V is the browser's.
// - AltGr counts as Ctrl and Alt on Windows, and types a letter on many
//   keyboards: with it the key is not ours.
// - Option changes what a letter types on a Mac: there the key is told by
//   where it is.

type KeyPress = Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey' | 'getModifierState'>;

export type FormatKey = 'copy' | 'give';

const LETTERS = { c: 'copy', v: 'give' } as const;
const CODES = { KeyC: 'copy', KeyV: 'give' } as const;

/** What a key press asks of the painter, if anything. */
export function formatKey(event: KeyPress, apple: boolean): FormatKey | null {
  if (!event.ctrlKey || !event.altKey || event.metaKey || event.shiftKey) return null;
  // A Mac says AltGraph of Option.
  if (apple) return CODES[event.code as keyof typeof CODES] ?? null;
  if (event.getModifierState('AltGraph')) return null;
  return LETTERS[event.key.toLowerCase() as keyof typeof LETTERS] ?? null;
}

/** The keys as they are told to the reader. */
export function formatKeyLabel(key: FormatKey, apple: boolean): string {
  return `${apple ? '⌃⌥' : 'Ctrl+Alt+'}${key === 'copy' ? 'C' : 'V'}`;
}
