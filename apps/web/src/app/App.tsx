// Application shell: engine lifecycle, the route, and top-level layout.

import { useCallback, useEffect, useMemo, useRef, useSyncExternalStore, type ReactNode } from 'react';
import type { EngineClient } from '@vitela/core';
import {
  DocumentWorkspace,
  LocaleProvider,
  StatusLine,
  useEngineStatus,
  type EngineStatus,
  type Locale,
  type WorkspaceHandle,
} from '@vitela/viewer';
import { NO_LAUNCHES, type AppLaunches } from '../features/launch/launchQueue';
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
}

const NO_WARNING = () => {};

/** What the page shows while no document is open, around its open action. */
function introFor(route: Route): (action: ReactNode) => ReactNode {
  if (route.kind === 'tool') {
    const { tool } = route;
    return (action) => <ToolPage tool={tool} action={action} />;
  }
  // Unknown paths get the home page; the host only rewrites tool paths.
  return (action) => <HomePage action={action} />;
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
}: Omit<AppProps, 'locale'>) {
  const t = useAppT();
  const status = useEngineStatus(engine);
  const update = useSyncExternalStore(updates.subscribe, updates.state);
  // Edits not yet saved hold a new build's reload and make closing the page
  // warn. The warning goes first: releasing the hold can reload at once, and
  // that reload must not find the warning still set.
  const onDirtyChange = useCallback(
    (dirty: boolean) => {
      warnOnUnload(dirty);
      updates.hold(dirty);
    },
    [updates, warnOnUnload],
  );
  // A launched PDF opens as a picked one does, once the engine can open it.
  const workspace = useRef<WorkspaceHandle>(null);
  const launched = useSyncExternalStore(launches.subscribe, launches.pending);
  useEffect(() => {
    if (!launched || status.kind !== 'ready' || !workspace.current) return;
    if (launches.take(launched)) workspace.current.open(launched.file, launched.handle, launched.stamp);
  }, [launched, launches, status.kind]);
  const route = useMemo(() => resolveRoute(pathname), [pathname]);
  const intro = useMemo(() => introFor(route), [route]);
  const appOnly = route.kind === 'tool' && !route.tool.web ? route.tool : null;

  return (
    // data-engine lets E2E tests tell "initial load finished" apart from
    // anything the app does afterwards (see e2e/zero-network.spec.ts).
    <main className="app" data-engine={status.kind}>
      <SiteHeader />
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
          ref={workspace}
        />
      )}
    </main>
  );
}
