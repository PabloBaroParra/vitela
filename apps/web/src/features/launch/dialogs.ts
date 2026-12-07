// Whether a modal dialog is open on the page, and when that changes (T-276).
//
// An OS launch can reach the open window while it asks something: a password
// prompt, the discard dialog, any editor dialog. The launched files wait
// until it is answered, so a new tab never opens behind a dialog that belongs
// to the tab on screen. (The browser's print dialog needs nothing here: it
// blocks the page's script until it closes, launches included.)
//
// I/O adapter: a MutationObserver on the page, `useSyncExternalStore`-shaped.

import { dialogOpen } from '../tabs/tabKeys';

export interface Dialogs {
  subscribe(listener: () => void): () => void;
  /** Whether a modal dialog is open now. */
  open(): boolean;
}

/** Watches `root` (the page) for modal dialogs opening and closing. */
export function watchDialogs(root: Document): Dialogs {
  return {
    subscribe(listener) {
      const observer = new MutationObserver(() => listener());
      observer.observe(root, { subtree: true, childList: true, attributes: true, attributeFilter: ['open', 'aria-modal'] });
      return () => observer.disconnect();
    },
    open: () => dialogOpen(root),
  };
}
