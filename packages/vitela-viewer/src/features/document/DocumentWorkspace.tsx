// Container: opening a PDF (picker, drop, password) plus the screen of the
// open document: the viewer, or Organize. What shows before a document is
// open is the caller's: it gets the open action (picker plus activity) to place.
//
// The open document is laid out as on desktop: a slim toolbar row on top
// (Open, Save, then the screen's own controls: undo and redo, zoom, the
// page, find), the screen under it (the viewer's page rail, pages and tools
// panel, or Organize's grid), and a status bar at the foot. Which tools the
// panel holds is the mode's (modes.ts): the host's mode bar picks it
// (`mode`, `onModeChange`), or the editor's own mode switch does.

import {
  useCallback,
  useContext,
  useEffect,
  useImperativeHandle,
  useMemo,
  useRef,
  useState,
  type ReactNode,
  type Ref,
} from 'react';
import { SIGNATURES_WOULD_BE_INVALIDATED, errorKind, type Engine, type PageRect } from '@vitela/core';
import { FilePicker } from '../../ui/FilePicker';
import { canPickWithHandle, pickPdfWithHandle, type WritableFileHandle } from '../../platform/fileHandle';
import { recordedFileStamp, type FileStamp } from '../../platform/fileStamp';
import { MarkDirtyContext, SaveSendsTextContext, SaveWaitsForEditsContext } from '../save/MarkDirtyContext';
import { OutlivingStepsContext, useOutlivingSteps } from '../save/outlivingSteps';
import { SaveControls } from '../save/SaveControls';
import { browserDelivery, type Delivery } from '../save/delivery';
import { CommentExportControls } from '../comments/CommentExportControls';
import { useCommentExport } from '../comments/useCommentExport';
import { CompressControls } from '../compress/CompressControls';
import { compressBusy, useCompress } from '../compress/useCompress';
import { ExportImagesControls } from '../exportImages/ExportImagesControls';
import { exportBusy, useExportImages } from '../exportImages/useExportImages';
import { ExtractControls } from '../extract/ExtractControls';
import { SplitControls } from '../extract/SplitControls';
import { pageRunText } from '../extract/extractText';
import { extractBusy, useExtract } from '../extract/useExtract';
import { splitBusy, useSplit } from '../extract/useSplit';
import { FlattenControls } from '../flatten/FlattenControls';
import { flattenBusy, useFlatten } from '../flatten/useFlatten';
import { PrintControls } from '../print/PrintControls';
import { printBusy, usePrint } from '../print/usePrint';
import { usePrintKey } from '../print/usePrintKey';
import { CertificateControls } from '../certificate/CertificateControls';
import { certificateBusy, useCertificateSigning } from '../certificate/useCertificateSigning';
import { ProtectControls } from '../protect/ProtectControls';
import { protectBusy, useProtect } from '../protect/useProtect';
import { UnprotectControls } from '../protect/UnprotectControls';
import { unprotectBusy, useUnprotect } from '../protect/useUnprotect';
import { PropertiesControls } from '../properties/PropertiesControls';
import { propertiesBusy, useDocumentProperties } from '../properties/useDocumentProperties';
import { ContentClipContext, useClipStore } from '../content/clipStore';
import { TextFormatContext, useFormatStore } from '../content/formatStore';
import { RecentColorsContext, useRecentColorsStore } from '../annotations/recentColors';
import { SignatureContext, useSignatureStore } from '../annotations/signatureStore';
import { AnnotationVisibilityContext, useAnnotationVisibilityStore } from '../annotations/visibilityStore';
import { useContentGate } from '../content/useContentMode';
import { WatermarkControls } from '../watermark/WatermarkControls';
import { useWatermark, watermarkBusy } from '../watermark/useWatermark';
import { useSave } from '../save/useSave';
import type { SaveAsEvents } from '../save/useSaveAs';
import { tellHost } from '../save/tellHost';
import { StatusLine } from '../../ui/StatusLine';
import { useT } from '../../i18n/LocaleContext';
import type { ViewerMode } from '../viewer/DocumentViewer';
import { LayoutSlotsContext, type LayoutSlots } from './layoutSlots';
import { ModeTabs } from './ModeTabs';
import { DEFAULT_MODE, type EditorMode } from './modes';
import { useWorkspaceKeys } from './useWorkspaceKeys';
import { WorkspaceTools, type WorkspaceTool } from './WorkspaceTools';
import { OrganizeScreen } from '../organize/OrganizeScreen';
import { DocumentViewer } from '../viewer/DocumentViewer';
import { ReportCurrentPageContext } from '../viewer/CurrentPageContext';
import { PasswordDialog } from './PasswordDialog';
import { useDocument, type Activity, type OpenDocument, type PdfSource, type RecoveredDocument } from './useDocument';
import { EditorScopeContext, useEditorScope, type EventScope } from './editorScope';
import { useFileDrop } from './useFileDrop';
import { WorkspaceActiveContext } from './workspaceActive';

/** The screens of an open document. */
export type DocumentScreen = 'view' | 'organize';

/**
 * What `WorkspaceHandle.snapshot` found: what a host keeps as a crash-recovery
 * copy of the unsaved work, or why there is none to keep.
 */
export type WorkspaceSnapshot =
  /** No document is open, or it has no unsaved edits: any copy kept is stale. */
  | { readonly kind: 'clean' }
  /**
   * The document holds content from an encrypted PDF (the core's rule): its
   * bytes are never handed out for a copy the user did not ask for, which
   * would store them decrypted. Any copy kept must go.
   */
  | { readonly kind: 'protected' }
  /** Another document opened while the copy was being taken: try again later. */
  | { readonly kind: 'busy' }
  | {
      readonly kind: 'document';
      /** What Save would write now, every edit asked for so far applied. */
      readonly bytes: Uint8Array;
      readonly name: string;
      readonly pageCount: number;
      /** The file Save writes over, when the browser gave a handle. */
      readonly fileHandle?: WritableFileHandle;
      /** That file as the user opened it (or as the last save left it): reopen with it as `opened`. */
      readonly opened?: FileStamp;
      /** Whether `bytes` break a signature the file carries (see `RecoveredDocument`). */
      readonly breaksSignatures: boolean;
    };

/** What a host can ask of the workspace, besides what its own controls offer. */
export interface WorkspaceHandle {
  /**
   * Opens `source` as if the user had picked it (the editor shows how it
   * went). With `fileHandle` (a file the OS launched the app with), Save
   * writes back over that file, as it does over a picked one. `opened` is
   * the stamp of the file snapshot `source` reads, when the host read it
   * earlier: Save then calls a change made since a change on disk.
   * `recovered` says `source` is a crash-recovery copy (`snapshot`'s bytes):
   * the document opens with unsaved changes.
   */
  open(source: PdfSource, fileHandle?: WritableFileHandle, opened?: FileStamp, recovered?: RecoveredDocument): void;
  /**
   * What a crash-recovery copy of the open document would hold now, once the
   * edits asked for so far have landed (see `WorkspaceSnapshot`). The bytes
   * come from the engine's worker, handed over rather than copied. Rejects
   * when the engine fails.
   */
  snapshot(): Promise<WorkspaceSnapshot>;
  /** Saves the open document as the Save button does; nothing when none is open. */
  save(): void;
  /** Marks the open document unsaved: the file it was opened from no longer has it (another document was saved over it). */
  markUnsaved(): void;
  /**
   * Closes the open document, back to the intro. Edits not saved are lost:
   * the host asks first (`onDirtyChange` tells it there are some).
   */
  close(): void;
  /**
   * Shows the "Open PDF" picker, as a click on it does (call it from a
   * user's click: the browser shows a picker only then). What is picked
   * opens, or goes to `onOpenRequest`, as a pick from the button does.
   * Nothing without the picker (`filePicker={false}`, or inactive).
   */
  pick(): void;
}

/** An open that ended without a document, as `onOpenAbandoned` reports it. */
export interface AbandonedOpen {
  readonly name: string;
  /** Why it failed. */
  readonly message: string;
}

interface DocumentWorkspaceProps {
  readonly engine: Engine;
  /** The page shown while no document is open, built around the open action. */
  readonly intro: (action: ReactNode) => ReactNode;
  /**
   * The screen every document opens in, when the editor keeps its own mode
   * (no `mode`): Organize, or the viewer in its landing mode (Annotate).
   * `initialMode` says the mode itself, and wins.
   */
  readonly initialScreen?: DocumentScreen;
  /** The mode every document opens in, when the editor keeps its own mode (no `mode`). */
  readonly initialMode?: EditorMode;
  /**
   * The mode, when the host keeps it (a mode bar of its own, as apps/web's):
   * the editor then shows no mode switch, and asks for a change with
   * `onModeChange`. Default: the editor keeps it, and shows its own switch.
   */
  readonly mode?: EditorMode;
  /** Asked for a mode the editor needs (a tool opened in another mode), when the host keeps the mode. */
  readonly onModeChange?: (mode: EditorMode) => void;
  /**
   * Shown instead of the open action while documents cannot be opened yet
   * (the engine is still loading, or failed to). The workspace stays mounted
   * across that change, so the intro page does not remount and replay its
   * entrance animation.
   */
  readonly standIn?: ReactNode;
  /**
   * Which page events the editor takes. `'editor'` (the default, for a page
   * the editor shares with others): keys only with focus in the editor (or
   * after the user's last press or drop there), dropped PDFs only over it.
   * `'window'` (a page that is all editor): every key and drop on the window.
   * Either way only the editor's own dialogs hold its keys.
   */
  readonly eventScope?: EventScope;
  /** Whether the "Open PDF" picker is offered (default: yes). Dropping a PDF still opens it. */
  readonly filePicker?: boolean;
  /** Where a save goes. Default: over the opened file when the browser allows it, else a download. */
  readonly delivery?: Delivery;
  /**
   * Told whether the open document has edits the opened file does not have
   * (the "Unsaved changes." flag), and again on every change. A host uses it
   * to hold back whatever would lose them, such as reloading the page. A
   * comment's text not sent counts too; `edited` leaves it out: false, a
   * `snapshot` has nothing to keep.
   */
  readonly onDirtyChange?: (dirty: boolean, edited: boolean) => void;
  /**
   * Told after every edit the open document records (an edit, an undo, a
   * redo). A host that keeps a crash-recovery copy takes one (`snapshot`)
   * a little after the last.
   */
  readonly onEdit?: () => void;
  /**
   * Told once per document that opens (picked, dropped, or handed over with
   * `open`), after the engine has opened it. A host uses it to remember the
   * file, such as a Recent list keeping `fileHandle`.
   */
  readonly onOpened?: (opened: OpenedFile) => void;
  /**
   * Told when Save as has made the open document another file: from now on
   * that is its name and what Save writes over. The document, its id and its
   * edit history stay.
   */
  readonly onSavedAs?: (saved: OpenedFile) => void;
  /**
   * Told whenever this workspace replaces what a file has: after Save (or a
   * signature) wrote over it, and in Save as once it is chosen, before the
   * write, and again once written. A host with that file open in another
   * workspace marks that one unsaved (`markUnsaved`): its document is on disk
   * no more. Never waited for, and the save goes on if it fails.
   */
  readonly onFileWritten?: (file: WritableFileHandle) => void | Promise<void>;
  /**
   * Told which document is open, and again whenever that changes: an id
   * unique to each document opened in this workspace, or `null` once none is
   * (at first, and after `close`). A host app keys its page history on it;
   * the workspace itself never touches the page's history.
   */
  readonly onDocumentChange?: (id: number | null) => void;
  /**
   * For a host that keeps several workspaces, one per open document (apps/web's
   * document tabs): a PDF the user picks ("Open PDF") or drops is handed here
   * instead of opening in this workspace. The host opens it with `open`, in
   * this workspace or in another. Default: it opens here, in place of the
   * open document.
   */
  readonly onOpenRequest?: (source: PdfSource, fileHandle?: WritableFileHandle) => void;
  /**
   * Told when an open ends without opening: the password prompt was
   * cancelled (`null`), or the open failed (its file name and reason, which
   * the workspace shows too). The document on screen, if any, stays. A host
   * that opened a workspace for one file uses it to close that workspace again.
   */
  readonly onOpenAbandoned?: (failure: AbandonedOpen | null) => void;
  /**
   * Whether this workspace is the one on screen (default: yes). An inactive
   * one is hidden and inert, takes no key and no drop, offers no picker and
   * keeps no page bitmaps; everything else (the document, its edit history,
   * scroll, zoom, screen and panels) stays as it is, and its pages draw again
   * once it is active. For a host showing one of several workspaces at a time.
   */
  readonly active?: boolean;
  readonly ref?: Ref<WorkspaceHandle>;
}

/** A document that has just opened, as `onOpened` reports it. */
export interface OpenedFile {
  readonly name: string;
  readonly pageCount: number;
  /** The handle Save writes back over, when the browser gave one (Chromium's picker, drop, or a host's `open`). */
  readonly fileHandle: WritableFileHandle | undefined;
}

export function DocumentWorkspace({
  engine,
  intro,
  initialScreen = 'view',
  initialMode,
  mode: hostMode,
  onModeChange,
  standIn,
  eventScope,
  filePicker = true,
  delivery,
  onDirtyChange,
  onEdit,
  onOpened,
  onSavedAs,
  onFileWritten,
  onDocumentChange,
  onOpenRequest,
  onOpenAbandoned,
  active = true,
  ref,
}: DocumentWorkspaceProps) {
  const { state, open, close, submitPassword, cancelPassword, revise, becomeFile, nameSources, keepStampImage, pageCountNow, landed } =
    useDocument(engine);
  const { document, activity } = state;
  const t = useT();
  const openingMode: EditorMode = initialMode ?? (initialScreen === 'organize' ? 'organize' : DEFAULT_MODE);
  const [ownMode, setOwnMode] = useState<EditorMode>(openingMode);
  const [modeFor, setModeFor] = useState(document?.generation);
  // Every document opens in the initial mode (adjusting state while rendering).
  if (modeFor !== document?.generation) {
    setModeFor(document?.generation);
    setOwnMode(openingMode);
  }
  const mode = hostMode ?? ownMode;
  const changeMode = useCallback(
    (next: EditorMode) => (onModeChange ? onModeChange(next) : setOwnMode(next)),
    [onModeChange],
  );
  const screen: DocumentScreen = mode === 'organize' ? 'organize' : 'view';
  const busy = activity.kind === 'opening' || activity.kind === 'password';
  const { rootRef, scope } = useEditorScope(eventScope, active);
  // A pick or a drop opens here, unless the host places it (document tabs).
  const requestOpen = useCallback(
    (source: PdfSource, fileHandle?: WritableFileHandle) =>
      onOpenRequest ? onOpenRequest(source, fileHandle) : open(source, fileHandle),
    [onOpenRequest, open],
  );
  const dragging = useFileDrop(requestOpen, !busy && standIn === undefined && active, scope);
  // An open that ends without a document: failed, or its password prompt
  // cancelled (the prompt gone, the same document, if any, still on screen).
  const reportAbandoned = useRef(onOpenAbandoned);
  useEffect(() => {
    reportAbandoned.current = onOpenAbandoned;
  }, [onOpenAbandoned]);
  const before = useRef({ activity, generation: document?.generation });
  useEffect(() => {
    const previous = before.current;
    before.current = { activity, generation: document?.generation };
    if (activity === previous.activity) return;
    if (activity.kind === 'failed') {
      reportAbandoned.current?.({ name: activity.name, message: activity.message });
    } else if (activity.kind === 'idle' && previous.activity.kind === 'password' && document?.generation === previous.generation) {
      reportAbandoned.current?.(null);
    }
  }, [activity, document?.generation]);
  // Owned here, above the viewer, so editing screens inside it can flag edits.
  // Every save goes through `out`: a file written over is told to the host.
  const reportWritten = useRef(onFileWritten);
  useEffect(() => {
    reportWritten.current = onFileWritten;
  }, [onFileWritten]);
  const fileWritten = useCallback((file: WritableFileHandle) => tellHost(() => reportWritten.current?.(file)), []);
  const out = useMemo<Delivery>(() => {
    const to = delivery ?? browserDelivery;
    return {
      prepare: (...asked) => to.prepare(...asked),
      ...(to.chooseFile ? { chooseFile: (...asked) => to.chooseFile!(...asked) } : {}),
      deliver: async (request) => {
        const outcome = await to.deliver(request);
        const { destination } = request;
        if (outcome.how === 'wrote' && destination.kind === 'overwrite' && destination.handle) {
          fileWritten(destination.handle);
        }
        return outcome;
      },
    };
  }, [delivery, fileWritten]);
  const activeNow = useRef(active);
  useEffect(() => {
    activeNow.current = active;
  }, [active]);
  // Save as makes the open document the file it wrote.
  const saveAsEvents: SaveAsEvents = {
    shown: () => activeNow.current,
    taken: fileWritten,
    saved: (fileHandle) => {
      if (!document) return;
      fileWritten(fileHandle);
      becomeFile(document.handle, fileHandle);
      tellHost(() => onSavedAs?.({ name: fileHandle.name, pageCount: pageCountNow(), fileHandle }));
    },
  };
  const save = useSave(engine, document, out, onEdit, saveAsEvents);
  const { dirty, unsaved } = save;
  useEffect(() => {
    onDirtyChange?.(unsaved, dirty);
  }, [unsaved, dirty, onDirtyChange]);
  // What `snapshot` reads, as of the last render: it runs outside React.
  const latest = useRef<{ document: OpenDocument | null; dirty: boolean }>({ document, dirty });
  useEffect(() => {
    latest.current = { document, dirty };
  }, [document, dirty]);
  // Once per opened document: a new callback, or an edit, is not a new document.
  const reportOpened = useRef(onOpened);
  useEffect(() => {
    reportOpened.current = onOpened;
  }, [onOpened]);
  const reportedFor = useRef<number | undefined>(undefined);
  useEffect(() => {
    if (!document || reportedFor.current === document.generation) return;
    reportedFor.current = document.generation;
    reportOpened.current?.({ name: document.name, pageCount: document.info.pageCount, fileHandle: document.fileHandle });
  }, [document]);
  const documentId = document?.generation ?? null;
  useEffect(() => {
    onDocumentChange?.(documentId);
  }, [documentId, onDocumentChange]);
  const outliving = useOutlivingSteps(save.waitForEdits, document?.handle ?? null, landed);
  // The content clipboard's clip is the session's: it outlives each document's viewer.
  // Inside an `EditorSession` the session is the host's, shared with its other workspaces.
  const ownClips = useClipStore();
  const clips = useContext(ContentClipContext) ?? ownClips;
  // So does the last copied text format.
  const ownFormats = useFormatStore();
  const formats = useContext(TextFormatContext) ?? ownFormats;
  // The last drawn signature, kept across documents for "Use last signature" (memory only).
  const ownSignatures = useSignatureStore();
  const signatures = useContext(SignatureContext) ?? ownSignatures;
  // Whether the pages show annotations: kept over a trip to Organize and to the next document.
  const ownVisibility = useAnnotationVisibilityStore();
  const visibility = useContext(AnnotationVisibilityContext) ?? ownVisibility;
  const ownRecentColors = useRecentColorsStore();
  const recentColors = useContext(RecentColorsContext) ?? ownRecentColors;
  // A compressed copy goes where saves go (a download, or the host's onSave)
  // and waits for the same queued edits.
  const compress = useCompress(engine, document, out, save.settleEdits);
  // So does a copy with its annotations flattened.
  const flatten = useFlatten(engine, document, out, save.settleEdits);
  // The page the viewer last showed: Export images' "Current page", in either screen.
  const currentPage = useRef(0);
  const reportCurrentPage = useCallback((pageIndex: number) => void (currentPage.current = pageIndex), []);
  const readCurrentPage = useCallback(() => currentPage.current, []);
  // A new document starts on its first page, until its viewer says otherwise.
  useEffect(() => {
    currentPage.current = 0;
  }, [document?.generation]);
  // Every dialog a tool opens hands the focus back to the button it was opened with.
  const toolsButton = useRef<HTMLButtonElement | null>(null);
  const noteTrigger = useCallback((button: HTMLButtonElement) => void (toolsButton.current = button), []);
  // Page images go where a compressed copy goes, after the same queued edits.
  const exportImages = useExportImages(engine, document, out, save.settleEdits, readCurrentPage);
  // Print draws what a save would write, after the same queued edits, into a
  // frame inside the editor (never elsewhere on a host's page). Ctrl/⌘+P
  // prints it too while the key is the editor's. A document that withholds
  // printing keeps Print off with its reason; the key is still taken there
  // (Print says why), so the browser does not print the pages on screen.
  const frameHost = useCallback(() => rootRef.current, [rootRef]);
  const print = usePrint(engine, document, { settleEdits: save.settleEdits, frameHost });
  const startPrint = print.print;
  usePrintKey(document ? () => void startPrint() : null, scope);
  // A protected copy goes where a compressed one goes, after the same queued edits.
  const protect = useProtect(engine, document, out, save.settleEdits);
  // So does a copy without the password.
  const unprotect = useUnprotect(engine, document, out, save.settleEdits);
  // An extracted PDF and a split's parts go there too, after the same queued edits.
  const extract = useExtract(engine, document, out, save.settleEdits, pageCountNow);
  const split = useSplit(engine, document, out, save.settleEdits, pageCountNow);
  // So does a summary of the comments.
  const commentExport = useCommentExport(engine, document, out, save.settleEdits);
  // A properties change is an edit: it waits for the queued ones, joins the
  // history, marks the document dirty and is waited for by Save.
  const properties = useDocumentProperties(engine, document, {
    settleEdits: save.settleEdits,
    waitForEdits: save.waitForEdits,
    onEdited: revise,
    markDirty: save.markDirty,
  });
  // A watermark is an edit too, on the pages the reader picks.
  const watermark = useWatermark(engine, document, {
    settleEdits: save.settleEdits,
    waitForEdits: save.waitForEdits,
    onEdited: revise,
    markDirty: save.markDirty,
    currentPage: readCurrentPage,
    pageCountNow,
  });
  // "Edit content" is the Edit mode's own: on as the mode is entered, off
  // with its Done (the mode stays, its button turns it on again). The gate
  // is asked once per document: a refused one keeps the button, off, with
  // the core's sentence. A new document, or another mode, turns it off.
  const contentGate = useContentGate(engine, document?.handle ?? null);
  const [contentOffFor, setContentOffFor] = useState<number | null>(null);
  const [contentMode, setContentMode] = useState(mode);
  if (contentMode !== mode) {
    setContentMode(mode);
    if (mode === 'edit') setContentOffFor(null);
  }
  const contentEditing =
    mode === 'edit' && contentOffFor !== document?.generation && document !== null && contentGate.status === 'allowed';
  const toggleContentEditing = useCallback(() => {
    setContentOffFor(contentEditing ? (document?.generation ?? null) : null);
  }, [contentEditing, document?.generation]);
  const endContentEditing = useCallback(() => {
    setContentOffFor(document?.generation ?? null);
    // Back on its toggle in the Edit tools, whether it was pressed or the mode turned it on.
    rootRef.current?.querySelector<HTMLButtonElement>('[data-tool="edit-content"]')?.focus({ preventScroll: true });
  }, [document?.generation, rootRef]);
  // The signature pad (T-269) is opened from Sign's tools. It belongs to the
  // document it was opened on, in the viewer.
  const [signingFor, setSigningFor] = useState<number | null>(null);
  const signing = signingFor === document?.generation && screen === 'view';
  const startSigning = useCallback(() => {
    if (mode === 'organize') changeMode('sign');
    setSigningFor(document?.generation ?? null);
  }, [document?.generation, mode, changeMode]);
  const endSigning = useCallback(() => {
    setSigningFor(null);
    toolsButton.current?.focus({ preventScroll: true });
  }, []);
  // Signing with a certificate (T-277) goes where Save goes, after the same
  // queued edits, and the signed file is then the document: reopened in
  // place, clean, over the file it was written to (if it was).
  const reopenSigned = useCallback(
    (name: string, bytes: Uint8Array, fileHandle?: WritableFileHandle) =>
      open({ name, arrayBuffer: async () => bytes.slice().buffer }, fileHandle),
    [open],
  );
  const certificate = useCertificateSigning(engine, document, out, {
    settleEdits: save.settleEdits,
    steps: outliving,
    reopen: reopenSigned,
  });
  // Its placement is a click on a page of the viewer, with nothing else armed.
  const placingCertificate = certificate.activity.kind === 'placing';
  const { place: placeCertificate, cancelPlacing: cancelCertificate } = certificate;
  const certificatePlacement = useMemo(
    () => ({ onPlace: (pageKey: string, rect: PageRect) => void placeCertificate(pageKey, rect), onCancel: cancelCertificate }),
    [placeCertificate, cancelCertificate],
  );
  useEffect(() => {
    if (!placingCertificate) return;
    if (mode === 'organize' || mode === 'edit') changeMode('sign');
    setSigningFor(null);
  }, [placingCertificate, mode, changeMode]);
  const pageToolsBusy = extractBusy(extract.activity) || splitBusy(split.activity);
  const openExtract = extract.open;
  const openSplit = split.open;
  const pageTools = useMemo(
    () => ({
      busy: pageToolsBusy,
      extract: (pages: { readonly from: number; readonly count: number }) => void openExtract(pageRunText(pages)),
      split: () => void openSplit(),
    }),
    [pageToolsBusy, openExtract, openSplit],
  );
  const openOrganize = useCallback(() => changeMode('organize'), [changeMode]);
  const settleQueued = save.settleQueued;
  const snapshot = useCallback(async (): Promise<WorkspaceSnapshot> => {
    const taken = latest.current.document;
    if (!taken) return { kind: 'clean' };
    const still = () => latest.current.document?.generation === taken.generation;
    // The edits asked for so far go in, as they do for a save; a field being
    // typed in is left alone, since the user asked for nothing.
    await settleQueued();
    if (!still()) return { kind: 'busy' };
    if (!latest.current.dirty) return { kind: 'clean' };
    try {
      if (await engine.holdsEncryptedContent(taken.handle)) return { kind: 'protected' };
      let breaksSignatures = taken.recovered?.breaksSignatures ?? false;
      let bytes: Uint8Array;
      try {
        bytes = await engine.saveToBytes(taken.handle, false);
      } catch (error) {
        if (errorKind(error) !== SIGNATURES_WOULD_BE_INVALIDATED) throw error;
        // The copy is the user's work as it stands; the reopened copy asks before writing over the signed file.
        bytes = await engine.saveToBytes(taken.handle, true);
        breaksSignatures = true;
      }
      if (!still()) return { kind: 'busy' };
      const opened = taken.fileHandle ? ((await recordedFileStamp(taken.fileHandle)) ?? undefined) : undefined;
      return { kind: 'document', bytes, name: taken.name, pageCount: pageCountNow(), fileHandle: taken.fileHandle, opened, breaksSignatures };
    } catch (error) {
      // Closed (or replaced) while the engine worked: nothing to say about it.
      if (!still()) return { kind: 'busy' };
      throw error;
    }
  }, [engine, settleQueued, pageCountNow]);
  const pick = useCallback(() => rootRef.current?.querySelector<HTMLInputElement>('.file-picker input[type="file"]')?.click(), [rootRef]);
  useImperativeHandle(
    ref,
    () => ({
      open: (source, fileHandle, opened, recovered) => open(source, fileHandle, opened, recovered),
      snapshot,
      save: save.save,
      markUnsaved: save.markDirty,
      close,
      pick,
    }),
    [open, snapshot, save.save, save.markDirty, close, pick],
  );

  useWorkspaceKeys(
    {
      save: document ? save.save : null,
      saveAs: save.saveAs && (document ? save.saveAs : null),
      open: filePicker && !busy && standIn === undefined ? pick : null,
    },
    scope,
    active,
  );
  // The bars' slots the open screen fills (see layoutSlots.ts): state, so the
  // screen renders into them once they are mounted.
  const [toolbarSlot, setToolbarSlot] = useState<HTMLElement | null>(null);
  const [statusSlot, setStatusSlot] = useState<HTMLElement | null>(null);
  const slots = useMemo<LayoutSlots>(() => ({ toolbar: toolbarSlot, status: statusSlot }), [toolbarSlot, statusSlot]);

  // The workspace's own tools in each viewer mode's panel (see WorkspaceTools).
  const modeTools = (which: ViewerMode): readonly WorkspaceTool[] => {
    if (!document) return [];
    switch (which) {
      case 'edit':
        return [
          {
            id: 'edit-content',
            label: t('document.toolEditContent'),
            icon: 'edit',
            pressed: contentEditing,
            disabled: contentGate.status !== 'allowed',
            description: contentGate.status === 'refused' ? contentGate.reason : undefined,
            onSelect: toggleContentEditing,
          },
        ];
      case 'annotate':
        return [];
      case 'sign':
        return [
          {
            id: 'draw-signature',
            label: t('document.toolDrawSignature'),
            icon: 'sign',
            disabled: !document.info.annotationEditingAllowed,
            // Why it is off: the stamp it makes is an annotation.
            description: document.info.annotationEditingAllowed ? undefined : t('document.signingNotAllowed'),
            onSelect: startSigning,
          },
          {
            id: 'sign-certificate',
            label: t('document.toolSignCertificate'),
            icon: 'protect',
            disabled: certificateBusy(certificate.activity),
            onSelect: () => void certificate.open(),
          },
        ];
      case 'protect':
        return [
          { id: 'protect', label: t('document.toolProtect'), icon: 'protect', disabled: protectBusy(protect.activity), onSelect: () => void protect.open() },
          {
            id: 'unprotect',
            label: t('document.toolUnprotect'),
            icon: 'protect',
            disabled: unprotectBusy(unprotect.activity),
            onSelect: () => void unprotect.open(),
          },
          { id: 'compress', label: t('document.toolCompress'), icon: 'compress', disabled: compressBusy(compress.activity), onSelect: () => void compress.open() },
          { id: 'flatten', label: t('document.toolFlatten'), icon: 'annotate', disabled: flattenBusy(flatten.activity), onSelect: () => void flatten.open() },
          { id: 'watermark', label: t('document.toolWatermark'), icon: 'sample', disabled: watermarkBusy(watermark.activity), onSelect: () => void watermark.open() },
          {
            id: 'export-images',
            label: t('document.toolExportImages'),
            icon: 'export-images',
            disabled: exportBusy(exportImages.activity),
            onSelect: () => void exportImages.open(),
          },
          {
            id: 'print',
            label: t('document.toolPrint'),
            icon: 'print',
            disabled: !document.info.printAllowed || printBusy(print.activity),
            description: document.info.printAllowed ? undefined : t('document.printNotPermitted'),
            onSelect: () => void print.print(),
          },
          {
            id: 'properties',
            label: t('document.toolProperties'),
            icon: 'files',
            disabled: propertiesBusy(properties.activity),
            onSelect: () => void properties.open(),
          },
        ];
    }
  };

  // A hidden workspace offers no picker: the one on screen has it.
  const picker = filePicker && active && (
    <FilePicker
      label={t('document.openPdf')}
      accept="application/pdf,.pdf"
      onPick={requestOpen}
      pick={canPickWithHandle() ? pickPdfWithHandle : undefined}
      disabled={busy}
    />
  );

  return (
    // `vitela` is the root class the editor's stylesheet is scoped to.
    <div
      ref={rootRef}
      className={active ? 'vitela workspace' : 'vitela workspace workspace--inactive'}
      inert={!active}
      data-active={active}
    >
      <WorkspaceActiveContext.Provider value={active}>
        <EditorScopeContext.Provider value={scope}>
          {document && !hostMode && <ModeTabs current={mode} onChange={changeMode} />}
          {document ? (
            <div className="workspace__bar" role="toolbar" aria-label={t('document.toolbar')}>
              {picker}
              <SaveControls session={save} documentName={document.name} />
              {/* The screen's own controls (see layoutSlots.ts). */}
              <div ref={setToolbarSlot} className="workspace__screen-tools" />
              {/* Opened from the tools panel: here are their status lines and dialogs. */}
              <CompressControls session={compress} documentName={document.name} trigger={toolsButton} />
              <FlattenControls session={flatten} trigger={toolsButton} />
              <ExportImagesControls session={exportImages} trigger={toolsButton} />
              <PrintControls session={print} />
              <ProtectControls session={protect} documentName={document.name} trigger={toolsButton} />
              <UnprotectControls session={unprotect} documentName={document.name} trigger={toolsButton} />
              <CertificateControls session={certificate} documentName={document.name} pendingEdits={dirty} trigger={toolsButton} />
              <WatermarkControls session={watermark} trigger={toolsButton} />
              <PropertiesControls session={properties} trigger={toolsButton} />
              {/* Extract and Split are opened from Organize (Extract from a page's menu too): here are their status lines and dialogs. */}
              <ExtractControls session={extract} pageCount={document.info.pageCount} />
              <SplitControls session={split} pageCount={document.info.pageCount} />
              {/* Opened from the comments panel. */}
              <CommentExportControls session={commentExport} />
            </div>
          ) : (
            intro(
              standIn ?? (
                <>
                  {picker}
                  <ActivityLine activity={activity} />
                </>
              ),
            )
          )}
          {document && (
            <MarkDirtyContext.Provider value={save.markDirty}>
              <SaveWaitsForEditsContext.Provider value={save.waitForEdits}>
                <SaveSendsTextContext.Provider value={save.sendWithSave}>
                <OutlivingStepsContext.Provider value={outliving}>
                <ContentClipContext.Provider value={clips}>
                  <TextFormatContext.Provider value={formats}>
                    <SignatureContext.Provider value={signatures}>
                      <AnnotationVisibilityContext.Provider value={visibility}>
                        <RecentColorsContext.Provider value={recentColors}>
                          <LayoutSlotsContext.Provider value={slots}>
                            {/* Each screen mounts afresh on a switch: the viewer then lays out the pages as they are now. */}
                            {screen === 'view' ? (
                              <ReportCurrentPageContext.Provider value={reportCurrentPage}>
                                <DocumentViewer
                                  key={document.generation}
                                  engine={engine}
                                  document={document}
                                  onEdited={revise}
                                  onStampImage={keepStampImage}
                                  contentEditing={contentEditing}
                                  onContentEditingEnd={endContentEditing}
                                  signing={signing}
                                  onSigningEnd={endSigning}
                                  certificatePlacement={placingCertificate ? certificatePlacement : null}
                                  commentExport={commentExport}
                                  mode={mode as ViewerMode}
                                  pageTools={pageTools}
                                  onOrganize={openOrganize}
                                  tools={
                                    <WorkspaceTools
                                      mode={mode as ViewerMode}
                                      tools={modeTools(mode as ViewerMode)}
                                      onTrigger={noteTrigger}
                                      hint={mode === 'edit' && contentEditing ? t('document.editContentHint') : undefined}
                                    />
                                  }
                                />
                              </ReportCurrentPageContext.Provider>
                            ) : (
                              <OrganizeScreen
                                key={document.generation}
                                engine={engine}
                                document={document}
                                onEdited={revise}
                                onSourcesNamed={nameSources}
                                pageTools={pageTools}
                              />
                            )}
                          </LayoutSlotsContext.Provider>
                        </RecentColorsContext.Provider>
                      </AnnotationVisibilityContext.Provider>
                    </SignatureContext.Provider>
                  </TextFormatContext.Provider>
                </ContentClipContext.Provider>
                </OutlivingStepsContext.Provider>
                </SaveSendsTextContext.Provider>
              </SaveWaitsForEditsContext.Provider>
            </MarkDirtyContext.Provider>
          )}
          {document && (
            <footer className="workspace__status" aria-label={t('document.statusBar')}>
              <ActivityLine activity={activity} />
              {activity.kind === 'idle' && (
                <StatusLine>{t('document.status', { name: document.name, count: document.info.pageCount })}</StatusLine>
              )}
              <span ref={setStatusSlot} className="workspace__status-screen" />
            </footer>
          )}
          {activity.kind === 'password' && (
            <PasswordDialog
              name={activity.name}
              wrong={activity.wrong}
              checking={activity.checking}
              onSubmit={submitPassword}
              onCancel={cancelPassword}
            />
          )}
          {dragging && (
            <div className="drop-hint" aria-hidden="true">
              {/* Organize takes the dropped files in (see OrganizeScreen). */}
              {document && screen === 'organize' ? t('document.dropToAdd') : t('document.dropToOpen')}
            </div>
          )}
        </EditorScopeContext.Provider>
      </WorkspaceActiveContext.Provider>
    </div>
  );
}

function ActivityLine({ activity }: { readonly activity: Activity }) {
  const t = useT();
  switch (activity.kind) {
    case 'opening':
      return <StatusLine>{t('document.opening', { name: activity.name })}</StatusLine>;
    case 'failed':
      return <StatusLine tone="error">{t('document.openFailed', { name: activity.name, reason: activity.message })}</StatusLine>;
    default:
      return null;
  }
}
