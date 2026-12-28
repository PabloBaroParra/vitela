// Selecting one of the session's annotations and editing it: which one is
// selected, and what a drag, a key, the annotation toolbar and its dialogs
// ask of it, all through the viewer's queue (`useAnnotationEdits.change`).
// Container logic only.
//
// The selection is an id checked against the snapshot: once an undo, a
// delete or a removed page takes the annotation away (or a tool is armed, the
// annotations are hidden, or annotating turns out to be forbidden) nothing is
// selected any more, and a redo that brings it back does not select it again.

import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { ENCODING_GAP } from '@vitela/core';
import type { Annotation } from '@vitela/core';
import { duplicate as duplicateBuild, remove as removeBuild, type EditBuild } from './editBuilds';
import type { ChangeOptions, ChangeOutcome } from './useAnnotationEdits';

/** The slice of `useAnnotationEdits` this needs. */
interface AnnotationChanges {
  readonly change: (id: number, expectedKey: string, build: EditBuild, options?: ChangeOptions) => Promise<ChangeOutcome>;
  readonly noticed: () => number;
}

/** What the annotations on a page call: the same object for every page. */
export interface AnnotationInput {
  readonly select: (id: number) => void;
  readonly deselect: () => void;
  readonly change: (
    annotation: Annotation,
    pageKey: string,
    build: EditBuild,
    drag?: Pick<ChangeOptions, 'grabbed' | 'noticedBefore'>,
  ) => Promise<void>;
  /** How many messages the viewer has shown so far. */
  readonly noticed: () => number;
  readonly remove: (annotation: Annotation, pageKey: string) => void;
  /** A press, drag or resize of annotation `id` is under way until what this answers is called: the selection stays on it. */
  readonly hold: (id: number) => () => void;
  /** The focused annotation (or handle) went away. */
  readonly focusLost: () => void;
}

/** What the viewer does about a copy just made. */
export interface CopyHandlers {
  /** Before the copy shows: what the viewer keeps for the original (a stamp's image) is the copy's too. */
  readonly onCopied: (originalId: number, copyId: number) => void;
  /**
   * Once it shows, selected: the focus goes to it if it is in the pages (on
   * the original or a handle of it, say) or nowhere; on any other control,
   * the toolbar's included, it stays.
   */
  readonly focusCopy: (copyId: number) => void;
}

export type DialogKind = 'move' | 'resize' | 'text';

/** The annotation toolbar's open dialog. */
export interface AnnotationDialogState {
  readonly kind: DialogKind;
  readonly id: number;
  /** The change was sent and the core has not answered yet. */
  readonly busy: boolean;
  /** Why the core refused it; the dialog stays open. */
  readonly error: string | null;
}

export function useAnnotationEditing(
  edits: AnnotationChanges,
  annotations: readonly Annotation[],
  keyOf: (pageIndex: number) => string,
  /** Select is the tool, the document lets annotations be edited and they are shown. */
  enabled: boolean,
  onSelect: () => void,
  focusLost: () => void,
  { onCopied, focusCopy }: CopyHandlers,
) {
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [dialog, setDialog] = useState<AnnotationDialogState | null>(null);
  /** Counts edits typed in the dialog: a refusal describes what was sent only if none came after it. */
  const dialogEdits = useRef(0);
  const selected = (enabled && annotations.find(({ id }) => id === selectedId)) || null;
  if (selectedId !== null && !selected) setSelectedId(null);
  if (dialog && dialog.id !== selected?.id) setDialog(null);

  const { change: queue, noticed } = edits;
  const select = useCallback(
    (id: number) => {
      setSelectedId(id);
      onSelect();
    },
    [onSelect],
  );
  const deselect = useCallback(() => setSelectedId(null), []);
  const change = useCallback(
    async (annotation: Annotation, pageKey: string, build: EditBuild, drag?: ChangeOptions) => {
      await queue(annotation.id, pageKey, build, drag);
    },
    [queue],
  );
  /** Being removed: a second Delete before the first lands asks for nothing. */
  const removing = useRef(new Set<number>());
  const remove = useCallback(
    (annotation: Annotation, pageKey: string) => {
      if (removing.current.has(annotation.id)) return;
      removing.current.add(annotation.id);
      void queue(annotation.id, pageKey, removeBuild).finally(() => removing.current.delete(annotation.id));
    },
    [queue],
  );
  /** The presses under way, each until let go of. */
  const holds = useRef(new Set<{ readonly id: number }>());
  const hold = useCallback((id: number) => {
    const held = { id };
    holds.current.add(held);
    return () => void holds.current.delete(held);
  }, []);
  const input = useMemo<AnnotationInput | null>(
    () => (enabled ? { select, deselect, change, noticed, remove, hold, focusLost } : null),
    [enabled, select, deselect, change, noticed, remove, hold, focusLost],
  );

  /** The last change asked from the toolbar, until it ends. */
  const changing = useRef<Promise<unknown> | null>(null);
  /** A change of the selected annotation asked from its toolbar; ends once it is made or refused, and says which. */
  const changeSelected = async (build: EditBuild, options?: ChangeOptions): Promise<ChangeOutcome> => {
    if (!selected) return { status: 'refused' };
    const asked = queue(selected.id, keyOf(selected.pageIndex), build, options);
    changing.current = asked;
    const outcome = await asked;
    if (changing.current === asked) changing.current = null;
    return outcome;
  };
  const removeSelected = () => {
    if (selected) remove(selected, keyOf(selected.pageIndex));
  };

  /** The copy just made, while it is still the selected one. */
  const [copyId, setCopyId] = useState<number | null>(null);
  if (copyId !== null && copyId !== selected?.id) setCopyId(null);
  const showCopy = useRef(focusCopy);
  useLayoutEffect(() => {
    showCopy.current = focusCopy;
  });
  useLayoutEffect(() => {
    if (copyId !== null) showCopy.current(copyId);
  }, [copyId]);
  /** The annotation of the open dialog, read when a copy lands. */
  const inDialog = useRef<number | null>(null);
  useLayoutEffect(() => {
    inDialog.current = dialog?.id ?? null;
  }, [dialog]);
  /**
   * Selects `id`, just added, in the place of one of `over` or of nothing.
   * What is in use keeps the selection: a dialog open, a drag or a resize, or
   * another annotation selected meanwhile.
   */
  const selectAdded = useCallback(
    (id: number, over: readonly (number | null)[]) => {
      if (inDialog.current !== null || holds.current.size > 0) return;
      setSelectedId((shown) => (shown === null || over.includes(shown) ? id : shown));
      onSelect();
    },
    [onSelect],
  );
  /** Being duplicated: asked again before the copy lands, it would copy the original twice to one place. */
  const duplicating = useRef(new Set<number>());
  /**
   * Copies the selected annotation, and selects the copy unless something
   * else was selected meanwhile, or the original is in use by then: a dialog
   * is open on it, or it is being dragged or resized.
   */
  const duplicateSelected = () => {
    if (!selected || duplicating.current.has(selected.id)) return;
    const { id } = selected;
    duplicating.current.add(id);
    const made: number[] = [];
    const onAdded = (copy: number) => {
      made.push(copy);
      onCopied(id, copy);
    };
    void queue(id, keyOf(selected.pageIndex), duplicateBuild, { onAdded }).then(() => {
      duplicating.current.delete(id);
      const [copy] = made;
      const inUse = inDialog.current === id || [...holds.current].some((held) => held.id === id);
      if (copy === undefined || inUse) return;
      setSelectedId((shown) => (shown === id ? copy : shown));
      setCopyId(copy);
    });
  };

  /** Once what its toolbar asked for has landed (its text may have grown the box): the dialog starts from the annotation as it is then, if still selected. */
  const openDialog = (kind: DialogKind) => {
    if (!selected) return;
    const { id } = selected;
    const open = () => {
      if (changing.current) void changing.current.then(open);
      else setDialog((shown) => shown ?? { kind, id, busy: false, error: null });
    };
    open();
  };
  const cancelDialog = useCallback(() => setDialog((shown) => (shown?.busy ? shown : null)), []);
  /** What was typed changed: the core's last refusal no longer describes it. */
  const dialogEdited = useCallback(() => {
    dialogEdits.current += 1;
    setDialog((shown) => (shown?.error ? { ...shown, error: null } : shown));
  }, []);
  const submitDialog = async (build: EditBuild) => {
    if (!selected || !dialog || dialog.busy) return;
    const sent: AnnotationDialogState = { ...dialog, busy: true, error: null };
    setDialog(sent);
    const typed = dialogEdits.current;
    const outcome = await queue(selected.id, keyOf(selected.pageIndex), build, { shownByCaller: [ENCODING_GAP] });
    const refused = outcome.status === 'failed' && outcome.kind === ENCODING_GAP;
    // Edited while the core answered: its refusal is of text no longer in the dialog.
    const error = refused && dialogEdits.current === typed ? outcome.message : null;
    // Only this dialog: it closed by itself if the annotation went away meanwhile.
    setDialog((shown) => {
      if (shown !== sent) return shown;
      return refused ? { ...sent, busy: false, error } : null;
    });
  };

  return {
    selected,
    select,
    selectAdded,
    deselect,
    input,
    changeSelected,
    removeSelected,
    duplicateSelected,
    /** The selected annotation is a copy just made. */
    duplicated: copyId !== null,
    dialog: selected && dialog?.id === selected.id ? dialog : null,
    openDialog,
    cancelDialog,
    dialogEdited,
    submitDialog,
  };
}
