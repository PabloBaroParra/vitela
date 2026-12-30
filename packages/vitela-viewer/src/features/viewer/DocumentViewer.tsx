// Container: the open document as one vertically scrolling, virtualized
// column of pages, with zoom, search, text selection (and the toolbar
// floating by it, and its right-click menu), the session's
// annotations, markup over the selection, the drawing tools, image stamps
// (picked, dropped on a page or pasted) and drawn signatures, selecting and editing
// an annotation, hiding every annotation to read without them, going from
// one annotation to the next, the comments,
// the digital signatures and the certificates trusted to vouch for their
// signers, filling in form fields and creating, moving, resizing, renaming and
// deleting them (armed from the forms panel: the next click on a page places
// or moves the field), a page's own right-click menu (turn, duplicate, delete
// it…), undo/redo, and the "Edit content" mode (outline and
// select a text run, an image or a shape, or several at once; retype, move,
// restyle and delete a run; move, resize, replace and delete an image, or
// insert one; move and delete several together; copy, cut and paste them
// across pages and documents; duplicate them in place). Only pages within a viewport of the visible
// area are mounted (and so rendered); the rest are empty space.

import { useCallback, useContext, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import type { Annotation, DocumentHandle, EditedDocument, Engine, MarkupKind, PageRect, Rgb } from '@vitela/core';
import { AnnotationDialog } from '../annotations/AnnotationDialog';
import { AnnotationToolbar } from '../annotations/AnnotationToolbar';
import { AnnotationsHiddenNotice, AnnotationsToggle } from '../annotations/AnnotationVisibilityControls';
import { DraftDialog } from '../annotations/DraftDialog';
import { DrawToolbar } from '../annotations/DrawToolbar';
import { SignatureDialog } from '../annotations/SignatureDialog';
import { useSelectedLook } from '../annotations/useSelectedLook';
import { useRecentColors } from '../annotations/recentColors';
import { useAnnotationEditing } from '../annotations/useAnnotationEditing';
import { pageKey, useAnnotationEdits } from '../annotations/useAnnotationEdits';
import { useDuplicateKey } from '../annotations/useDuplicateKey';
import { useDrawing } from '../annotations/useDrawing';
import { useSignature } from '../annotations/useSignature';
import { useStamps } from '../annotations/useStamps';
import { useAnnotationVisibility } from '../annotations/visibilityStore';
import { signatureBox } from '../certificate/certificateText';
import { CommentsPanel } from '../comments/CommentsPanel';
import { NavigationToolbar } from '../comments/NavigationToolbar';
import { NoteDialog, type ReadableNote } from '../comments/NoteDialog';
import { commentEntries } from '../comments/stops';
import { ContentOverlay, ContentToolbar, useContentEditing } from '../content/ContentEditing';
import { holds, itemAt } from '../content/contentModel';
import { useCommentActions } from '../comments/useCommentActions';
import { useAnnotationNavigation } from '../comments/useAnnotationNavigation';
import { useCommentFilter } from '../comments/useCommentFilter';
import { useComments } from '../comments/useComments';
import { commentExportBusy, type CommentExportSession } from '../comments/useCommentExport';
import { EditorScopeContext } from '../document/editorScope';
import { WorkspaceActiveContext } from '../document/workspaceActive';
import type { OpenDocument } from '../document/useDocument';
import { FormsPanel } from '../forms/FormsPanel';
import type { FieldPlacementInput } from '../forms/FieldPlacementLayer';
import { FormsToggle } from '../forms/FormsToggle';
import { useForms } from '../forms/useForms';
import { middleSeen } from '../paste/pastedPicture';
import { PageMenu, type PageMenuDoors } from '../pageMenu/PageMenu';
import { usePageMenu } from '../pageMenu/usePageMenu';
import { usePageSteps } from '../pageMenu/usePageSteps';
import { usePastePicture } from '../paste/usePastePicture';
import { useMarkDirty } from '../save/MarkDirtyContext';
import { currentHit, hitsByPage, hitsOf } from '../search/searchState';
import { useFind } from '../search/useFind';
import { useSearch } from '../search/useSearch';
import { Signatures } from '../signatures/Signatures';
import { SignaturesToggle } from '../signatures/SignaturesToggle';
import { SelectionMenu } from '../text/SelectionMenu';
import { SelectionToolbar } from '../text/SelectionToolbar';
import { TextToolbar } from '../text/TextToolbar';
import { useCopy } from '../text/useCopy';
import { useSelectionMenu } from '../text/useSelectionMenu';
import { useSelectionToolbar } from '../text/useSelectionToolbar';
import { useTextSelection } from '../text/useTextSelection';
import { HistoryControls } from './HistoryControls';
import { CSS_PX_PER_PT, layoutPages, visiblePages } from './layout';
import { PageSlot, type DrawingInput } from './PageSlot';
import { pageSizeMm } from './pageSize';
import { renderDpi } from './renderDpi';
import { keepAcross } from './reveal';
import { useCurrentPage } from './useCurrentPage';
import { useReveal } from './useReveal';
import { useRevealMatch } from './useRevealMatch';
import { useScrollMetrics } from './useScrollMetrics';
import { useSettled } from './useSettled';
import { useUndoKeys } from './useUndoKeys';
import { useKeepFit, useViewerZoom } from './useViewerZoom';
import { useZoomKeys } from './useZoomKeys';
import { ZoomControls } from './ZoomControls';
import { ReportCurrentPageContext } from './CurrentPageContext';
import { useT } from '../../i18n/LocaleContext';
import { Icon } from '../../ui/Icon';
import { useLayoutSlots } from '../document/layoutSlots';
import { MODE_LABELS, type EditorMode } from '../document/modes';
import { PageRail } from './PageRail';
import { ResizeHandle } from './ResizeHandle';
import { useSideColumns } from './useSideColumns';

/** How long a zoom must hold still before pages re-render at its DPI. */
const RENDER_SETTLE_MS = 150;

/** The annotation toolbar over the foot of the pages, at two rows, in CSS px. */
const ANNOTATION_TOOLBAR_ROOM = 112;

/** Room kept around a page gone to, in CSS px. */
const PAGE_MARGIN = 16;

const NO_ANNOTATIONS: readonly Annotation[] = [];

/** What sits in the tools panel under the mode's tools, one at a time. */
type SidePanel = 'comments' | 'forms' | 'signatures' | null;

/** The modes the viewer shows (Organize is a screen of its own). */
export type ViewerMode = Exclude<EditorMode, 'organize'>;

/** The mode whose tools panel each side panel belongs to. */
const PANEL_MODE: Readonly<Record<Exclude<SidePanel, null>, ViewerMode>> = {
  comments: 'annotate',
  forms: 'sign',
  signatures: 'sign',
};

interface DocumentViewerProps extends PageMenuDoors {
  readonly engine: Engine;
  readonly document: OpenDocument;
  /**
   * Hands the edited document to the workspace; `false` when that document
   * is no longer the one on screen (then it is not marked dirty either).
   */
  readonly onEdited: (handle: DocumentHandle, edited: EditedDocument) => boolean;
  /**
   * Keeps the image of stamp `id` with the document (the engine hands none
   * back), so it is drawn again after a redo or when the viewer remounts.
   */
  readonly onStampImage: (handle: DocumentHandle, id: number, href: string) => void;
  /** Whether the "Edit content" mode is on (turned on from the workspace's Tools menu, already gated). */
  readonly contentEditing?: boolean;
  /** Turns the mode off: its Done button. */
  readonly onContentEditingEnd?: () => void;
  /** Whether the signature pad is open (opened from the workspace's Tools menu). */
  readonly signing?: boolean;
  /** Closes the signature pad: Use, Use last signature or Cancel. */
  readonly onSigningEnd?: () => void;
  /**
   * A certificate is unlocked (from the workspace's Tools menu): the next
   * click on a page places its visible signature there, Escape lets it go.
   */
  readonly certificatePlacement?: CertificatePlacement | null;
  /** Export summary, offered in the comments panel; the workspace shows how it went. */
  readonly commentExport?: CommentExportSession;
  /** Which mode's tools the tools panel shows (default: Annotate). */
  readonly mode?: ViewerMode;
  /** The workspace's own tools for the mode, shown at the head of the tools panel. */
  readonly tools?: ReactNode;
}

/** Where a click places a certificate signature, and how its placement is cancelled. */
export interface CertificatePlacement {
  /** `pageKey`: what page it was on, and how it was turned (see `pageKey`). */
  readonly onPlace: (pageKey: string, rect: PageRect) => void;
  readonly onCancel: () => void;
}

const NOTHING = () => {};

/** The heading of the tools panel in each mode. */
const PANEL_TITLES = {
  edit: 'document.panelEdit',
  annotate: 'document.panelAnnotate',
  sign: 'document.panelSign',
  protect: 'document.panelProtect',
} as const satisfies Readonly<Record<ViewerMode, string>>;

export function DocumentViewer({
  engine,
  document,
  onEdited,
  onStampImage,
  contentEditing = false,
  onContentEditingEnd = NOTHING,
  signing = false,
  onSigningEnd = NOTHING,
  certificatePlacement = null,
  commentExport,
  mode = 'annotate',
  tools,
  pageTools,
  onOrganize,
}: DocumentViewerProps) {
  const t = useT();
  const layoutSlots = useLayoutSlots();
  const sides = useSideColumns();
  const railId = useId();
  const toolsPanelId = useId();
  const scroller = useRef<HTMLDivElement>(null);
  const { pages, pageIds } = document.info;
  // Zoom first: its layout effect must scroll before the metrics re-read.
  const { zoom, fit, pendingScroll, zoomTo, stepIn, stepOut, fitTo, refit, jumped } = useViewerZoom(scroller, pages);
  const metrics = useScrollMetrics(scroller);
  useKeepFit(refit, metrics, pages);
  const renderZoom = useSettled(zoom, RENDER_SETTLE_MS);
  const pixelRatio = typeof window === 'undefined' ? 1 : window.devicePixelRatio || 1;
  const scale = CSS_PX_PER_PT * zoom;

  // Known at open; an engine refusal (`TextExtractionDenied`) also turns
  // every text feature off, whatever the open said.
  const [textAllowed, setTextAllowed] = useState(document.info.textExtractionAllowed);
  const denyText = useCallback(() => setTextAllowed(false), []);
  const search = useSearch(engine, document.handle, denyText);
  // What sits at each position: an undo or redo of a page edit (made in
  // Organize) puts other pages there, so their bitmaps, search matches and
  // the selection no longer fit.
  const pageKeys = useMemo(() => pages.map((_, index) => pageKey({ pages, pageIds }, index)), [pages, pageIds]);
  // Read through a ref: a selection records the page on screen at its press.
  const shownKeys = useRef(pageKeys);
  useLayoutEffect(() => {
    shownKeys.current = pageKeys;
  });
  const keyOf = useCallback((index: number) => shownKeys.current[index] ?? String(index), []);
  const { selection, settled, input, clear: clearSelection } = useTextSelection(engine, document.handle, denyText, keyOf);
  const scope = useContext(EditorScopeContext);
  const copy = useCopy(textAllowed ? (selection?.text ?? null) : null, scope);
  const find = useFind(search, selection?.text, textAllowed, scope);

  const markDirty = useMarkDirty();
  const { handle } = document;
  const report = useCallback(
    (edited: EditedDocument) => {
      if (onEdited(handle, edited)) markDirty();
    },
    [onEdited, handle, markDirty],
  );
  const editing = useAnnotationEdits(engine, document, report);
  /** What a stamp landing late leaves alone: something else has the pointer, or text is selected. */
  const inUse = useRef<{ taken: boolean; text: typeof selection }>({ taken: false, text: null });
  // Read through a ref: a markup's end must see the selection shown then.
  const shownSelection = useRef(selection);
  useLayoutEffect(() => {
    shownSelection.current = selection;
  });
  // Off while any step runs: an undo may be putting another page here.
  const canMark = !!selection && !editing.pending;

  // An armed tool takes the pointer from text selection, and drops the selection.
  const shownPages = useRef(pages);
  useLayoutEffect(() => {
    shownPages.current = pages;
  });
  const rotationOf = useCallback((index: number) => shownPages.current[index]?.rotationDegrees ?? 0, []);
  // Hiding annotations (a view setting) takes them off the pages and out of
  // reach. What makes one, or leads to one, shows them again.
  const { shown: annotationsShown, setShown: setAnnotationsShown } = useAnnotationVisibility();
  const showAnnotations = useCallback(() => setAnnotationsShown(true), [setAnnotationsShown]);
  // Told once a stamp is in, armed, dropped or pasted: a refused one shows nothing.
  const keepStampImage = useCallback(
    (id: number, href: string) => {
      onStampImage(handle, id, href);
      showAnnotations();
    },
    [onStampImage, handle, showAnnotations],
  );
  const stamps = useStamps(engine, handle, editing, keepStampImage);
  const drawing = useDrawing(editing, rotationOf, stamps, scope, showAnnotations);
  // A drawn signature goes in as a picked image: the Image tool's checks, arming and placement.
  const signature = useSignature(drawing.pickImage, onSigningEnd);
  const armed = drawing.tool === 'select' ? null : drawing.tool;
  useEffect(() => {
    if (armed) clearSelection();
  }, [armed, clearSelection]);
  const textSizePt = drawing.textStyle?.sizePt;
  const drawingInput = useMemo<DrawingInput | null>(
    () => armed && { tool: armed, color: drawing.color, stroke: drawing.stroke, textSizePt, busy: editing.pending, onGesture: drawing.onGesture },
    [armed, drawing.color, drawing.stroke, textSizePt, editing.pending, drawing.onGesture],
  );

  // Select also picks annotations: one selection at a time, text or annotation.
  const annotations = document.annotations ?? NO_ANNOTATIONS;
  const focusPages = useCallback(() => scroller.current?.focus({ preventScroll: true }), []);
  const canSelect = editing.allowed && !armed;
  const annotating = useAnnotationEditing(editing, annotations, keyOf, canSelect && annotationsShown, clearSelection, focusPages, {
    onCopied: (originalId, copyId) => {
      const image = document.stampImages?.get(originalId);
      if (image) onStampImage(handle, copyId, image);
    },
    focusCopy: (copyId) => {
      const area = scroller.current;
      const focused = area?.ownerDocument.activeElement;
      // The focus stays on a control outside the pages (the toolbar's Duplicate).
      if (!area || (focused && focused !== area.ownerDocument.body && !area.contains(focused))) return;
      area.querySelector<HTMLElement>(`[data-target-id="${copyId}"]`)?.focus({ preventScroll: true });
    },
  });
  const { selected } = annotating;
  const recentColors = useRecentColors();
  const chooseColor = (color: Rgb) => {
    drawing.setColor(color);
    recentColors.remember(color);
  };
  const selectedLook = useSelectedLook(annotating.changeSelected, recentColors.remember);
  const invalidTextSize = () => editing.notify(t('annotations.textSizeInvalid'));

  // A new page list drops the selection once committed; until then a markup
  // checks the page the selection was made on (its `pageKey`).
  const structure = pageKeys.join(',');
  const shownStructure = useRef(structure);
  const clearSearch = search.clear;
  useEffect(() => {
    if (shownStructure.current === structure) return;
    shownStructure.current = structure;
    clearSelection();
    clearSearch();
  }, [structure, clearSelection, clearSearch]);

  const markSelection = (kind: MarkupKind) => {
    const marked = selection;
    if (!marked || !canMark) return;
    // Checked against the page the text was selected on, not the one there
    // now. Once any line went in, the selection goes (marking it again would
    // repeat those lines); it stays when nothing was marked, or when another
    // selection was made since.
    void editing.markup(kind, marked.pageIndex, marked.pageKey, marked.rects).then((outcome) => {
      const applied = outcome === 'marked' || outcome === 'partial';
      if (applied) showAnnotations();
      if (applied && shownSelection.current === marked) clearSelection();
    });
  };
  const markup = { allowed: editing.allowed, canMark, onMark: markSelection };

  const annotationsByPage = useMemo(() => {
    const byPage = new Map<number, Annotation[]>();
    for (const annotation of annotations) {
      const list = byPage.get(annotation.pageIndex);
      if (list) list.push(annotation);
      else byPage.set(annotation.pageIndex, [annotation]);
    }
    return byPage;
  }, [annotations]);

  const layout = useMemo(() => layoutPages(pages, zoom, metrics.width), [pages, zoom, metrics.width]);
  // On a zoom's commit the scroller still has the old scroll: lay out at the
  // one the zoom is about to apply, or the pages in view would unmount.
  const top = pendingScroll?.y ?? metrics.top;
  // One viewport of overscan on each side keeps short scrolls painted.
  const range = visiblePages(layout, top, metrics.height, metrics.height);
  const { current, arrived } = useCurrentPage(scroller, layout, top, metrics.height);

  // The pages on screen, without overscan: the content mode parses only
  // these and one on each side.
  const onScreen = metrics.height > 0 ? visiblePages(layout, top, metrics.height, 0) : null;
  const reveal = useReveal(scroller, layout, scale, jumped);
  const contentEdits = useContentEditing({
    engine,
    handle,
    document,
    active: contentEditing,
    queue: editing,
    visible: onScreen,
    reveal,
    focusPages,
  });
  const { content, input: contentInput } = contentEdits;
  // What an image being cropped hides is drawn as its page is, at the same size.
  const renderWhole = useCallback(
    (index: number, imageId: number) =>
      engine.renderUncropped(document.handle, index, imageId, renderDpi(pages[index]!, renderZoom, pixelRatio), { hideAnnotations: !annotationsShown }),
    [engine, document.handle, pages, renderZoom, pixelRatio, annotationsShown],
  );
  // A look on its way in (a colour just picked) goes in first: it is the newest step.
  const { undo: undoStep, redo: redoStep } = editing;
  const { commitForUndo } = contentEdits;
  /** A picture pasted during a cut waits for it outside the queue: an undo, a redo or a step on a page goes behind it. */
  const pasteWaiting = useRef<Promise<unknown> | null>(null);
  const undo = useCallback(() => {
    commitForUndo();
    return undoStep(pasteWaiting.current);
  }, [commitForUndo, undoStep]);
  const redo = useCallback(() => {
    commitForUndo();
    return redoStep(pasteWaiting.current);
  }, [commitForUndo, redoStep]);
  useUndoKeys(undo, redo, scope);
  useZoomKeys((key) => (key === 'in' ? stepIn() : key === 'out' ? stepOut() : zoomTo(1)), scope);
  // One key, two selections: the mode decides which it duplicates.
  const { duplicate: contentDuplicate } = contentEdits;
  useDuplicateKey(
    content.active ? contentDuplicate.ownsKey : selected !== null,
    content.active ? contentDuplicate.duplicate : annotating.duplicateSelected,
    scope,
  );
  /** The last stamp pasted: the next one takes the selection from it. */
  const pastedStamp = useRef<number | null>(null);
  /** The stamp said to be pasted, while it is there. */
  const [stampSaid, setStampSaid] = useState<{ readonly id: number; readonly pageIndex: number } | null>(null);
  usePastePicture({
    engine,
    handle,
    queue: editing,
    scope,
    spot: () => {
      const [page, slot] = [pages[current - 1], layout.slots[current - 1]];
      if (!page || !slot || metrics.height === 0) return null;
      const seen = { left: metrics.left, top, width: metrics.width, height: metrics.height };
      return { pageIndex: current - 1, pageKey: keyOf(current - 1), middle: middleSeen(slot, seen, scale), page };
    },
    clipFirst: contentEdits.clipboard.comesFirst,
    intoContent: content.active ? contentEdits.pasting : null,
    waiting: pasteWaiting,
    keep: keepStampImage,
    onStamping: () => {
      // Only Select shows what is selected.
      drawing.choose('select');
      const before = { annotation: selected?.id ?? null, text: selection };
      return (id, pageIndex) => {
        const over = [before.annotation, pastedStamp.current];
        pastedStamp.current = id;
        setStampSaid({ id, pageIndex });
        // The user went on meanwhile: what is in use keeps the pointer and the selection.
        const { taken, text } = inUse.current;
        if (!taken && (!text || text === before.text)) annotating.selectAdded(id, over);
      };
    },
  });
  // The mode takes the pointer: text, annotations and drawing let it go.
  const chooseTool = drawing.choose;
  const deselectAnnotation = annotating.deselect;
  useEffect(() => {
    if (!content.active) return;
    clearSelection();
    chooseTool('select');
    deselectAnnotation();
  }, [content.active, clearSelection, chooseTool, deselectAnnotation]);
  // The drawing tools and the selected annotation are Annotate's: another mode lets them go.
  useEffect(() => {
    if (mode === 'annotate') return;
    chooseTool('select');
    deselectAnnotation();
  }, [mode, chooseTool, deselectAnnotation]);
  const reportCurrentPage = useContext(ReportCurrentPageContext);
  useEffect(() => reportCurrentPage(current - 1), [reportCurrentPage, current]);

  const hits = hitsOf(search.state);
  const pageHits = useMemo(() => hitsByPage(hits), [hits]);
  const shownHit = currentHit(search.state);

  const annotationToolbar = useRef<HTMLDivElement>(null);
  useRevealMatch(reveal, search.state);

  // Reading what is annotated: nothing here depends on what may be edited.
  // Every edited document brings a new `info`, also when only an annotation changed.
  const comments = useComments(engine, handle, document.info, structure);
  const entries = useMemo(
    () => commentEntries(comments.state.comments, (index) => pageKeys[index] ?? String(index), annotations),
    [comments.state.comments, pageKeys, annotations],
  );
  const commentFilter = useCommentFilter(entries, comments.state.status === 'ready');
  const navigation = useAnnotationNavigation(
    pages,
    annotations,
    entries,
    selected,
    canSelect ? annotating : null,
    annotating.deselect,
    reveal,
    annotationToolbar,
    showAnnotations,
  );
  const marked = annotationsShown ? navigation.marked : null;
  // Hiding them, here or in another tab, lets go of what would act on one
  // nobody can see: the armed tool (or signature) and the mark. The selected
  // annotation went with `useAnnotationEditing`.
  const { unmark } = navigation;
  useEffect(() => {
    if (annotationsShown) return;
    chooseTool('select');
    unmark();
  }, [annotationsShown, chooseTool, unmark]);
  const [chosenPanel, setPanel] = useState<SidePanel>(null);
  // A side panel shows only in its own mode's tools; another mode closes it.
  const [panelMode, setPanelMode] = useState(mode);
  if (panelMode !== mode) {
    setPanelMode(mode);
    if (chosenPanel && PANEL_MODE[chosenPanel] !== mode) setPanel(null);
  }
  const panel = chosenPanel && PANEL_MODE[chosenPanel] === mode ? chosenPanel : null;
  const commentsShown = panel === 'comments';
  const formsShown = panel === 'forms';
  const togglePanel = (which: Exclude<SidePanel, null>) => setPanel((shown) => (shown === which ? null : which));
  const commentsReady = comments.state.status === 'ready';
  const commentIds = useMemo(() => (commentsReady ? new Set(entries.flatMap(({ id }) => id ?? [])) : null), [commentsReady, entries]);
  const commentActions = useCommentActions(editing, engine, handle, commentsShown, commentIds);
  const [reading, setReading] = useState<{ readonly note: ReadableNote; readonly key?: string } | null>(null);
  /** As it reads now: an edit of it may land with the reader open. */
  const read = reading && (entries.find(({ key }) => key === reading.key)?.comment ?? reading.note);
  const commentsToggle = useRef<HTMLButtonElement>(null);
  const commentsId = useId();
  const closeComments = () => {
    setPanel(null);
    commentsToggle.current?.focus({ preventScroll: true });
  };

  // The signatures panel reads nothing until it is shown (its container
  // mounts with it); a signature's page is gone to like a search match's.
  const signaturesShown = panel === 'signatures';
  const signaturesToggle = useRef<HTMLButtonElement>(null);
  const signaturesId = useId();
  const closeSignatures = () => {
    setPanel(null);
    signaturesToggle.current?.focus({ preventScroll: true });
  };
  const goToPage = useCallback(
    (pageIndex: number) => {
      const element = scroller.current;
      const page = shownPages.current[pageIndex];
      const slot = layout.slots[pageIndex];
      if (!element || !page || !slot) return;
      const across = keepAcross(element.scrollLeft, element.clientWidth, slot, PAGE_MARGIN);
      // The whole page (its size is as drawn, turned): one taller than the view is shown from its top.
      reveal(pageIndex, { left: 0, top: 0, width: page.widthPt, height: page.heightPt }, PAGE_MARGIN);
      if (across !== null) {
        element.scrollLeft = across;
        jumped();
      }
      arrived(pageIndex);
    },
    [reveal, arrived, layout, jumped],
  );
  /** Goes to a page that a step on it, or on the one before it, left out of view: neither its top nor half of what fits shows. */
  const keepInView = useCallback(
    (pageIndex: number) => {
      const element = scroller.current;
      const slot = layout.slots[pageIndex];
      if (!element || !slot) return;
      const { scrollTop, clientHeight } = element;
      if (slot.top >= scrollTop && slot.top < scrollTop + clientHeight) return;
      const seen = Math.min(slot.top + slot.height, scrollTop + clientHeight) - Math.max(slot.top, scrollTop);
      if (seen < Math.min(slot.height, clientHeight) / 2) goToPage(pageIndex);
    },
    [layout, goToPage],
  );
  const { fieldsRefused } = contentEdits;
  const commitForPage = useCallback(() => {
    commitForUndo();
    return fieldsRefused();
  }, [commitForUndo, fieldsRefused]);
  const pageSteps = usePageSteps({ engine, handle, info: document.info, queue: editing, waiting: pasteWaiting, commit: commitForPage, keepInView });
  /** What was typed in the page field that is no page of this document. */
  const [noPage, setNoPage] = useState<string | null>(null);
  const noPageId = useId();

  const forms = useForms(engine, document, editing, reveal, annotationToolbar);
  const formsToggle = useRef<HTMLButtonElement>(null);
  const formsId = useId();
  const { authoring } = forms;
  const disarmField = authoring.disarm;
  const closeForms = () => {
    setPanel(null);
    forms.blurField();
    disarmField();
    formsToggle.current?.focus({ preventScroll: true });
  };
  // A field armed in the forms panel takes the pointer like a drawing tool:
  // only while the panel shows it and the content mode is off, and one at a
  // time with the drawing tools.
  const fieldArmed = formsShown && !content.active ? authoring.armed : null;
  useEffect(() => {
    if (!fieldArmed) return;
    clearSelection();
    chooseTool('select');
    deselectAnnotation();
  }, [fieldArmed, clearSelection, chooseTool, deselectAnnotation]);
  // Choosing a drawing tool lets the field go (arming a field chooses Select).
  const lastTool = useRef(armed);
  useEffect(() => {
    if (armed && armed !== lastTool.current) disarmField();
    lastTool.current = armed;
  }, [armed, disarmField]);
  useEffect(() => {
    if (content.active || !formsShown) disarmField();
  }, [content.active, formsShown, disarmField]);
  const fieldClick = authoring.click;
  // An unlocked certificate (T-277) takes the pointer the same way, ahead of
  // everything else: its click places the signature box, on any page.
  useEffect(() => {
    if (!certificatePlacement) return;
    clearSelection();
    chooseTool('select');
    deselectAnnotation();
    disarmField();
  }, [certificatePlacement, clearSelection, chooseTool, deselectAnnotation, disarmField]);
  const { notify: notifyStep } = editing;
  const fieldPlacement = useMemo<FieldPlacementInput | null>(
    () =>
      certificatePlacement
        ? {
            mode: 'place',
            pageIndex: null,
            busy: false,
            onClick: (pageIndex, key, point) => {
              const page = shownPages.current[pageIndex];
              // Another page came under the press: where it was let go says nothing of the first.
              if (!page || shownKeys.current[pageIndex] !== key) return notifyStep(t('certificate.pageChanged'));
              certificatePlacement.onPlace(key, signatureBox(point, page));
            },
          }
        : fieldArmed && {
            mode: fieldArmed.mode,
            pageIndex: fieldArmed.mode === 'move' ? fieldArmed.pageIndex : null,
            busy: editing.pending,
            onClick: (pageIndex, key, point) => void fieldClick(pageIndex, key, point),
          },
    [certificatePlacement, fieldArmed, editing.pending, fieldClick, notifyStep, t],
  );
  useLayoutEffect(() => {
    inUse.current = { taken: content.active || armed !== null || fieldPlacement !== null, text: selection };
  });
  // A field focused in the panel is ringed on its page, unless an annotation already is.
  const ringed = marked ?? (formsShown ? forms.spot : null);

  // Always there while annotations can be selected (so selecting moves nothing):
  // the last page's foot can be scrolled above the annotation toolbar.
  const footRoom = editing.allowed && annotations.length > 0 ? ANNOTATION_TOOLBAR_ROOM : 0;

  // A hidden workspace (a tab not on screen) keeps no page bitmaps: its
  // pages draw again when it is shown, at the scroll and zoom it was left at.
  const active = useContext(WorkspaceActiveContext);
  const view = { left: pendingScroll?.x ?? metrics.left, top, width: metrics.width, height: metrics.height };
  const selectable = textAllowed && active && settled && !content.active && !armed && !fieldPlacement;
  const usable = selectable ? selection : null;
  const selectionMenu = useSelectionMenu(usable, `${scale} ${metrics.width}x${metrics.height}`);
  const pageMenu = usePageMenu({
    layoutKey: active ? `${scale} ${metrics.width}x${metrics.height} ${structure}` : null,
    scale,
    current: current - 1,
    // An item in Edit content (any may be there while its page is being read), and a form field out of it.
    isTaken: (pageIndex, point) => {
      if (!content.active) return forms.state.fields.some((field) => field.pageIndex === pageIndex && holds(field.rect, point, 0));
      const state = content.stateAt(pageIndex);
      return state?.status === 'ready' ? itemAt(state.content, point) !== null : state?.status !== 'failed';
    },
  });
  const selectionBar = useSelectionToolbar({ selection: usable, slots: layout.slots, view, scale, scope });
  const slots = [];
  if (range && metrics.height > 0 && active) {
    for (let index = range.first; index <= range.last; index++) {
      slots.push(
        <PageSlot
          key={index}
          engine={engine}
          document={document.handle}
          index={index}
          page={pages[index]!}
          pageKey={pageKeys[index]!}
          annotations={(annotationsShown && annotationsByPage.get(index)) || NO_ANNOTATIONS}
          hideAnnotations={!annotationsShown}
          stampImages={document.stampImages}
          slot={layout.slots[index]!}
          dpi={renderDpi(pages[index]!, renderZoom, pixelRatio)}
          label={t('viewer.pageLabel', { page: index + 1, name: document.name })}
          scale={scale}
          hits={textAllowed ? pageHits.get(index) : undefined}
          currentHit={textAllowed && shownHit?.pageIndex === index ? shownHit.rects : undefined}
          selection={textAllowed && selection?.pageIndex === index ? selection.rects : undefined}
          textInput={textAllowed && !content.active ? input : null}
          drawing={content.active ? null : drawingInput}
          editing={content.active ? null : annotating.input}
          selectedId={selected?.pageIndex === index ? selected.id : null}
          marked={ringed?.pageIndex === index ? ringed.rect : null}
          // A field pdfium paints, or a stamp in the page's content: drawn again in place.
          paintKey={`${document.paintRevision ?? 0}|${forms.paintKeys.get(index) ?? ''}`}
          onImageDrop={stamps.drop}
          content={contentInput}
          contentState={contentInput ? content.stateAt(index) : undefined}
          contentHovered={content.hovered?.pageIndex === index ? content.hovered.item : null}
          contentSelected={content.selected?.pageIndex === index ? content.selected.item : null}
          contentGroup={contentEdits.group.group?.pageIndex === index ? contentEdits.group.group.items : null}
          contentOverlay={<ContentOverlay editing={contentEdits} pageIndex={index} scale={scale} pages={pages} focusPages={focusPages} renderWhole={renderWhole} />}
          contentArmed={contentEdits.painter.armed}
          fieldPlacement={fieldPlacement}
        />,
      );
    }
  }

  const { columns, narrow } = sides;
  const toggleRail = (
    <button
      type="button"
      className="viewer-toolbar__toggle"
      aria-label={t('viewer.toggleRail')}
      title={t('viewer.toggleRail')}
      aria-pressed={columns.rail.open}
      aria-controls={railId}
      onClick={() => sides.toggle('rail')}
    >
      <Icon name="panel-left" />
    </button>
  );
  const toggleTools = (
    <button
      type="button"
      className="viewer-toolbar__toggle"
      aria-label={t('viewer.toggleTools')}
      title={t('viewer.toggleTools')}
      aria-pressed={columns.tools.open}
      aria-controls={toolsPanelId}
      onClick={() => sides.toggle('tools')}
    >
      <Icon name="panel-right" />
    </button>
  );
  const toolbarRow = (
    <div className="viewer__toolbars">
      {toggleRail}
      <HistoryControls canUndo={editing.canUndo} canRedo={editing.canRedo} onUndo={undo} onRedo={redo} />
      <ZoomControls
        zoom={zoom}
        fit={fit}
        onFit={(fit) => fitTo(fit, current - 1)}
        onZoom={zoomTo}
        onZoomIn={stepIn}
        onZoomOut={stepOut}
        page={current}
        pageCount={pages.length}
        onGo={goToPage}
        onLeavePage={focusPages}
        onPageRefused={setNoPage}
        refusalId={noPage === null ? undefined : noPageId}
      />
      <TextToolbar
        part="search"
        allowed={textAllowed}
        search={search}
        searchField={find.field}
        onLeaveSearch={focusPages}
        canCopy={!!selection}
        onCopy={copy.copy}
        copyStatus={copy.status}
        markup={markup}
      />
      {toggleTools}
    </div>
  );
  const shownPage = pages[current - 1];
  const statusRow = (
    <span className="status-bar__view" data-annotations-hidden={!annotationsShown || undefined}>
      <span>{`${current} / ${pages.length}`}</span>
      <span aria-hidden="true">·</span>
      {shownPage && (
        <>
          <span className="status-bar__page-size" title={t('viewer.statusPageSizeTitle', { page: current })}>
            {t('viewer.statusPageSize', pageSizeMm(shownPage))}
          </span>
          <span aria-hidden="true">·</span>
        </>
      )}
      <span className="status-bar__zoom">{t('viewer.statusZoom', { zoom: Math.round(zoom * 100) })}</span>
      {!annotationsShown && (
        <>
          <span aria-hidden="true">·</span>
          <AnnotationsHiddenNotice onShow={showAnnotations} onFocusLost={focusPages} />
        </>
      )}
    </span>
  );
  const modeName = t(MODE_LABELS[mode]);
  // A drawer (narrow editor) closes with Escape, back to its toggle.
  const drawerKeys = (id: 'rail' | 'tools') => (event: KeyboardEvent<HTMLElement>) => {
    if (!narrow || event.key !== 'Escape' || event.defaultPrevented) return;
    event.preventDefault();
    sides.close(id);
    (layoutSlots.toolbar ?? globalThis.document)
      ?.querySelector<HTMLButtonElement>(`[aria-controls="${id === 'rail' ? railId : toolsPanelId}"]`)
      ?.focus({ preventScroll: true });
  };

  return (
    <section className="viewer" aria-label={document.name} data-mode={mode}>
      {layoutSlots.toolbar ? createPortal(toolbarRow, layoutSlots.toolbar) : toolbarRow}
      {layoutSlots.status && createPortal(statusRow, layoutSlots.status)}
      <div className="viewer__body" data-narrow={narrow || undefined} data-sheet={sides.sheet || undefined}>
        <div
          id={railId}
          className="side-column side-column--rail"
          hidden={!columns.rail.open}
          style={narrow ? undefined : { width: columns.rail.width }}
          onKeyDown={drawerKeys('rail')}
        >
          {columns.rail.open && (
            <PageRail
              engine={engine}
              document={document}
              current={current}
              paused={editing.pending}
              onGo={(index) => {
                goToPage(index);
                if (narrow) sides.close('rail');
              }}
            />
          )}
        </div>
        {columns.rail.open && !narrow && (
          <ResizeHandle
            column="rail"
            width={columns.rail.width}
            label={t('viewer.resizeRail')}
            controls={railId}
            onResize={(width) => sides.resize('rail', width)}
          />
        )}
        <div className="viewer__pages">
          {editing.failure && (
            <p className="viewer__failure" role="alert">
              {editing.failure}
            </p>
          )}
          {/* Always there, as the one below. */}
          <div role="status">
            {pageSteps.said?.lacks && (
              <p key={pageSteps.said.key} className="viewer__notice">
                {pageSteps.said.lacks}
              </p>
            )}
          </div>
          {noPage !== null && (
            <p id={noPageId} className="viewer__no-page" role="alert">
              {pages.length === 1
                ? t('viewer.onlyPage')
                : noPage.trim() === ''
                  ? t('viewer.typePage', { total: pages.length })
                  : t('viewer.noPage', { typed: noPage.trim(), total: pages.length })}
            </p>
          )}
          {/* Always there, so that what appears in it is read out. */}
          <span className="visually-hidden" aria-live="polite">
            {stampSaid && annotations.some(({ id }) => id === stampSaid.id) && (
              <span key={stampSaid.id}>{t('annotations.pasted', { page: stampSaid.pageIndex + 1 })}</span>
            )}
            {pageSteps.said && <span key={`page ${pageSteps.said.key}`}>{pageSteps.said.done}</span>}
            {selectedLook.said && <span key={`look ${selectedLook.said.key}`}>{selectedLook.said.text}</span>}
            {commentActions.said && <span key={`comment ${commentActions.said.key}`}>{commentActions.said.text}</span>}
          </span>
          {/* Focusable so the keyboard can scroll it (and Escape drops a selection). */}
          <div
            ref={scroller}
            className="viewer__scroller"
            tabIndex={0}
            aria-label={t('viewer.pages')}
            data-zoom={zoom}
            data-tool={drawing.tool}
            data-field-armed={certificatePlacement ? 'place' : fieldArmed?.mode}
            data-certificate-armed={certificatePlacement ? true : undefined}
            onContextMenu={(event) => {
              selectionMenu.pages.onContextMenu(event);
              pageMenu.pages.onContextMenu(event);
            }}
            onPointerDownCapture={(event) => {
              selectionMenu.pages.onPointerDown();
              pageMenu.pages.onPointerDown(event);
            }}
            onKeyDown={(event) => {
              selectionMenu.pages.onKeyDown(event);
              pageMenu.pages.onKeyDown(event);
              // The selected item's keys, pressed on the pages themselves (not on its toolbar).
              if (content.active && event.target === event.currentTarget && contentEdits.onKey(event.key, event.shiftKey, event.repeat)) {
                event.preventDefault();
                return;
              }
              if (event.key !== 'Escape') return;
              // The first Escape only puts the selection's toolbar away, and
              // lets go of an image still being read: taking the key hides it
              // from the drawing tools, which would have.
              if (selectionBar.shown) {
                event.preventDefault();
                chooseTool('select');
                selectionBar.dismiss();
                return;
              }
              certificatePlacement?.onCancel();
              disarmField();
              clearSelection();
              navigation.unmark();
              contentEdits.clear();
            }}
            // A press beside the selected annotation lets it go (and goes on to select text).
            onPointerDown={(event) => {
              const pressed = event.target as Element;
              const onPage = event.button === 0 && event.isPrimary && pressed !== event.currentTarget;
              if (onPage && !pressed.closest('.annotation-edit-layer')) annotating.deselect();
              if (onPage) navigation.unmark();
            }}
          >
            <div className="viewer__content" style={{ width: layout.width, height: layout.height + footRoom }}>
              {/* Ahead of the pages: Tab from them reaches it first. */}
              {selectionBar.shown && !selectionMenu.anchor && (
                <SelectionToolbar lines={selectionBar.lines} view={view} onCopy={copy.copy} markup={markup} onFocusLost={focusPages} />
              )}
              {slots}
            </div>
          </div>
          {selectionMenu.anchor && (
            <SelectionMenu
              anchor={selectionMenu.anchor}
              over={scroller}
              onCopy={copy.copy}
              onFind={find.findSelected}
              markup={markup}
              onReturnFocus={focusPages}
              onClose={selectionMenu.close}
            />
          )}
          {pageMenu.open && (
            <PageMenu
              anchor={pageMenu.open.anchor}
              over={scroller}
              page={pageMenu.open.pageIndex + 1}
              pageId={pageIds[pageMenu.open.pageIndex]!}
              pageCount={pages.length}
              allowed={document.info.documentAssemblyAllowed}
              steps={pageSteps}
              pageTools={pageTools}
              onOrganize={onOrganize}
              onReturnFocus={focusPages}
              onClose={pageMenu.close}
            />
          )}
          {selected && (
            <AnnotationToolbar
              toolbar={annotationToolbar}
              annotation={selected}
              duplicated={annotating.duplicated}
              onDialog={annotating.openDialog}
              onDuplicate={annotating.duplicateSelected}
              recentColors={recentColors.colors}
              onColor={selectedLook.recolor}
              onStroke={selectedLook.restroke}
              onTextStyle={selectedLook.restyleText}
              onInvalidSize={invalidTextSize}
              onRead={() => selected.kind === 'note' && setReading({ note: { ...selected, author: null, date: null } })}
              onRemove={annotating.removeSelected}
              onFocusLost={focusPages}
            />
          )}
        </div>
        {columns.tools.open && !narrow && (
          <ResizeHandle
            column="tools"
            width={columns.tools.width}
            label={t('viewer.resizeTools')}
            controls={toolsPanelId}
            onResize={(width) => sides.resize('tools', width)}
          />
        )}
        <aside
          id={toolsPanelId}
          className="side-column side-column--tools tools-panel"
          aria-label={t('document.toolsPanel', { mode: modeName })}
          hidden={!columns.tools.open}
          style={narrow ? undefined : { width: columns.tools.width }}
          onKeyDown={drawerKeys('tools')}
        >
          <div className="tools-panel__head">
            <h2 className="tools-panel__title">{t(PANEL_TITLES[mode])}</h2>
            {narrow && (
              <button
                type="button"
                className="tools-panel__close"
                aria-label={t('viewer.closePanel')}
                title={t('viewer.closePanel')}
                onClick={() => sides.close('tools')}
              >
                <Icon name="panel-right" />
              </button>
            )}
          </div>
          {tools}
          {mode === 'edit' && <ContentToolbar editing={contentEdits} onDone={onContentEditingEnd} />}
          {mode === 'annotate' && (
            <>
              <TextToolbar
                part="markup"
                allowed={textAllowed}
                search={search}
                canCopy={!!selection}
                onCopy={copy.copy}
                copyStatus={copy.status}
                markup={markup}
              />
              <DrawToolbar
                tool={drawing.tool}
                onTool={drawing.choose}
                color={drawing.color}
                recentColors={recentColors.colors}
                onColor={chooseColor}
                stroke={drawing.stroke}
                onStroke={drawing.setStroke}
                textStyle={drawing.textStyle}
                onTextStyle={drawing.setTextStyle}
                onInvalidSize={invalidTextSize}
                onImage={drawing.pickImage}
                allowed={editing.allowed}
                ready={!editing.pending}
              />
              <NavigationToolbar
                stops={navigation.stops}
                current={navigation.current}
                onStep={navigation.step}
                commentsToggle={commentsToggle}
                commentsId={commentsId}
                commentsShown={commentsShown}
                commentsFailed={comments.state.status === 'failed'}
                onComments={() => togglePanel('comments')}
              >
                <AnnotationsToggle shown={annotationsShown} onShown={setAnnotationsShown} />
              </NavigationToolbar>
            </>
          )}
          {mode === 'sign' && (
            <div className="viewer-toolbar sign-toolbar" role="toolbar" aria-label={t('document.panelSign')}>
              <FormsToggle toggle={formsToggle} panelId={formsId} shown={formsShown} onToggle={() => togglePanel('forms')} />
              <SignaturesToggle
                toggle={signaturesToggle}
                panelId={signaturesId}
                shown={signaturesShown}
                onToggle={() => togglePanel('signatures')}
              />
            </div>
          )}
          {commentsShown && (
            <CommentsPanel
              id={commentsId}
              state={comments.state}
              entries={entries}
              filter={commentFilter}
              currentKey={navigation.current?.key ?? null}
              onGo={navigation.visitKey}
              onRead={(note) => setReading({ note, key: entries.find(({ comment }) => comment === note)?.key })}
              actions={commentActions}
              onRetry={comments.retry}
              onClose={closeComments}
              summary={
                commentExport && {
                  allowed: textAllowed,
                  busy: commentExportBusy(commentExport.activity),
                  onExport: (format) => void commentExport.start(format, commentFilter),
                }
              }
            />
          )}
          {signaturesShown && (
            <Signatures
              id={signaturesId}
              engine={engine}
              handle={handle}
              pendingEdits={document.canUndo ?? false}
              onGo={goToPage}
              onClose={closeSignatures}
            />
          )}
          {formsShown && (
            <FormsPanel
              id={formsId}
              state={forms.state}
              allowed={forms.allowed}
              errors={forms.errors}
              onFill={forms.fill}
              onFocusField={forms.focusField}
              onBlurField={forms.blurField}
              onRetry={forms.retry}
              onClose={closeForms}
              authoring={authoring}
            />
          )}
        </aside>
        {narrow && (columns.rail.open || columns.tools.open) && (
          <div
            className="side-scrim"
            aria-hidden="true"
            onClick={() => {
              sides.close('rail');
              sides.close('tools');
            }}
          />
        )}
      </div>
      {selected && annotating.dialog && (
        <AnnotationDialog
          engine={engine}
          dialog={annotating.dialog}
          annotation={selected}
          page={pages[selected.pageIndex]!}
          onChange={annotating.dialogEdited}
          onSubmit={(build) => void annotating.submitDialog(build)}
          onCancel={annotating.cancelDialog}
        />
      )}
      {read && <NoteDialog note={read} onClose={() => setReading(null)} />}
      {drawing.draft && (
        <DraftDialog
          engine={engine}
          draft={drawing.draft}
          // Gone, or another's place by now: adding it is refused.
          page={pageKeys[drawing.draft.pageIndex] === drawing.draft.pageKey ? pages[drawing.draft.pageIndex] : undefined}
          onChange={drawing.retyped}
          onSubmit={(text) => void drawing.submit(text)}
          onCancel={drawing.cancel}
        />
      )}
      {/* Annotating forbidden after all (the core said so): no pad, as no tool. */}
      {signing && editing.allowed && (
        <SignatureDialog
          hasLast={signature.hasLast}
          busy={signature.busy}
          onUse={(strokes) => void signature.accept(strokes)}
          onUseLast={signature.reuse}
          onCancel={signature.cancel}
        />
      )}
    </section>
  );
}
