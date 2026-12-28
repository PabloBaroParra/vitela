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
//
// The mode (Edit, Annotate, Organize, Sign, Protect) is the app's: it is the
// page's path, so every tab shows the mode the mode bar has, and a workspace
// that asks for another (Draw signature from Organize goes to Sign) asks the
// app (`onModeChange`). While Home is over the open documents (`paused`)
// every workspace is inactive, as a hidden tab is.
//
// Save as makes a tab's document another file: the tab takes its name and
// identity. Two tabs can then have one file: whenever one writes it, with Save
// or Save as, every other is marked unsaved (the file no longer holds its
// document; its Save asks before replacing it), and opening the file goes to
// the tab that wrote it last.
//
// Crash recovery (T-275, ../recovery/autosave.ts): each tab tells autosave of
// its edits, and autosave takes the tab's copy from its workspace. A tab with
// nothing unsaved left (saved), or closed (Discard included), has its copy
// deleted. A recovered copy opens in a tab of its own, never folded into a
// tab that already has its file: that tab has the file as it is on disk, the
// copy has the user's lost edits.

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
  type EditorMode,
  type FileStamp,
  type OpenedFile,
  type PdfSource,
  type RecoveredDocument,
  type WorkspaceHandle,
  type WorkspaceSnapshot,
  type WritableFileHandle,
} from '@vitela/viewer';
import { DiscardDialog } from '../history/DiscardDialog';
import type { DocumentHistory } from '../history/documentHistory';
import type { Autosave, AutosaveStatus, ClaimedCopy } from '../recovery/autosave';
import { useAppT } from '../../i18n/catalog';
import { fileOf, findOpen, sameFile } from './fileIdentity';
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
  /**
   * Opens a PDF the app has just made (Images to PDF) as a pick would, but
   * with its changes unsaved: it is in no file yet, so closing it asks first.
   */
  create(source: PdfSource): void;
  /** Opens a crash-recovery copy in a tab of its own, with its changes unsaved; its later copies replace it. */
  recover(copy: ClaimedCopy): void;
}

interface DocumentTabsProps {
  readonly engine: EngineClient;
  /** The page an empty tab shows (home, or a tool's page), around its open action. */
  readonly intro: (action: ReactNode) => ReactNode;
  /** The editor mode every tab shows (the app's, from the path). */
  readonly mode: EditorMode;
  /** A workspace asks for another mode. */
  readonly onModeChange?: (mode: EditorMode) => void;
  /** Home is over the documents: every workspace is inactive. Default: false. */
  readonly paused?: boolean;
  /** Told whether any tab has a document open. */
  readonly onDocumentsChange?: (open: boolean) => void;
  /** A tab was chosen on the strip. */
  readonly onTabChosen?: () => void;
  /** Shown instead of the open action while the engine cannot open documents yet. */
  readonly standIn?: ReactNode;
  /** Whether any tab, shown or not, has unsaved edits. */
  readonly onDirtyChange: (dirty: boolean) => void;
  /** Each document that opens, in any tab. */
  readonly onOpened?: (opened: OpenedFile) => void;
  readonly history: DocumentHistory;
  /** Crash recovery's autosave (T-275). Default: none, no copy is kept. */
  readonly autosave?: Autosave;
  readonly ref?: Ref<DocumentTabsHandle>;
}

interface OpenRequest {
  readonly source: PdfSource;
  readonly fileHandle?: WritableFileHandle;
  readonly opened?: FileStamp;
  readonly recovered?: RecoveredDocument;
}

/**
 * How a PDF the app made (Images to PDF) opens: with its changes unsaved, as
 * a recovered copy does, since it is in no file yet; and with no signature
 * warning, since it has no signature to break. The workspace takes this
 * through its recovered-copy parameter, the one way to open unsaved.
 */
const MADE_BY_THE_APP: RecoveredDocument = { breaksSignatures: false };

const NO_SUBSCRIPTION = () => () => {};
const ALL_KEPT = (): AutosaveStatus => 'ok';
const CLEAN: WorkspaceSnapshot = { kind: 'clean' };

/** A file handle a recovery copy kept (structured-cloned by IndexedDB), if it is one Save can write over. */
function writableHandle(handle: unknown): WritableFileHandle | undefined {
  const candidate = handle as Partial<WritableFileHandle> | null | undefined;
  return typeof candidate?.createWritable === 'function' && typeof candidate.name === 'string'
    ? (candidate as WritableFileHandle)
    : undefined;
}

export function DocumentTabs({
  engine,
  intro,
  mode,
  onModeChange,
  paused = false,
  onDocumentsChange,
  onTabChosen,
  standIn,
  onDirtyChange,
  onOpened,
  history,
  autosave,
  ref,
}: DocumentTabsProps) {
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
  /** Tabs opening a recovery copy, by the copy's id: once open, the tab's later copies replace it. */
  const adopting = useRef(new Map<number, string>());

  const request = useCallback(
    (from: number, source: PdfSource, fileHandle?: WritableFileHandle, opened?: FileStamp, startsUnsaved = false) => {
      const file = fileOf(source, fileHandle);
      const recovered = startsUnsaved ? MADE_BY_THE_APP : undefined;
      setFailure(null);
      queue.current = queue.current.then(async () => {
        const holder = await findOpen(tabs.state().tabs, file);
        if (holder !== null) {
          tabs.activate(holder);
          return;
        }
        const { key, fresh } = tabs.place(from, file);
        if (fresh) waiting.current.set(key, { source, fileHandle, opened, recovered });
        else handles.current.get(key)?.open(source, fileHandle, opened, recovered);
      });
    },
    [tabs],
  );
  const recover = useCallback(
    ({ meta, bytes }: ClaimedCopy) => {
      // A fresh buffer per read: the engine takes the bytes by transfer (and a password retry reads again).
      const source: PdfSource = { name: meta.name, arrayBuffer: async () => bytes.slice().buffer as ArrayBuffer };
      const fileHandle = writableHandle(meta.fileHandle);
      const request: OpenRequest = { source, fileHandle, opened: meta.opened, recovered: { breaksSignatures: meta.breaksSignatures } };
      setFailure(null);
      queue.current = queue.current.then(() => {
        const { key, fresh } = tabs.place(tabs.state().active, fileOf(source, fileHandle));
        adopting.current.set(key, meta.id);
        if (fresh) waiting.current.set(key, request);
        else handles.current.get(key)?.open(source, fileHandle, meta.opened, request.recovered);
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
    handle.open(pending.source, pending.fileHandle, pending.opened, pending.recovered);
  }, []);
  const documentChanged = useCallback(
    (key: number, id: number | null) => {
      tabs.documentChanged(key, id);
      const copy = adopting.current.get(key);
      if (id === null || copy === undefined) return;
      adopting.current.delete(key);
      autosave?.adopt(key, copy);
    },
    [tabs, autosave],
  );
  const fileWritten = useCallback(
    async (key: number, handle: WritableFileHandle) => {
      const written = { name: handle.name, handle };
      const holders: number[] = [];
      for (const tab of tabs.state().tabs) {
        if (tab.file && (await sameFile(tab.file, written))) holders.push(tab.key);
      }
      for (const holder of holders) if (holder !== key) handles.current.get(holder)?.markUnsaved();
      tabs.fileWritten(key, holders);
    },
    [tabs],
  );
  const savedAs = useCallback(
    (key: number, saved: OpenedFile) => {
      tabs.fileChanged(key, { name: saved.name, handle: saved.fileHandle });
      // A copy kept from before names the old file: with edits still unsaved, one that names this file replaces it.
      autosave?.edited(key);
      onOpened?.(saved);
    },
    [tabs, autosave, onOpened],
  );
  const abandoned = useCallback(
    (key: number, reason: AbandonedOpen | null) => {
      const tab = tabs.state().tabs.find((each) => each.key === key);
      // A tab made for this file goes, so its failure is said beside the strip.
      if (reason && tab && tab.origin !== null && tab.documentId === null) {
        setFailure(t('tabs.openFailed', { name: reason.name, reason: reason.message }));
      }
      // A recovery copy that did not open stays this window's, offered again at the next start.
      adopting.current.delete(key);
      tabs.abandoned(key);
    },
    [tabs, t],
  );

  useImperativeHandle(
    ref,
    () => ({
      open: (source, fileHandle, opened) => request(tabs.state().active, source, fileHandle, opened),
      create: (source) => request(tabs.state().active, source, undefined, undefined, true),
      recover,
    }),
    [request, recover, tabs],
  );

  // Autosave takes each tab's copy from its workspace, and lets go of a closed tab's.
  useEffect(
    () => autosave?.connect((key) => handles.current.get(key)?.snapshot() ?? Promise.resolve(CLEAN)),
    [autosave],
  );
  const shownKeys = useRef<readonly number[]>([]);
  useEffect(() => {
    const now = state.tabs.map((tab) => tab.key);
    for (const key of shownKeys.current) if (!now.includes(key)) void autosave?.forget(key);
    shownKeys.current = now;
  }, [state.tabs, autosave]);
  const autosaveStatus = useSyncExternalStore(autosave?.subscribe ?? NO_SUBSCRIPTION, autosave?.status ?? ALL_KEPT);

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
  const anyOpen = documentsOpen(state);
  useEffect(() => onDocumentsChange?.(anyOpen), [anyOpen, onDocumentsChange]);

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
      onTabChosen?.();
    },
    [tabs, onTabChosen],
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
      {/* Said while there is unsaved work it could not keep; editing carries on. */}
      {autosaveStatus !== 'ok' && dirty && (
        <div className="tabs__autosave">
          <StatusLine tone="error">{t(autosaveStatus === 'full' ? 'recovery.storageFull' : 'recovery.storageFailed')}</StatusLine>
        </div>
      )}
      {/* One session for every tab: copy in one document, paste in another. */}
      <EditorSession>
        <div className="tabs__stack">
          {state.tabs.map((tab) => (
            <TabWorkspace
              key={tab.key}
              tabKey={tab.key}
              active={tab.key === state.active && !paused}
              tabs={tabs}
              engine={engine}
              // A tab made for a file shows only how its open goes; the home page is the first tab's.
              intro={tab.origin === null ? intro : openingIntro}
              mode={mode}
              onModeChange={onModeChange}
              standIn={standIn}
              onOpened={onOpened}
              request={request}
              attach={attach}
              abandoned={abandoned}
              documentChanged={documentChanged}
              savedAs={savedAs}
              fileWritten={fileWritten}
              autosave={autosave}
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
  readonly mode: EditorMode;
  readonly onModeChange?: (mode: EditorMode) => void;
  readonly standIn?: ReactNode;
  readonly onOpened?: (opened: OpenedFile) => void;
  readonly request: (from: number, source: PdfSource, fileHandle?: WritableFileHandle) => void;
  readonly attach: (key: number, handle: WorkspaceHandle | null) => void;
  readonly abandoned: (key: number, reason: AbandonedOpen | null) => void;
  readonly documentChanged: (key: number, id: number | null) => void;
  readonly savedAs: (key: number, saved: OpenedFile) => void;
  readonly fileWritten: (key: number, handle: WritableFileHandle) => Promise<void>;
  readonly autosave?: Autosave;
}

/** One tab's workspace, its callbacks bound to its key (stable, so the workspace's effects do not re-run). */
function TabWorkspace({
  tabKey,
  active,
  tabs,
  engine,
  intro,
  mode,
  onModeChange,
  standIn,
  onOpened,
  request,
  attach,
  abandoned,
  documentChanged,
  savedAs,
  fileWritten,
  autosave,
}: TabWorkspaceProps) {
  const onDirtyChange = useCallback(
    (dirty: boolean, edited: boolean) => {
      tabs.dirtyChanged(tabKey, dirty);
      // Saved (or a new document): nothing to recover, though a text not sent keeps the tab unsaved.
      if (!edited) void autosave?.forget(tabKey);
    },
    [tabs, tabKey, autosave],
  );
  const onEdit = useCallback(() => autosave?.edited(tabKey), [autosave, tabKey]);
  const onDocumentChange = useCallback((id: number | null) => documentChanged(tabKey, id), [documentChanged, tabKey]);
  const onOpenRequest = useCallback(
    (source: PdfSource, fileHandle?: WritableFileHandle) => request(tabKey, source, fileHandle),
    [request, tabKey],
  );
  const onOpenAbandoned = useCallback((reason: AbandonedOpen | null) => abandoned(tabKey, reason), [abandoned, tabKey]);
  const onSavedAs = useCallback((saved: OpenedFile) => savedAs(tabKey, saved), [savedAs, tabKey]);
  const onFileWritten = useCallback((handle: WritableFileHandle) => fileWritten(tabKey, handle), [fileWritten, tabKey]);
  const ref = useCallback((handle: WorkspaceHandle | null) => attach(tabKey, handle), [attach, tabKey]);
  return (
    <DocumentWorkspace
      engine={engine}
      intro={intro}
      mode={mode}
      onModeChange={onModeChange}
      standIn={standIn}
      // The page is all editor: every key and dropped PDF on it is the editor's (the active tab's).
      eventScope="window"
      active={active}
      onDirtyChange={onDirtyChange}
      onEdit={onEdit}
      onOpened={onOpened}
      onSavedAs={onSavedAs}
      onFileWritten={onFileWritten}
      onDocumentChange={onDocumentChange}
      onOpenRequest={onOpenRequest}
      onOpenAbandoned={onOpenAbandoned}
      ref={ref}
    />
  );
}
