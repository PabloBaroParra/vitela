// The keys that step through the document tabs (T-274).
//
// The native apps' keys (apps/linux-gtk/src/app/tabs/cycle.rs): Ctrl+Tab and
// Ctrl+Page Down for the next tab, Ctrl+Shift+Tab and Ctrl+Page Up for the
// previous one. A browser keeps those for its own tabs: Chromium, Firefox and
// Safari switch their tabs and never hand the key to the page. They do reach
// the installed app's own window (no browser tabs there), so they are taken
// when they arrive. Alt+Page Down and Alt+Page Up do the same and no browser
// takes them: the keys that work everywhere.
//
// Only with two tabs or more, and never while a dialog is open (the dialog
// belongs to the tab on screen).

/** Which way `event` steps through the tabs, if it is one of their keys. */
export function tabStep(event: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'shiftKey' | 'altKey' | 'metaKey'>): 1 | -1 | null {
  const { key, ctrlKey, shiftKey, altKey, metaKey } = event;
  if (metaKey) return null;
  if (ctrlKey && !altKey) {
    if (key === 'Tab') return shiftKey ? -1 : 1;
    if (shiftKey) return null;
    if (key === 'PageDown') return 1;
    if (key === 'PageUp') return -1;
    return null;
  }
  if (altKey && !ctrlKey && !shiftKey) {
    if (key === 'PageDown') return 1;
    if (key === 'PageUp') return -1;
  }
  return null;
}

/** Whether a modal dialog is open on the page. */
export function dialogOpen(root: ParentNode = document): boolean {
  return !!root.querySelector('dialog[open], [aria-modal="true"]');
}
