// Container: the Organize screen — every page (Pages view) or every block of
// pages from one PDF (Documents view) as a thumbnail, to reorder (drag, or
// Ctrl+Shift+arrow), rotate, duplicate and delete, plus Add PDFs (picker or drop) and
// Add blank page (after the selection, or at the end), Extract (the
// selection) and Split — the workspace's dialogs — with undo/redo. The selection is one contiguous run of cards, which is always one
// contiguous run of pages, so each operation is one core command and one undo
// step in either view. The rules (permission, positions, what an import may
// carry) are the core's; this screen keeps the selection in step with what an
// edit did, and on its pages when a step from elsewhere moves them.

import { useCallback, useContext, useMemo, useRef, useState, type DragEvent, type KeyboardEvent } from 'react';
import type { DocumentHandle, DocumentInfo, EditedDocument, Engine, ImportedDocument, PageEdit, PageOrientation } from '@vitela/core';
import type { ViewerT } from '../../i18n/catalog';
import { useT } from '../../i18n/LocaleContext';
import { StatusLine } from '../../ui/StatusLine';
import type { OpenDocument } from '../document/useDocument';
import { carriesFiles } from '../document/droppedFile';
import { EditorScopeContext } from '../document/editorScope';
import { WorkspaceActiveContext } from '../document/workspaceActive';
import { historyAction, isApplePlatform } from '../document/historyKeys';
import { useMarkDirty } from '../save/MarkDirtyContext';
import { BlockCard, blockCardId } from './BlockCard';
import type { CardPage } from './CardThumbnail';
import type { GridKeyAction } from './gridKeys';
import { pagesOf, runNow } from './followPages';
import { ImportStatus } from './ImportStatus';
import { moveUnitsBy, moveUnitsToSlot, type MoveEdit } from './moves';
import { OrganizeToolbar } from './OrganizeToolbar';
import { cardId, PageCard } from './PageCard';
import {
  clampSelection,
  contains,
  extendTo,
  runOf,
  selectOnly,
  selectRun,
  type PageRun,
  type Selection,
} from './selection';
import { ThumbnailCache } from './thumbnailCache';
import { ThumbnailGrid, type GridItem } from './ThumbnailGrid';
import { blockLabel, reselect, unitsOf, type OrganizeView, type Units } from './units';
import { useImport, type PreparedSource } from './useImport';
import { useOrganize } from './useOrganize';

interface OrganizeScreenProps {
  readonly engine: Engine;
  readonly document: OpenDocument;
  /**
   * Hands the edited document to the workspace; `false` when that document
   * is no longer the one on screen (then it is not marked dirty either).
   */
  readonly onEdited: (handle: DocumentHandle, edited: EditedDocument) => boolean;
  /** Records which file each imported PDF came from, by its block source id. */
  readonly onSourcesNamed: (handle: DocumentHandle, names: readonly (readonly [number, string])[]) => void;
  /**
   * Extract pages (on the selected pages, always one run) and Split: the
   * workspace's dialogs, which deliver the new files. Without it Organize
   * offers neither.
   */
  readonly pageTools?: PageTools;
}

/** The page tools that write new files instead of editing this document. */
export interface PageTools {
  /** One of them is running: neither can be started. */
  readonly busy: boolean;
  readonly extract: (pages: PageRun) => void;
  readonly split: () => void;
}

const NO_NAMES: ReadonlyMap<number, string> = new Map();

/** What was selected, in the cards of the view, and the document it was selected in. */
interface Chosen {
  readonly of: DocumentInfo;
  readonly selection: Selection | null;
}

/** The selection in the document as it is on screen: the same pages, or the same place when they are gone. */
function selectionNow({ of, selection }: Chosen, view: OrganizeView, info: DocumentInfo): Selection | null {
  const units = unitsOf(view, info);
  const was = unitsOf(view, of);
  const held = of === info ? null : clampSelection(selection, was.count);
  const pages = held && was.pageRun(runOf(held));
  const now = pages && runNow(pagesOf(of, pages), info);
  const cards = now && units.covering(now);
  if (!held || !cards) return clampSelection(selection, units.count);
  // On the same cards it keeps its two ends.
  const { from, count } = runOf(held);
  return cards.from === from && cards.count === count ? held : selectRun(cards);
}

export function OrganizeScreen({ engine, document, onEdited, onSourcesNamed, pageTools }: OrganizeScreenProps) {
  const t = useT();
  const markDirty = useMarkDirty();
  const scope = useContext(EditorScopeContext);
  const { handle, info } = document;
  const report = useCallback(
    (edited: EditedDocument) => {
      if (onEdited(handle, edited)) markDirty();
    },
    [onEdited, handle, markDirty],
  );
  const organize = useOrganize(engine, document, report);
  // One cache per screen: thumbnails are kept by page id across every edit
  // and both views. A hidden workspace (a tab not on screen) lets its
  // bitmaps go: a fresh cache each time it is hidden (keeping nothing) or
  // shown again.
  const active = useContext(WorkspaceActiveContext);
  const cache = useMemo(() => new ThumbnailCache(active ? undefined : 0), [active]);
  const [view, setView] = useState<OrganizeView>('pages');
  /** The view as of the last render, for an edit or import that lands later. */
  const viewNow = useRef(view);
  viewNow.current = view;
  const units = unitsOf(view, info);
  // The selection is of the pages of `of`: once they are others, or elsewhere,
  // it is where its own went (`selectionNow`).
  const [chosen, setChosen] = useState<Chosen>(() => ({ of: info, selection: info.pageCount > 0 ? selectOnly(0) : null }));
  const selection = selectionNow(chosen, view, info);
  const run = selection && runOf(selection);
  const pages = run && units.pageRun(run);
  const canEdit = organize.allowed && !organize.pending && pages !== null;
  const canInsert = organize.allowed && !organize.pending;

  /**
   * Waits for `step` and, once the core took it, selects what `next` says in
   * the edited document. `next` answers in the units of the view the step
   * started in; when the view was switched while it was in flight, the same
   * pages are selected in the view on screen now.
   */
  const settle = useCallback(
    async (step: Promise<EditedDocument | null>, next: (edited: EditedDocument, units: Units) => Selection | null) => {
      const startedIn = view;
      const edited = await step;
      if (!edited) return;
      const before = unitsOf(startedIn, edited.info);
      const chosenThen = next(edited, before);
      const now = viewNow.current;
      setChosen({
        of: edited.info,
        selection: chosenThen && now !== startedIn ? reselect(chosenThen, before, unitsOf(now, edited.info)) : chosenThen,
      });
    },
    [view],
  );
  const edit = (pageEdit: PageEdit, next: Parameters<typeof settle>[1]) => settle(organize.apply(pageEdit), next);

  const importAll = useCallback(
    async (sources: readonly PreparedSource[]) => {
      const imported: ImportedDocument | null = await organize.importPrepared(sources.map(({ id }) => id));
      if (!imported) return false;
      onSourcesNamed(
        handle,
        imported.sourceIds.map((id, index) => [id, sources[index]!.name] as const),
      );
      // The added pages are the last ones: select them.
      const count = sources.reduce((sum, source) => sum + source.pageCount, 0);
      const added = { from: imported.info.pageCount - count, count };
      if (count > 0 && added.from >= 0) {
        setChosen({ of: imported.info, selection: selectRun(unitsOf(viewNow.current, imported.info).covering(added)) });
      }
      return true;
    },
    [organize, onSourcesNamed, handle],
  );
  const adding = useImport(engine, importAll);
  const addRefusal = organize.allowed ? info.importRefusal : (info.importRefusal ?? t('organize.addNotAllowed'));
  const addFiles = (files: readonly File[]) => {
    if (addRefusal === null && !adding.busy) void adding.add(files);
  };

  /** Selects, once edited, `count` pages from `further` past the first of the pages `ids`, wherever those are then. */
  const select = (ids: readonly number[], further = 0, count = ids.length) => (edited: EditedDocument, after: Units) => {
    const run = runNow(ids, edited.info);
    return run && selectRun(after.covering({ from: run.from + further, count }));
  };
  const rotate = (degrees: number) => {
    // They stay selected as they are: the selection follows them by itself.
    if (canEdit && pages) void organize.apply({ kind: 'rotate', ...pages, degrees });
  };
  /**
   * A copy of the selected pages goes in right after them, in their order,
   * and is selected.
   */
  const duplicate = () => {
    if (!canEdit || !pages) return;
    void settle(organize.duplicate(pages), select(pagesOf(info, pages), pages.count));
  };
  const remove = () => {
    if (!canEdit || !pages || !run) return;
    // The card after the removed run takes its place, or the new last card.
    const next = info.pageIds[pages.from + pages.count];
    void edit({ kind: 'remove', ...pages }, (edited, after) => {
      if (after.count === 0) return null;
      const at = next === undefined ? -1 : edited.info.pageIds.indexOf(next);
      return selectOnly(at < 0 ? after.count - 1 : after.covering({ from: at, count: 1 }).from);
    });
  };
  /**
   * A blank page goes in after the selected pages (the last page of the
   * selected blocks, in the Documents view), or at the end when nothing is
   * selected; then it is selected, as the card that holds it.
   */
  const insertBlank = (orientation: PageOrientation) => {
    if (!canInsert) return;
    const at = pages ? pages.from + pages.count : info.pageCount;
    const before = info.pageIds.slice(at - 1, at);
    void edit({ kind: 'insertBlank', at, orientation }, before.length > 0 ? select(before, 1, 1) : () => selectOnly(0));
  };
  const move = (pageEdit: MoveEdit | null) => {
    if (canEdit && pageEdit) void edit(pageEdit, select(pagesOf(info, pageEdit)));
  };
  const moveSelectionBy = (delta: number) => run && move(moveUnitsBy(units, run, delta));
  const undo = () => void organize.undo();
  const redo = () => void organize.redo();

  const switchView = (next: OrganizeView) => {
    if (next === view) return;
    // The same pages stay selected: as the cards of the other view that hold them.
    setChosen({ of: info, selection: selection && reselect(selection, units, unitsOf(next, info)) });
    setView(next);
  };

  const choose = useCallback(
    (next: (prior: Selection | null) => Selection) =>
      setChosen((prior) => ({ of: info, selection: next(selectionNow(prior, view, info)) })),
    [info, view],
  );
  const onSelect = useCallback(
    (index: number, extend: boolean) => choose((prior) => (extend && prior ? extendTo(prior, index) : selectOnly(index))),
    [choose],
  );
  // Dragging an unselected card drags it alone.
  const onDragStart = useCallback(
    (index: number) => choose((prior) => (prior && contains(prior, index) ? prior : selectOnly(index))),
    [choose],
  );
  // A fresh closure every render: at drop time it sees the selection the
  // drag's start may just have changed.
  const onDrop = (slot: number) => run && move(moveUnitsToSlot(units, run, slot));
  const onKeyAction = (action: Exclude<GridKeyAction, { kind: 'focus' }>) => {
    if (action.kind === 'delete') remove();
    else moveSelectionBy(action.delta);
  };

  // The same keys, read the same way, as the viewer's (`historyAction`).
  const onKeyDown = (event: KeyboardEvent) => {
    const action = historyAction(event.nativeEvent, isApplePlatform(), scope);
    if (!action) return;
    event.preventDefault();
    if (action === 'undo') undo();
    else redo();
  };

  // Files dropped on this screen are added to the document rather than
  // opened in its place: claiming the drop (`preventDefault`) tells the
  // workspace's drop listener (on the window), which sees it next, to open nothing.
  const onFileDrop = (event: DragEvent) => {
    if (!carriesFiles([...event.dataTransfer.types])) return;
    event.preventDefault();
    addFiles([...event.dataTransfer.files]);
  };

  const thumbnail = (pageIndex: number): CardPage => ({
    engine,
    document: handle,
    cache,
    pageIndex,
    pageId: info.pageIds[pageIndex]!,
    page: info.pages[pageIndex]!,
    paintRevision: document.paintRevision ?? 0,
    devicePixelRatio: typeof window === 'undefined' ? 1 : window.devicePixelRatio || 1,
    paused: organize.pending,
  });
  const grid =
    view === 'pages'
      ? {
          label: t('organize.pagesOf', { name: document.name }),
          itemKey: (index: number) => info.pageIds[index]!,
          itemId: (index: number) => cardId(info.pageIds[index]!),
          renderItem: (item: GridItem) => <PageCard {...item} thumbnail={thumbnail(item.index)} />,
        }
      : {
          label: t('organize.documentsIn', { name: document.name }),
          itemKey: (index: number) => info.pageIds[info.blocks[index]!.start]!,
          itemId: (index: number) => blockCardId(info.pageIds[info.blocks[index]!.start]!),
          renderItem: (item: GridItem) => {
            const block = info.blocks[item.index]!;
            return (
              <BlockCard
                {...item}
                thumbnail={thumbnail(block.start)}
                label={blockLabel(block, document.name, document.sourceNames ?? NO_NAMES, t)}
                pageCount={block.count}
              />
            );
          },
        };

  return (
    <section
      className="organize"
      aria-label={t('organize.screen', { name: document.name })}
      onKeyDown={onKeyDown}
      onDrop={onFileDrop}
    >
      <OrganizeToolbar
        view={view}
        onViewChange={switchView}
        addRefusal={addRefusal}
        adding={adding.busy}
        onAddFiles={addFiles}
        summary={summary(t, view, run, pages, units.count, info.pageCount)}
        canEdit={canEdit}
        canInsert={canInsert}
        canMoveEarlier={!!run && run.from > 0}
        canMoveLater={!!run && run.from + run.count < units.count}
        canUndo={organize.canUndo && !organize.pending}
        canRedo={organize.canRedo && !organize.pending}
        onInsertBlank={insertBlank}
        // Not edits: the assembly permission does not hold them back (the
        // dialogs say why a document refuses), but an edit in flight does,
        // like Undo: the dialog would count the pages before it lands.
        canExtract={!!pageTools && !pageTools.busy && !organize.pending && pages !== null}
        canSplit={!!pageTools && !pageTools.busy && !organize.pending}
        onExtract={pageTools && (() => pages && void organize.extract(pages, pageTools.extract))}
        onSplit={pageTools?.split}
        onRotateLeft={() => rotate(-90)}
        onRotateRight={() => rotate(90)}
        onDuplicate={duplicate}
        onDelete={remove}
        onMoveEarlier={() => moveSelectionBy(-1)}
        onMoveLater={() => moveSelectionBy(1)}
        onUndo={undo}
        onRedo={redo}
      />
      {!organize.allowed && (
        <p className="organize__blocked">{t('organize.blocked')}</p>
      )}
      <ImportStatus
        activity={adding.activity}
        onSubmitPassword={adding.submitPassword}
        onCancelPassword={adding.cancelPassword}
      />
      {organize.failure && (
        <StatusLine tone="error">
          {organize.failureWhole ? organize.failure : t('organize.changeFailed', { reason: organize.failure })}
        </StatusLine>
      )}
      {organize.notes.length > 0 && (
        <StatusLine>
          {t('organize.duplicateNotes', {
            notes: organize.notes.map((note) => t(`organize.duplicateNote.${note}`)).join('; '),
          })}
        </StatusLine>
      )}
      <ThumbnailGrid
        {...grid}
        // A new grid per view: its scroll and drag state belong to the cards it showed.
        key={view}
        count={units.count}
        selection={selection}
        paused={organize.pending}
        canReorder={organize.allowed}
        onSelect={onSelect}
        onDragStart={onDragStart}
        onDrop={onDrop}
        onKeyAction={onKeyAction}
      />
    </section>
  );
}

function summary(
  t: ViewerT,
  view: OrganizeView,
  run: PageRun | null,
  pages: PageRun | null,
  unitCount: number,
  pageCount: number,
): string {
  if (view === 'pages') {
    if (!run) return t('organize.noPageSelected', { count: pageCount });
    return run.count === 1
      ? t('organize.pageSelected', { page: run.from + 1, total: pageCount })
      : t('organize.pagesSelected', { first: run.from + 1, last: run.from + run.count, total: pageCount });
  }
  if (!run || !pages) return t('organize.noDocumentSelected', { count: unitCount });
  return run.count === 1
    ? t('organize.documentSelected', { document: run.from + 1, total: unitCount, count: pages.count })
    : t('organize.documentsSelected', {
        first: run.from + 1,
        last: run.from + run.count,
        total: unitCount,
        count: pages.count,
      });
}
