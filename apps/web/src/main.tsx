import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './app/App';
import { createEngine } from '@vitela/core';
import { NO_LAUNCHES, launchQueueOf, watchLaunches } from './features/launch/launchQueue';
import { NO_UPDATES, watchForUpdates, windowLoaded } from './features/pwa/updates';
import { indexedDbStorage } from './features/recent/indexedDbStorage';
import { createRecents } from './features/recent/recents';
import { recentsSupported } from './features/recent/reopen';
import { startRecovery } from './features/recovery/startRecovery';
import { indexedDbTrust } from './features/signatures/indexedDbTrust';
import { documentHistory } from './features/history/documentHistory';
import { documentPath } from './features/modes/modes';
import { unloadWarning } from './features/unload/unloadWarning';
import { pageLocale } from './features/locale/pageLocale';
import '@vitela/viewer/style.css';
import './app/styles/index.css';

const engine = createEngine();

// One language for the page: the URL's when it is under a language prefix
// (/es/…, /en/…), else the browser's preferences: Spanish for any `es-*`,
// else English. Screen readers and hyphenation read `lang`.
const locale = pageLocale(window.location.pathname);
document.documentElement.lang = locale;

// The service worker (offline use, installable app) is a production build's
// only: the dev server and Vitest never register it, so they always run the
// code on disk. It registers after the window's `load`, so its ~9 MB precache
// never competes with the app's own first load.
const updates =
  import.meta.env.PROD && 'serviceWorker' in navigator
    ? watchForUpdates(navigator.serviceWorker, () => window.location.reload(), windowLoaded(window))
    : NO_UPDATES;

// PDFs the OS opened the installed app with (Chromium only). Taken from the
// start: the browser holds the launch until a consumer is set.
const launchQueue = launchQueueOf(window);
const launches = launchQueue ? watchLaunches(launchQueue) : NO_LAUNCHES;

// The home page's Recent list: only where files open with a handle that can
// open them again (Chromium), kept in this origin's IndexedDB.
const recents = recentsSupported(window) ? createRecents(indexedDbStorage(window.indexedDB)) : undefined;
// Back and Forward around an open document (T-273). Created before the
// first render: a reload of a document URL is put back to its page first.
const history = documentHistory(window, undefined, { documentPath });
// Crash recovery (T-275): a copy of each tab's unsaved work, kept in this
// origin's IndexedDB while it is unsaved, offered back on the home page after
// a window closed unexpectedly. Nothing leaves the device.
const recovery = startRecovery(window);
// The certificates the user trusts to vouch for signers (T-279): kept in
// this origin's IndexedDB, so the list outlives the page. Nothing leaves the
// device; the signatures are checked offline.
const trustedCertificates = window.indexedDB ? indexedDbTrust(window.indexedDB) : undefined;

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App
      engine={engine}
      locale={locale}
      updates={updates}
      launches={launches}
      warnOnUnload={unloadWarning(window)}
      recents={recents}
      history={history}
      recovery={recovery}
      trustedCertificates={trustedCertificates}
    />
  </StrictMode>,
);
