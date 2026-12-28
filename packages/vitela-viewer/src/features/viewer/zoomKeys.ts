// The zoom keys, the Linux shell's: Ctrl++ (or Ctrl+=, the same key on many
// keyboards), Ctrl+- and Ctrl+0 for 100%; ⌘ instead of Ctrl on a Mac. Its
// Ctrl+1 and Ctrl+2 (fit width, fit page) and Ctrl+L (go to page) are left
// out: in a browser they switch tabs and go to the address bar. When a key is
// the editor's to take is `useZoomKeys`' call. Pure.

export type ZoomKey = 'in' | 'out' | 'reset';

type KeyPress = Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>;

/** What a key press asks of the zoom, if anything. `apple`: the platform is a Mac/iOS. */
export function zoomKey(event: KeyPress, apple: boolean): ZoomKey | null {
  const [held, other] = apple ? [event.metaKey, event.ctrlKey] : [event.ctrlKey, event.metaKey];
  if (!held || other || event.altKey) return null;
  if (event.key === '+' || event.key === '=') return 'in';
  if (event.key === '-') return 'out';
  // By its place too: a French keyboard's zero key writes "à".
  if (event.key === '0' || (event.code === 'Digit0' && !event.shiftKey)) return 'reset';
  return null;
}

/** The keys as `aria-keyshortcuts` says them, and `reset` as a menu shows it. */
export function zoomShortcuts(apple: boolean) {
  const held = apple ? 'Meta' : 'Control';
  return { in: `${held}+Plus`, out: `${held}+-`, reset: `${held}+0`, resetShown: apple ? '⌘0' : 'Ctrl+0' };
}
