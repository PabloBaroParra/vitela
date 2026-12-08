// Application shell: engine lifecycle, the route, and top-level layout.

import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type MouseEvent, type ReactNode } from 'react';
import type { EngineClient } from '@vitela/core';
import {
  LocaleProvider,
  SignatureTrustProvider,
  StatusLine,
  useEngineStatus,
  type EngineStatus,
  type Locale,
  type OpenedFile,
  type TrustedCertificateStorage,
} from '@vitela/viewer';
import { DiscardDialog } from '../features/history/DiscardDialog';
import { NO_HISTORY, type DocumentHistory } from '../features/history/documentHistory';
import { watchDialogs } from '../features/launch/dialogs';
import { NO_LAUNCHES, type AppLaunches } from '../features/launch/launchQueue';
import { RecentDocuments } from '../features/recent/RecentDocuments';
import type { Autosave, ClaimedCopy, RecoveryOffers } from '../features/recovery/autosave';
import { RecoverySection } from '../features/recovery/RecoverySection';
import { DocumentTabs, type DocumentTabsHandle } from '../features/tabs/DocumentTabs';
import { isRecentHandle, type RecentHandle, type Recents } from '../features/recent/recents';
import { HomePage } from '../features/tools/HomePage';
import { resolveRoute, type Route } from '../features/tools/route';
import { ToolPage } from '../features/tools/ToolPage';
import { ToolUnavailable } from '../features/tools/ToolUnavailable';
import { UpdateBanner } from '../features/pwa/UpdateBanner';
import { NO_UPDATES, type AppUpdates } from '../features/pwa/updates';
import { useAppT, type AppT } from '../i18n/catalog';
import { SiteHeader } from '../ui/SiteHeader';

interface AppProps {
  readonly engine: EngineClient;
  /** Defaults to the page's own path; each tool opens in its own tab. */
  readonly pathname?: string;
  /** New builds of the app (the service worker, production only). Default: none. */
  readonly updates?: AppUpdates;
  /** PDFs the OS opened the installed app with (Chromium's launchQueue). Default: none. */
  readonly launches?: AppLaunches;
  /** Told whether any open document (any tab) has unsaved edits, so closing the page warns. Default: no warning. */
  readonly warnOnUnload?: (dirty: boolean) => void;
  /** The page's language, app and editor alike (main.tsx detects it). Default: English. */
  readonly locale?: Locale;
  /** The home page's Recent list, where the browser keeps one (Chromium). Default: none. */
  readonly recents?: Recents;
  /**
   * The browser's Back and Forward around the open documents (T-273, T-274):
   * open documents get a history entry, Back closes the active tab, asking
   * first when it has unsaved edits. Default: the page's history is left alone.
   */
  readonly history?: DocumentHistory;
  /**
   * Crash recovery (T-275): autosave keeps a copy of each tab's unsaved work
   * on this device, and the home page offers the copies a window left behind
   * when it closed unexpectedly. Default: none.
   */
  readonly recovery?: Recovery;
  /**
   * Where the certificates the user trusts to vouch for signers are kept
   * (T-279, the signatures panel). Default: in memory, for the page's life.
   */
  readonly trustedCertificates?: TrustedCertificateStorage;
}

/** Crash recovery's two halves: keeping copies, and offering them back. */
export interface Recovery {
  readonly autosave: Autosave;
  readonly offers: RecoveryOffers;
}

const NO_WARNING = () => {};

/** What the page shows while no document is open, around its open action; the home page lists `recovery` and `recent`. */
function introFor(route: Route, recovery: ReactNode, recent: ReactNode): (action: ReactNode) => ReactNode {
  if (route.kind === 'tool') {
    const { tool } = route;
    return (action) => <ToolPage tool={tool} action={action} />;
  }
  // Unknown paths get the home page; the host only rewrites tool paths.
  return (action) => <HomePage action={action} recovery={recovery} recent={recent} />;
}

/** Keeps a document that opened with a file handle on the Recent list; one without a handle cannot be opened again. */
async function remember(recents: Recents, { name, pageCount, fileHandle }: OpenedFile): Promise<void> {
  if (!isRecentHandle(fileHandle)) return;
  let file: File;
  try {
    file = await fileHandle.getFile();
  } catch {
    return;
  }
  await recents.remember({ handle: fileHandle, name, size: file.size, lastModified: file.lastModified, pageCount });
}

/** What takes the open action's place until the engine can open documents. */
function standInFor(status: EngineStatus, t: AppT): ReactNode | undefined {
  switch (status.kind) {
    case 'loading':
      return <StatusLine>{t('shell.engineLoading')}</StatusLine>;
    case 'failed':
      return <StatusLine tone="error">{t('shell.engineFailed', { reason: status.message })}</StatusLine>;
    case 'ready':
      return undefined;
  }
}

export function App({ locale = 'en', trustedCertificates, ...props }: AppProps) {
  const shell = <Shell {...props} />;
  return (
    <LocaleProvider locale={locale}>
      {trustedCertificates ? <SignatureTrustProvider storage={trustedCertificates}>{shell}</SignatureTrustProvider> : shell}
    </LocaleProvider>
  );
}

function Shell({
  engine,
  pathname = window.location.pathname,
  updates = NO_UPDATES,
  launches = NO_LAUNCHES,
  warnOnUnload = NO_WARNING,
  recents,
  history = NO_HISTORY,
  recovery,
}: Omit<AppProps, 'locale' | 'trustedCertificates'>) {
  const t = useAppT();
  const status = useEngineStatus(engine);
  const update = useSyncExternalStore(updates.subscribe, updates.state);
  // Edits not yet saved in any tab hold a new build's reload and make
  // closing the page warn (Back asks about the active tab's: DocumentTabs).
  // The warning goes first: releasing the hold can reload at once, and that
  // reload must not find the warning still set.
  const onDirtyChange = useCallback(
    (dirty: boolean) => {
      warnOnUnload(dirty);
      updates.hold(dirty);
    },
    [updates, warnOnUnload],
  );
  const asking = useSyncExternalStore(history.subscribe, history.confirming);
  // Every open from outside the editor (an OS launch, a Recent entry) goes
  // through the tabs: a new tab, or the tab that already has the file.
  const tabs = useRef<DocumentTabsHandle>(null);
  // The header's Vitela link, with a document open, leaves it as Back does
  // (asking first if it has unsaved edits), then goes home once no document
  // tab is left. A click that opens a new tab or window is the browser's.
  const goHome = useCallback(
    (event: MouseEvent<HTMLAnchorElement>) => {
      if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      const home = () => {
        if (window.location.pathname !== '/') window.location.assign('/');
      };
      if (history.leave(home)) event.preventDefault();
    },
    [history],
  );
  // Launched PDFs open as picked ones do, once the engine can open them: one
  // tab each (the next one is offered as soon as this one is taken). A launch
  // into the open window (T-276) waits while a dialog is open: a password
  // prompt, a discard question, any editor dialog belongs to the tab on
  // screen, and a new tab must not open behind it.
  const launched = useSyncExternalStore(launches.subscribe, launches.pending);
  const [dialogs] = useState(() => watchDialogs(document));
  const asked = useSyncExternalStore(dialogs.subscribe, dialogs.open);
  useEffect(() => {
    if (!launched || status.kind !== 'ready' || asked || !tabs.current) return;
    if (launches.take(launched)) tabs.current.open(launched.file, launched.handle, launched.stamp);
  }, [launched, launches, status.kind, asked]);
  const route = useMemo(() => resolveRoute(pathname), [pathname]);
  // A Recent entry opens as a launched file does: its handle saves over it.
  const reopen = useCallback((file: File, handle: RecentHandle, stamp: { lastModified: number; size: number }) => {
    tabs.current?.open(file, handle, stamp);
  }, []);
  const onOpened = useCallback((opened: OpenedFile) => void (recents && remember(recents, opened)), [recents]);
  const recent = recents && <RecentDocuments recents={recents} onOpen={reopen} disabled={status.kind !== 'ready'} />;
  // A recovered copy opens in a tab of its own, its changes unsaved.
  const recover = useCallback((copy: ClaimedCopy) => tabs.current?.recover(copy), []);
  const offered = recovery && <RecoverySection offers={recovery.offers} onRecover={recover} disabled={status.kind !== 'ready'} />;
  const intro = useMemo(() => introFor(route, offered, recent), [route, offered, recent]);
  const appOnly = route.kind === 'tool' && !route.tool.web ? route.tool : null;

  return (
    // data-engine lets E2E tests tell "initial load finished" apart from
    // anything the app does afterwards (see e2e/zero-network.spec.ts).
    <main className="app" data-engine={status.kind}>
      <SiteHeader onHome={goHome} />
      {update.ready && <UpdateBanner held={update.held} blocked={update.blocked} onReload={updates.apply} />}
      {appOnly ? (
        <div className="workspace">
          <ToolUnavailable tool={appOnly} />
        </div>
      ) : (
        <DocumentTabs
          engine={engine}
          intro={intro}
          initialScreen={route.kind === 'tool' ? route.tool.screen : undefined}
          standIn={standInFor(status, t)}
          onDirtyChange={onDirtyChange}
          onOpened={onOpened}
          history={history}
          autosave={recovery?.autosave}
          ref={tabs}
        />
      )}
      {asking && <DiscardDialog onKeep={history.keep} onDiscard={history.discard} />}
    </main>
  );
}
