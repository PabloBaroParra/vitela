// The search keys, the Linux shell's: Ctrl+F (⌘F on a Mac) goes to the search
// field, F3 and Shift+F3 to the next and the previous match. Its Ctrl+G and
// Ctrl+Shift+G for the same are left to the browser. When a key is the
// editor's to take is `useFindKeys`' call. Pure.

export type FindKey = 'find' | 'next' | 'previous';

type KeyPress = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>;

/** What a key press asks of the search, if anything. `apple`: the platform is a Mac/iOS. */
export function findKey(event: KeyPress, apple: boolean): FindKey | null {
  const [held, other] = apple ? [event.metaKey, event.ctrlKey] : [event.ctrlKey, event.metaKey];
  if (other || event.altKey) return null;
  if (event.key === 'F3') return held ? null : event.shiftKey ? 'previous' : 'next';
  return held && !event.shiftKey && event.key.toLowerCase() === 'f' ? 'find' : null;
}

/** The field's key as `aria-keyshortcuts` says it, and as a tooltip shows it. */
export function findShortcut(apple: boolean) {
  return apple ? { aria: 'Meta+F', shown: '⌘F' } : { aria: 'Control+F', shown: 'Ctrl+F' };
}
