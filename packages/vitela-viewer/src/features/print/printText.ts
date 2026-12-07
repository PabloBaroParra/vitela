// The key that asks for Print. Pure. (The feature's sentences are the
// `print.*` messages.)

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
