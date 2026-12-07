// Application shell: engine lifecycle, the route, and top-level layout.

import { useCallback, useEffect, useMemo, useRef, useSyncExternalStore, type MouseEvent, type ReactNode } from 'react';
import type { EngineClient } from '@vitela/core';
import {
  DocumentWorkspace,
  LocaleProvider,
  StatusLine,
  useEngineStatus,
  type EngineStatus,
  type Locale,
  type OpenedFile,
  type WorkspaceHandle,
} from '@vitela/viewer';
import { DiscardDialog } from '../features/history/DiscardDialog';
import { NO_HISTORY, type DocumentHistory } from '../features/history/documentHistory';
import { NO_LAUNCHES, type AppLaunches } from '../features/launch/launchQueue';
import { RecentDocuments } from '../features/recent/RecentDocuments';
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
  /** Told whether the open document has unsaved edits, so closing the page warns. Default: no warning. */
  readonly warnOnUnload?: (dirty: boolean) => void;
  /** The page's language, app and editor alike (main.tsx detects it). Default: English. */
  readonly locale?: Locale;
  /** The home page's Recent list, where the browser keeps one (Chromium). Default: none. */
  readonly recents?: Recents;
  /**
   * The browser's Back and Forward around the open document (T-273): an
   * opened document gets a history entry, Back closes it, asking first when
   * it has unsaved edits. Default: the page's history is left alone.
   */
  readonly history?: DocumentHistory;
}

const NO_WARNING = () => {};

/** What the page shows while no document is open, around its open action; the home page lists `recent`. */
function introFor(route: Route, recent: ReactNode): (action: ReactNode) => ReactNode {
  if (route.kind === 'tool') {
    const { tool } = route;
    return (action) => <ToolPage tool={tool} action={action} />;
  }
  // Unknown paths get the home page; the host only rewrites tool paths.
  return (action) => <HomePage action={action} recent={recent} />;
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

export function App({ locale = 'en', ...props }: AppProps) {
  return (
    <LocaleProvider locale={locale}>
      <Shell {...props} />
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
}: Omit<AppProps, 'locale'>) {
  const t = useAppT();
  const status = useEngineStatus(engine);
  const update = useSyncExternalStore(updates.subscribe, updates.state);
  // Edits not yet saved hold a new build's reload, make closing the page
  // warn and make Back ask. The warning goes first: releasing the hold can
  // reload at once, and that reload must not find the warning still set; the
  // history last, as a discarded document's way home may navigate at once.
  const onDirtyChange = useCallback(
    (dirty: boolean) => {
      warnOnUnload(dirty);
      updates.hold(dirty);
      history.dirtyChanged(dirty);
    },
    [updates, warnOnUnload, history],
  );
  const onDocumentChange = useCallback((id: number | null) => history.documentChanged(id), [history]);
  const asking = useSyncExternalStore(history.subscribe, history.confirming);
  // A launched PDF opens as a picked one does, once the engine can open it.
  const workspace = useRef<WorkspaceHandle>(null);
  // Back (and the header's way home) closes the document through the workspace.
  useEffect(() => history.connect(() => workspace.current?.close()), [history]);
  // The header's Vitela link, with a document open, leaves it as Back does
  // (asking first if it has unsaved edits), then goes home. A click that
  // opens a new tab or window is the browser's.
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
  const launched = useSyncExternalStore(launches.subscribe, launches.pending);
  useEffect(() => {
    if (!launched || status.kind !== 'ready' || !workspace.current) return;
    if (launches.take(launched)) workspace.current.open(launched.file, launched.handle, launched.stamp);
  }, [launched, launches, status.kind]);
  const route = useMemo(() => resolveRoute(pathname), [pathname]);
  // A Recent entry opens as a launched file does: its handle saves over it.
  const reopen = useCallback((file: File, handle: RecentHandle, stamp: { lastModified: number; size: number }) => {
    workspace.current?.open(file, handle, stamp);
  }, []);
  const onOpened = useCallback((opened: OpenedFile) => void (recents && remember(recents, opened)), [recents]);
  const recent = recents && <RecentDocuments recents={recents} onOpen={reopen} disabled={status.kind !== 'ready'} />;
  const intro = useMemo(() => introFor(route, recent), [route, recent]);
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
        <DocumentWorkspace
          engine={engine}
          intro={intro}
          initialScreen={route.kind === 'tool' ? route.tool.screen : undefined}
          standIn={standInFor(status, t)}
          // The page is all editor: every key and dropped PDF on it is the editor's.
          eventScope="window"
          onDirtyChange={onDirtyChange}
          onOpened={onOpened}
          onDocumentChange={onDocumentChange}
          ref={workspace}
        />
      )}
      {asking && <DiscardDialog onKeep={history.keep} onDiscard={history.discard} />}
    </main>
  );
}
