// The keys that change what is painted over what, as in the Linux shell:
// Ctrl+] and Ctrl+[ bring forward and send backward, with Shift to the front
// and to the back. Pure.
//
// - ⌘ is left alone: ⌘[ and ⌘] are Back and Forward there, and with Shift
//   they change tab. The same Ctrl keys work on a Mac too.
// - The key is read by what it types, not by where it is: in its place other
//   keyboards have a plus, and Ctrl+plus is the browser's zoom. A keyboard
//   that types a bracket with AltGr has the buttons only.

import type { RestackTo } from '@vitela/core';

type KeyPress = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>;

/** Which way a key press sends what is selected, if any. */
export function orderKey({ key, ctrlKey, metaKey, shiftKey, altKey }: KeyPress): RestackTo | null {
  if (!ctrlKey || metaKey || altKey) return null;
  if (key === '}' || (key === ']' && shiftKey)) return 'toFront';
  if (key === '{' || (key === '[' && shiftKey)) return 'toBack';
  if (key === ']') return 'forward';
  return key === '[' ? 'backward' : null;
}

const SHORTCUTS: Readonly<Record<RestackTo, string>> = {
  toFront: 'Control+Shift+]',
  forward: 'Control+]',
  backward: 'Control+[',
  toBack: 'Control+Shift+[',
};

/** The `aria-keyshortcuts` of each way. */
export function orderShortcut(to: RestackTo): string {
  return SHORTCUTS[to];
}
