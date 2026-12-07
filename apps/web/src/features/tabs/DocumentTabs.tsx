// Container: several PDFs open at once, one document tab each (T-274).
//
// Each tab is an editor workspace of its own (`DocumentWorkspace`), all of
// them on the one engine: the engine already keeps any number of documents
// by handle in its one worker, so a tab costs its document's memory in the
// core and pdfium, not another 9 MB engine. Every workspace stays mounted, so
// a tab keeps all it had when the user comes back to it: edit history, the
// queued edits, scroll, zoom, screen, panels, the file it saves over, its
// unsaved flag. Only the active one is shown; the others are hidden and
// inert, take no key or drop, and drop their page bitmaps (drawn again on
// return). The tabs share one editor session: the content clipboard's clip
// and the last drawn signature, as in the native apps.
//
// Every open goes through here (`onOpenRequest`): a pick, a drop, "+", a
// Recent entry, an OS launch. A file already open in a tab focuses that tab;
// else it opens in the active tab while that one is empty (the home page),
// or in a new tab (see tabs.ts for the rules). The page history follows the
// active tab (see documentHistory.ts): Back closes it.

import {
  useCallback,
  useEffect,
  useImperativeHandle,
  useRef,
  useState,
  useSyncExternalStore,
  type ReactNode,
  type Ref,
} from 'react';
import type { EngineClient } from '@vitela/core';
import {
  DocumentWorkspace,
  EditorSession,
  StatusLine,
  type AbandonedOpen,
  type DocumentScreen,
  type FileStamp,
  type OpenedFile,
  type PdfSource,
  type WorkspaceHandle,
  type WritableFileHandle,
} from '@vitela/viewer';
import { DiscardDialog } from '../history/DiscardDialog';
import type { DocumentHistory } from '../history/documentHistory';
import { useAppT } from '../../i18n/catalog';
import { fileOf, findOpen } from './fileIdentity';
import { dialogOpen, tabStep } from './tabKeys';
import { activeTab, anyDirty, createTabs, documentsOpen, showsStrip, viewKey, type Tabs } from './tabs';
import { TabStrip } from './TabStrip';

/** What the app asks of the tabs. */
export interface DocumentTabsHandle {
  /**
   * Opens `source` as a pick would (a Recent entry, an OS launch): its tab
   * if it is open already, else the empty tab on screen, else a new tab.
   */
  open(source: PdfSource, fileHandle?: WritableFileHandle, opened?: FileStamp): void;
}

interface DocumentTabsProps {
  readonly engine: EngineClient;
  /** The page an empty tab shows (home, or a tool's page), around its open action. */
  readonly intro: (action: ReactNode) => ReactNode;
  readonly initialScreen?: DocumentScreen;
  /** Shown instead of the open action while the engine cannot open documents yet. */
  readonly standIn?: ReactNode;
  /** Whether any tab, shown or not, has unsaved edits. */
  readonly onDirtyChange: (dirty: boolean) => void;
  /** Each document that opens, in any tab. */
  readonly onOpened?: (opened: OpenedFile) => void;
  readonly history: DocumentHistory;
  readonly ref?: Ref<DocumentTabsHandle>;
}

interface OpenRequest {
  readonly source: PdfSource;
  readonly fileHandle?: WritableFileHandle;
  readonly opened?: FileStamp;
}

export function DocumentTabs({ engine, intro, initialScreen, standIn, onDirtyChange, onOpened, history, ref }: DocumentTabsProps) {
  const t = useAppT();
  const [tabs] = useState(createTabs);
  const state = useSyncExternalStore(tabs.subscribe, tabs.state);
  const handles = useRef(new Map<number, WorkspaceHandle>());
  /** Opens waiting for their new tab's workspace to mount. */
  const waiting = useRef(new Map<number, OpenRequest>());
  /** Opens run one at a time: a file asked for twice quickly opens once. */
  const queue = useRef<Promise<void>>(Promise.resolve());
  /** Why an open in a tab of its own failed (that tab is gone again). */
  const [failure, setFailure] = useState<string | null>(null);
  /** The tab whose close asks first: it has unsaved edits. */
  const [closing, setClosing] = useState<number | null>(null);

  const request = useCallback(
    (from: number, source: PdfSource, fileHandle?: WritableFileHandle, opened?: FileStamp) => {
      const file = fileOf(source, fileHandle);
      setFailure(null);
      queue.current = queue.current.then(async () => {
        const holder = await findOpen(tabs.state().tabs, file);
        if (holder !== null) {
          tabs.activate(holder);
          return;
        }
        const { key, fresh } = tabs.place(from, file);
        if (fresh) waiting.current.set(key, { source, fileHandle, opened });
        else handles.current.get(key)?.open(source, fileHandle, opened);
      });
    },
    [tabs],
  );
  // A new tab's workspace opens its file as soon as it mounts.
  const attach = useCallback((key: number, handle: WorkspaceHandle | null) => {
    if (!handle) {
      handles.current.delete(key);
      return;
    }
    handles.current.set(key, handle);
    const pending = waiting.current.get(key);
    if (!pending) return;
    waiting.current.delete(key);
    handle.open(pending.source, pending.fileHandle, pending.opened);
  }, []);
  const abandoned = useCallback(
    (key: number, reason: AbandonedOpen | null) => {
      const tab = tabs.state().tabs.find((each) => each.key === key);
      // A tab made for this file goes, so its failure is said beside the strip.
      if (reason && tab && tab.origin !== null && tab.documentId === null) {
        setFailure(t('tabs.openFailed', { name: reason.name, reason: reason.message }));
      }
      tabs.abandoned(key);
    },
    [tabs, t],
  );

  useImperativeHandle(ref, () => ({ open: (source, fileHandle, opened) => request(tabs.state().active, source, fileHandle, opened) }), [
    request,
    tabs,
  ]);

  // The page's unsaved flag is every tab's; Back's is the active tab's. The
  // page's goes first: Back's way home may navigate at once, and must not
  // find the unload warning still set.
  // (Effects run in order: this one before Back's when both change.)
  const dirty = anyDirty(state);
  const activeDirty = activeTab(state).dirty;
  useEffect(() => onDirtyChange(dirty), [dirty, onDirtyChange]);
  useEffect(() => history.dirtyChanged(activeDirty), [activeDirty, history]);
  // Back (and the header's way home) closes the active tab; the history
  // stays on its document entry while another tab is left.
  useEffect(
    () =>
      history.connect(() => {
        if (!documentsOpen(tabs.state())) return null;
        tabs.close(tabs.state().active);
        return viewKey(tabs.state());
      }),
    [history, tabs],
  );
  const view = viewKey(state);
  useEffect(() => history.documentChanged(view), [history, view]);

  // A switch with a key, from anywhere on the page (see tabKeys.ts).
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const step = tabStep(event);
      if (step === null || tabs.state().tabs.length < 2 || dialogOpen()) return;
      event.preventDefault();
      tabs.step(step);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [tabs]);

  const close = useCallback(
    (key: number) => {
      const tab = tabs.state().tabs.find((each) => each.key === key);
      if (!tab) return;
      if (!tab.dirty) {
        tabs.close(key);
        return;
      }
      // Asked on the tab itself, so the user sees what they would lose.
      tabs.activate(key);
      setClosing(key);
    },
    [tabs],
  );
  const activate = useCallback(
    (key: number) => {
      setFailure(null);
      tabs.activate(key);
    },
    [tabs],
  );
  const openAnother = useCallback(() => handles.current.get(tabs.state().active)?.pick(), [tabs]);

  return (
    <>
      {showsStrip(state) && (
        <TabStrip
          tabs={state.tabs.map((tab) => ({ key: tab.key, name: tab.file?.name ?? '', dirty: tab.dirty }))}
          active={state.active}
          onActivate={activate}
          onClose={close}
          onOpen={openAnother}
          openDisabled={standIn !== undefined}
        />
      )}
      {failure && (
        <div className="tabs__failure">
          <StatusLine tone="error">{failure}</StatusLine>
        </div>
      )}
      {/* One session for every tab: copy in one document, paste in another. */}
      <EditorSession>
        <div className="tabs__stack">
          {state.tabs.map((tab) => (
            <TabWorkspace
              key={tab.key}
              tabKey={tab.key}
              active={tab.key === state.active}
              tabs={tabs}
              engine={engine}
              // A tab made for a file shows only how its open goes; the home page is the first tab's.
              intro={tab.origin === null ? intro : openingIntro}
              initialScreen={initialScreen}
              standIn={standIn}
              onOpened={onOpened}
              request={request}
              attach={attach}
              abandoned={abandoned}
            />
          ))}
        </div>
      </EditorSession>
      {closing !== null && (
        <DiscardDialog
          body={t('tabs.discardBody')}
          onKeep={() => setClosing(null)}
          onDiscard={() => {
            setClosing(null);
            tabs.close(closing);
          }}
        />
      )}
    </>
  );
}

/** What a tab made for one file shows until it opens: the open's progress, or its password prompt. */
const openingIntro = (action: ReactNode) => <div className="workspace__empty">{action}</div>;

interface TabWorkspaceProps {
  readonly tabKey: number;
  readonly active: boolean;
  readonly tabs: Tabs;
  readonly engine: EngineClient;
  readonly intro: (action: ReactNode) => ReactNode;
  readonly initialScreen?: DocumentScreen;
  readonly standIn?: ReactNode;
  readonly onOpened?: (opened: OpenedFile) => void;
  readonly request: (from: number, source: PdfSource, fileHandle?: WritableFileHandle) => void;
  readonly attach: (key: number, handle: WorkspaceHandle | null) => void;
  readonly abandoned: (key: number, reason: AbandonedOpen | null) => void;
}

/** One tab's workspace, its callbacks bound to its key (stable, so the workspace's effects do not re-run). */
function TabWorkspace({
  tabKey,
  active,
  tabs,
  engine,
  intro,
  initialScreen,
  standIn,
  onOpened,
  request,
  attach,
  abandoned,
}: TabWorkspaceProps) {
  const onDirtyChange = useCallback((dirty: boolean) => tabs.dirtyChanged(tabKey, dirty), [tabs, tabKey]);
  const onDocumentChange = useCallback((id: number | null) => tabs.documentChanged(tabKey, id), [tabs, tabKey]);
  const onOpenRequest = useCallback(
    (source: PdfSource, fileHandle?: WritableFileHandle) => request(tabKey, source, fileHandle),
    [request, tabKey],
  );
  const onOpenAbandoned = useCallback((reason: AbandonedOpen | null) => abandoned(tabKey, reason), [abandoned, tabKey]);
  const ref = useCallback((handle: WorkspaceHandle | null) => attach(tabKey, handle), [attach, tabKey]);
  return (
    <DocumentWorkspace
      engine={engine}
      intro={intro}
      initialScreen={initialScreen}
      standIn={standIn}
      // The page is all editor: every key and dropped PDF on it is the editor's (the active tab's).
      eventScope="window"
      active={active}
      onDirtyChange={onDirtyChange}
      onOpened={onOpened}
      onDocumentChange={onDocumentChange}
      onOpenRequest={onOpenRequest}
      onOpenAbandoned={onOpenAbandoned}
      ref={ref}
    />
  );
}
