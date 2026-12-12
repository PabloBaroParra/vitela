// Application shell: engine lifecycle, the route, and top-level layout.
//
// The route is the page's path, and it is the mode (modes.ts): the mode bar,
// Alt+Shift+1…6, a tool tile and a workspace asking for another mode all go
// to a path as a new history entry (DocumentHistory.navigate), so Back and
// Forward step between modes. Home with documents open shows the home page
// over them (they stay open, inactive, as hidden tabs are), with an open
// action and a drop target of its own that open into the tabs.
//
// A page loaded under a language prefix (/es/…, features/locale) stays in
// it: every in-app link and move keeps the prefix.

import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from 'react';
import type { EngineClient } from '@vitela/core';
import {
  canPickWithHandle,
  DEFAULT_MODE,
  FilePicker,
  LayoutStorageContext,
  LocaleProvider,
  pickPdfWithHandle,
  useFileDrop,
  type EditorMode,
  type EditorScope,
  type LayoutStorage,
  SignatureTrustProvider,
  StatusLine,
  useEngineStatus,
  type EngineStatus,
  type Locale,
  type OpenedFile,
  type PdfSource,
  type TrustedCertificateStorage,
  type WritableFileHandle,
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
import { ImagesToPdf } from '../features/imagesToPdf/ImagesToPdf';
import { HomePage } from '../features/tools/HomePage';
import { resolveRoute, type Route } from '../features/tools/route';
import { ToolPage } from '../features/tools/ToolPage';
import { ToolUnavailable } from '../features/tools/ToolUnavailable';
import { UpdateBanner } from '../features/pwa/UpdateBanner';
import { NO_UPDATES, type AppUpdates } from '../features/pwa/updates';
import { useAppT, type AppT } from '../i18n/catalog';
import { localeOfPath, localizePath } from '../features/locale/localePath';
import { seoKeysOf } from '../features/seo/pages';
import { PathLocaleContext } from '../features/locale/LocalePathContext';
import { ModeBar } from '../features/modes/ModeBar';
import { modeForKey, modeOfRoute, pathOfMode, type AppMode } from '../features/modes/modes';

interface AppProps {
  readonly engine: EngineClient;
  /** The path the page loads on. Default: the page's own. Later moves follow `history` (or the app's own state without one). */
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
  /** Where the editor's column layout (widths, open or closed) is remembered. Default: the page's localStorage. */
  readonly layoutStorage?: LayoutStorage | null;
}

/** Crash recovery's two halves: keeping copies, and offering them back. */
export interface Recovery {
  readonly autosave: Autosave;
  readonly offers: RecoveryOffers;
}

const NO_WARNING = () => {};

/** The page's localStorage, where the browser lets the page have one. */
function pageStorage(): LayoutStorage | null {
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

/** What the page shows while no document is open, around its open action; the home page lists `recovery` and `recent`. */
function introFor(
  route: Route,
  recovery: ReactNode,
  recent: ReactNode,
  navigate: (path: string) => void,
  imagesToPdf: ReactNode,
): (action: ReactNode) => ReactNode {
  if (route.kind === 'tool') {
    const { tool } = route;
    // Images to PDF opens no file: it makes one (features/imagesToPdf).
    const body = tool.id === 'images-to-pdf' ? imagesToPdf : undefined;
    return (action) => <ToolPage tool={tool} action={action} body={body} onNavigate={navigate} />;
  }
  // Unknown paths get the home page; the host serves only the app's routes.
  return (action) => <HomePage action={action} recovery={recovery} recent={recent} onNavigate={navigate} />;
}

/** The page's path: the history's where it keeps one, else the app's own. */
function usePath(history: DocumentHistory, initial: string): readonly [string, (path: string) => void] {
  const [own, setOwn] = useState(initial);
  const kept = useSyncExternalStore(history.subscribePath, history.path);
  const navigate = useCallback(
    (path: string) => {
      if (history.path() !== null) history.navigate(path);
      else setOwn(path);
    },
    [history],
  );
  return [kept ?? own, navigate] as const;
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

export function App({ locale = 'en', trustedCertificates, layoutStorage, ...props }: AppProps) {
  const [storage] = useState(() => (layoutStorage === undefined ? pageStorage() : layoutStorage));
  const shell = <Shell {...props} />;
  return (
    <LocaleProvider locale={locale}>
      <LayoutStorageContext.Provider value={storage}>
        {trustedCertificates ? <SignatureTrustProvider storage={trustedCertificates}>{shell}</SignatureTrustProvider> : shell}
      </LayoutStorageContext.Provider>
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
}: Omit<AppProps, 'locale' | 'trustedCertificates' | 'layoutStorage'>) {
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
  const [path, navigateTo] = usePath(history, pathname);
  // The page's fixed language, if its URL has one: moves stay under its prefix.
  const [pathLocale] = useState(() => localeOfPath(pathname));
  const navigate = useCallback((to: string) => navigateTo(localizePath(to, pathLocale)), [navigateTo, pathLocale]);
  const route = useMemo(() => resolveRoute(path), [path]);
  // The tab title: the route's static page title (features/seo), in the app's language.
  const titleKey = route.kind === 'not-found' ? null : seoKeysOf(route.kind === 'tool' ? route.tool : null).title;
  useEffect(() => {
    document.title = titleKey ? t(titleKey) : 'Vitela';
  }, [t, titleKey]);
  const routeMode: AppMode = modeOfRoute(route);
  // On Home the documents keep the editor mode they were last in.
  const lastEditorMode = useRef<EditorMode>(DEFAULT_MODE);
  if (routeMode !== 'home') lastEditorMode.current = routeMode;
  const editorMode = routeMode === 'home' ? lastEditorMode.current : routeMode;
  const [documentsOpen, setDocumentsOpen] = useState(false);
  const homeOver = routeMode === 'home' && documentsOpen;
  const goToMode = useCallback((mode: AppMode) => navigate(pathOfMode(mode)), [navigate]);
  const onModeChange = useCallback((mode: EditorMode) => goToMode(mode), [goToMode]);
  // A tab chosen on the strip while Home is over the documents shows it.
  const homeOverRef = useRef(homeOver);
  homeOverRef.current = homeOver;
  const onTabChosen = useCallback(() => {
    if (homeOverRef.current) goToMode(lastEditorMode.current);
  }, [goToMode]);
  // Without a history to land a document opened on Home on its mode, the app does.
  const [landOnMode, setLandOnMode] = useState(false);
  const onDocumentsChange = useCallback(
    (open: boolean) => {
      setDocumentsOpen(open);
      if (open && history.path() === null) setLandOnMode(true);
    },
    [history],
  );
  useEffect(() => {
    if (!landOnMode) return;
    setLandOnMode(false);
    if (routeMode === 'home') goToMode(lastEditorMode.current);
  }, [landOnMode, routeMode, goToMode]);
  // Alt+Shift+1…6: the modes, in bar order; not in a text field, nor while a dialog asks something.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const mode = modeForKey(event);
      if (mode === null || event.defaultPrevented || document.querySelector('dialog[open], [aria-modal="true"]')) return;
      event.preventDefault();
      goToMode(mode);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [goToMode]);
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
  // A Recent entry opens as a launched file does: its handle saves over it.
  const reopen = useCallback((file: File, handle: RecentHandle, stamp: { lastModified: number; size: number }) => {
    tabs.current?.open(file, handle, stamp);
  }, []);
  const onOpened = useCallback((opened: OpenedFile) => void (recents && remember(recents, opened)), [recents]);
  const recent = recents && <RecentDocuments recents={recents} onOpen={reopen} disabled={status.kind !== 'ready'} />;
  // A recovered copy opens in a tab of its own, its changes unsaved.
  const recover = useCallback((copy: ClaimedCopy) => tabs.current?.recover(copy), []);
  const offered = recovery && <RecoverySection offers={recovery.offers} onRecover={recover} disabled={status.kind !== 'ready'} />;
  // The PDF Images to PDF makes opens as a document with nothing saved yet.
  const created = useCallback((source: PdfSource) => tabs.current?.create(source), []);
  const ready = status.kind === 'ready';
  const intro = useMemo(
    () => introFor(route, offered, recent, navigate, <ImagesToPdf engine={engine} ready={ready} onCreated={created} />),
    [route, offered, recent, navigate, engine, ready, created],
  );
  const appOnly = route.kind === 'tool' && !route.tool.web ? route.tool : null;
  // Home over the open documents: its own open action and drop target, opening into the tabs.
  const openIntoTabs = useCallback(
    (file: File, handle?: WritableFileHandle) => {
      tabs.current?.open(file, handle);
      goToMode(lastEditorMode.current);
    },
    [goToMode],
  );
  const homeScope = useMemo<EditorScope>(
    () => ({ ownsEvent: () => homeOverRef.current, takesDrop: () => homeOverRef.current, modalOpen: () => false }),
    [],
  );
  const homeDragging = useFileDrop(openIntoTabs, homeOver && status.kind === 'ready' && !asked, homeScope);

  return (
    // data-engine lets E2E tests tell "initial load finished" apart from
    // anything the app does afterwards (see e2e/zero-network.spec.ts).
    <PathLocaleContext.Provider value={pathLocale}>
      <main className="app" data-engine={status.kind}>
        <ModeBar current={routeMode} onNavigate={navigate} />
        {update.ready && <UpdateBanner held={update.held} blocked={update.blocked} onReload={updates.apply} />}
        {appOnly ? (
          <div className="workspace">
            <ToolUnavailable tool={appOnly} />
          </div>
        ) : (
          <DocumentTabs
            engine={engine}
            intro={intro}
            mode={editorMode}
            onModeChange={onModeChange}
            paused={homeOver}
            onDocumentsChange={onDocumentsChange}
            onTabChosen={onTabChosen}
            standIn={standInFor(status, t)}
            onDirtyChange={onDirtyChange}
            onOpened={onOpened}
            history={history}
            autosave={recovery?.autosave}
            ref={tabs}
          />
        )}
        {homeOver && (
          <div className="home-over">
            <HomePage
              action={
                standInFor(status, t) ?? (
                  <FilePicker
                    label={t('home.openPdf')}
                    accept="application/pdf,.pdf"
                    pick={canPickWithHandle() ? () => pickPdfWithHandle() : undefined}
                    onPick={openIntoTabs}
                  />
                )
              }
              recovery={offered}
              recent={recent}
              onNavigate={navigate}
              dragging={homeDragging}
              documentsOpen
            />
          </div>
        )}
        {asking && <DiscardDialog onKeep={history.keep} onDiscard={history.discard} />}
      </main>
    </PathLocaleContext.Provider>
  );
}
