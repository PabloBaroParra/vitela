// The "Edit content" mode as the viewer mounts it (B26 T-258b..T-263): one
// container that puts the mode (`useContentMode`), its several-item
// selection (`useContentGroup`) and its edits (`useTextRunEditing`,
// `useParagraphEditing`, `useTextInsertion`, `useImageEditing`,
// `usePathEditing`, `useGroupEditing`, the clipboard's
// `useContentClipboard`) together and hands the pages their pointer input,
// plus the two views the viewer places — the overlay over a page
// (`ContentOverlay`: the selected item's, an open paragraph editor, a new
// line being typed) and the status row with Insert text, Insert image, Copy,
// Cut, Paste, Duplicate (`useContentDuplicate`) and the one image file picker
// (a replacement or an insert), how the selected text looks
// (`useTextLook`) and giving that to another text (`useFormatPainter`), what
// is painted over what (`useContentOrder`), where it is and how large
// (`useItemFrame`), mirroring and turning
// (`useContentTransform`) and cropping (`useContentCrop`).
//
// While a copy, a cut or a duplicate runs (`clipping`), no edit of the
// selected item or group is asked for — every edit container counts it as
// busy — and the keys that would edit it (Delete, Backspace, the arrows) are
// taken and do nothing: a cut removes the selection itself once it is read,
// and a duplicate selects its copy instead. A save waits for it to end.

import { useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, type RefObject } from 'react';
import type { DocumentHandle, Engine } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { STAMP_ACCEPT } from '../annotations/stamps';
import type { OpenDocument } from '../document/useDocument';
import { EditorScopeContext } from '../document/editorScope';
import { useSaveWaitsFor } from '../save/MarkDirtyContext';
import type { Reveal } from '../viewer/useReveal';
import { useSessionClip } from './clipStore';
import { heldWhileClipping, type ContentQueue } from './contentEdits';
import type { ContentInput } from './ContentLayer';
import { ContentStatus } from './ContentStatus';
import { FormatControls } from './FormatControls';
import { useSessionFormat } from './formatStore';
import type { PagePointer } from './selection';
import type { Place } from './snapping';
import { nudgeOf } from './textRuns';
import type { PasteIntoContent } from '../paste/usePastePicture';
import { useContentClipboard } from './useContentClipboard';
import { useContentCrop } from './useContentCrop';
import { useContentDuplicate } from './useContentDuplicate';
import { useContentGroup } from './useContentGroup';
import { useContentOrder } from './useContentOrder';
import { useContentMode } from './useContentMode';
import { useContentTransform } from './useContentTransform';
import { useFormatPainter } from './useFormatPainter';
import { useGroupEditing } from './useGroupEditing';
import { useImageEditing } from './useImageEditing';
import { useFieldsFirst } from './useFieldsFirst';
import { useItemFrame, type ItemFrame } from './useItemFrame';
import type { StepRow } from './useItemSteps';
import { useParagraphEditing } from './useParagraphEditing';
import { usePathEditing } from './usePathEditing';
import { contentButtons } from './contentButtons';
import { CropControls } from './CropControls';
import { FrameControls } from './FrameControls';
import { OrderControls } from './OrderControls';
import { TextLookControls } from './TextLookControls';
import { TransformControls } from './TransformControls';
import { useTextInsertion } from './useTextInsertion';
import { useTextLook } from './useTextLook';
import { useTextRunEditing } from './useTextRunEditing';

interface ContentEditingInput {
  readonly engine: Engine;
  readonly handle: DocumentHandle;
  readonly document: OpenDocument;
  /** Whether the mode is on (the workspace's, already gated). */
  readonly active: boolean;
  /** The viewer's edit queue; a save waits for it, and for an open editor. */
  readonly queue: ContentQueue & { readonly settled: () => Promise<unknown> };
  /** The positions on screen now (no overscan), or `null` before the first layout. */
  readonly visible: { readonly first: number; readonly last: number } | null;
  /** Scrolls a box of a page into view. */
  readonly reveal: Reveal;
  /** Gives the keyboard back to the pages. */
  readonly focusPages: () => void;
}

export function useContentEditing({ engine, handle, document, active, queue, visible, reveal, focusPages }: ContentEditingInput) {
  const { pages, pageIds } = document.info;
  const rotations = useMemo(() => pages.map((page) => page.rotationDegrees), [pages]);
  const content = useContentMode({
    engine,
    handle,
    active,
    pageIds,
    rotations,
    // Reads go by position: none while a step may be putting another page there.
    paused: queue.pending,
    paintRevision: document.paintRevision ?? 0,
    baseGeneration: document.contentBaseGeneration ?? 0,
    visible,
  });
  const group = useContentGroup({ content, paused: queue.pending });
  // Where the pointer is over a page: where a pasted key press puts the clip.
  const pointer = useRef<PagePointer | null>(null);
  const pointerNow = useCallback(() => pointer.current, []);
  const scope = useContext(EditorScopeContext);
  const clipboard = useContentClipboard({
    engine,
    handle,
    info: document.info,
    content,
    group,
    queue,
    store: useSessionClip(),
    pointer: pointerNow,
    visible,
    scope,
  });
  // While a copy, a cut or a duplicate runs nothing else edits the selection.
  const { clipping } = clipboard;
  const textRuns = useTextRunEditing({ engine, handle, info: document.info, content, queue, focusPages, clipping });
  const paragraphs = useParagraphEditing({ engine, handle, info: document.info, content, queue, focusPages, clipping });
  const insertion = useTextInsertion({ info: document.info, content, queue, focusPages });
  const images = useImageEditing({ engine, handle, info: document.info, content, queue, focusPages, clipping });
  const paths = usePathEditing({ info: document.info, content, queue, clipping });
  const groupEdits = useGroupEditing({ info: document.info, group, queue, clipping });

  const typing = !!(textRuns.editor ?? paragraphs.editor ?? insertion.editor);
  // While a change of order (or a turn) is on its way in the look waits as for a copy: its ids are about to change.
  const [stepRow, setStepRow] = useState<StepRow | null>(null);
  const lookClipboard = stepRow && !stepRow.over && clipboard.busy ? { ...clipboard, clipping: true } : clipboard;
  const textLook = useTextLook({ engine, handle, content, group, queue, clipboard: lookClipboard, paragraph: paragraphs.paragraph, paragraphRead: paragraphs.paragraphRead, typing, moves: stepRow?.of === 'frame' ? stepRow : null });
  const duplicate = useContentDuplicate({
    engine,
    handle,
    info: document.info,
    active: content.active,
    group,
    queue,
    clipboard,
    typing,
    focusPages,
  });

  const { commitOpen: commitLook, refusedReason: lookRefused } = textLook;
  /** The frame's `commit` and `refusedReason`: it is made further on, of what the turn knows of an image. */
  const frameNow = useRef<Pick<ItemFrame, 'commit' | 'refusedReason'> | null>(null);
  /** Takes what is typed or picked in the panel's fields, if anything; answers where that leaves the new names of what is selected. */
  const commitFields = useCallback(() => {
    const placed = frameNow.current?.commit() ?? null;
    return commitLook() ?? placed;
  }, [commitLook]);
  const fieldsRefused = useCallback(async () => {
    const [placed, looks] = await Promise.all([frameNow.current?.refusedReason() ?? null, lookRefused()]);
    return placed ?? looks;
  }, [lookRefused]);
  const steps = { engine, handle, content, group, queue, clipboard, typing, commitFields, fieldsRefused, focusPages, row: stepRow, setRow: setStepRow };
  const order = useContentOrder(steps);
  const transform = useContentTransform(steps);
  const frame = useItemFrame({ ...steps, commitFields: commitLook, fieldsRefused: lookRefused }, pages, transform.oblique);
  const { commit: commitFrame, refusedReason: frameRefused } = frame;
  useLayoutEffect(() => {
    frameNow.current = frame;
  });
  // One thing waits for the pages at a time: an insert armed, a crop begun, or a copied format.
  const { disarm: disarmText } = insertion;
  const { disarm: disarmImage } = images;
  const disarmInserts = useCallback(() => {
    disarmText();
    disarmImage();
  }, [disarmText, disarmImage]);
  /** The painter's `disarm`: it is made further on, of what a crop is part of. */
  const disarmPainter = useRef(() => {});
  const disarmForCrop = useCallback(() => {
    disarmInserts();
    disarmPainter.current();
  }, [disarmInserts]);
  const crop = useContentCrop(steps, { armed: insertion.armed || images.armed, disarm: disarmForCrop });

  // The one file picker of the image edits: a replacement or an insert.
  const imageFile = useRef<HTMLInputElement>(null);
  const openImagePicker = useCallback(() => {
    const input = imageFile.current;
    if (!input) return;
    // The same file picked twice still reports a change.
    input.value = '';
    input.click();
  }, []);

  // A save, or a press beside it, takes what is typed in an open editor (or in a field) first. A save
  // also waits for a cut or a duplicate still reading its copy: its step is queued only then.
  const { commitOpen: commitRun } = textRuns;
  const { commitOpen: commitParagraph } = paragraphs;
  const { commitOpen: commitInsertion } = insertion;
  const commitOpen = useCallback(() => {
    commitRun();
    commitParagraph();
    commitInsertion();
    return commitFields();
  }, [commitRun, commitParagraph, commitInsertion, commitFields]);

  const { select: contentSelect, hover: contentHover, dropPress } = content;
  const { open: openRun, move: moveRun, onKey: runKey } = textRuns;
  const { place: placeImage, move: moveImage, onKey: imageKey } = images;
  const { move: movePath, onKey: pathKey } = paths;
  const { place: placeText, onKey: insertKey } = insertion;
  const { onKey: paragraphKey } = paragraphs;
  const { toggle, gather, clear: clearGroup, renaming } = group;
  const { onKey: cropKey, drop: dropCrop } = crop;
  // As `commitOpen`, for a press that selects: it goes by the page as it is before the change.
  const commitForPress = useCallback(() => {
    // A crop begun goes with its image: what its field says is of no more use.
    dropCrop();
    const slot = commitOpen();
    if (slot) renaming(slot);
  }, [dropCrop, commitOpen, renaming]);

  const disarmForPainter = useCallback(() => {
    disarmInserts();
    dropCrop();
  }, [disarmInserts, dropCrop]);
  const isAsItWas =
    (!textRuns.editor || textRuns.editor.draft === textRuns.editor.run.text) &&
    (!paragraphs.editor || paragraphs.editor.draft === paragraphs.editor.block.text) &&
    (!insertion.editor || insertion.editor.draft.trim() === '');
  const painter = useFormatPainter({
    engine,
    handle,
    pageCount: pages.length,
    content,
    group,
    queue,
    clipboard,
    // The place and the size typed for a text go in as its look does.
    textLook: { ...textLook, commitOpen: commitFields, refusedReason: fieldsRefused },
    store: useSessionFormat(),
    editor: !typing ? 'none' : isAsItWas ? 'same' : 'changed',
    commitForPress,
    disarmOthers: disarmForPainter,
    visible,
    reveal,
    scope,
    focusPages,
  });
  useLayoutEffect(() => {
    disarmPainter.current = painter.disarm;
  });
  // An image picked is ready to be placed only once it is read: then it is the newest.
  useEffect(() => {
    if (images.armed) disarmPainter.current();
  }, [images.armed]);
  const { press: painterPress, drop: dropGiven, endsDoubleClick, onKey: painterKey, settled: painterSettled } = painter;
  const { settled } = queue;
  const { settled: clipSettled } = clipboard;
  const parts = { images, paths, textRuns, paragraphs, duplicate, clipboard, textLook, crop };
  const { first, drop: dropHeld, settled: heldSettled } = useFieldsFirst({ parts, clipboard, queue });
  /** Before an undo or a redo: what is typed or picked is the newest step, and a press still held is let go. */
  const commitForUndo = useCallback(() => {
    dropHeld();
    commitFields();
  }, [dropHeld, commitFields]);
  const settleWithEditor = useCallback(() => {
    commitOpen();
    return heldSettled()
      .then(() => Promise.all([clipSettled(), painterSettled()]))
      .then(settled);
  }, [commitOpen, heldSettled, clipSettled, painterSettled, settled]);
  useSaveWaitsFor(settleWithEditor);
  const { move: moveGroup, onKey: groupKey } = groupEdits;
  const { forget } = clipboard;
  const { duplicating } = duplicate;
  const selectedKind = content.selected?.item.kind ?? null;
  const grouped = group.group !== null;
  /** Moves what is selected; `after`: once the size or the colour just asked for it has gone in. */
  const moveSelected = useCallback(
    (dx: number, dy: number, after: boolean, to: Place | null = null) => {
      if (grouped) moveGroup(dx, dy, after, to);
      else if (selectedKind === 'image') moveImage(dx, dy, after, to);
      else if (selectedKind === 'path') movePath(dx, dy, after, to);
      else moveRun(dx, dy, after, to);
    },
    [grouped, selectedKind, moveGroup, moveImage, movePath, moveRun],
  );
  const input = useMemo<ContentInput | null>(
    () =>
      content.active
        ? {
            onHover: (pageIndex, point) => {
              pointer.current = point && { pageIndex, point };
              contentHover(pageIndex, point);
            },
            onSelect: (pageIndex, point) => {
              // Armed, the painter takes the press.
              if (painterPress(pageIndex, point)) return;
              // A press beside an open editor commits it (the press keeps the focus where it is).
              commitForPress();
              forget();
              clearGroup();
              // A later press lets a press still waiting for its page go, even when an
              // armed insert takes it below.
              dropPress();
              // An armed insert takes the press: the new line's editor opens there (and
              // takes the keyboard once it mounts), or the image goes there.
              if (placeText(pageIndex, point)) return;
              if (!placeImage(pageIndex, point)) contentSelect(pageIndex, point);
              focusPages();
            },
            onToggle: (pageIndex, point) => {
              commitForPress();
              forget();
              // What the painter still had to do was for what was selected.
              dropGiven();
              toggle(pageIndex, point);
              focusPages();
            },
            onGather: (pageIndex, area, additive) => {
              commitForPress();
              forget();
              // A marquee dragged from a press still waiting for its page is not that press.
              dropPress();
              dropGiven();
              gather(pageIndex, area, additive);
              focusPages();
            },
            // The press before it selected what is there; nothing opens while `clipping`.
            onOpen: (pageIndex, point) => {
              if (!clipping && !endsDoubleClick(pageIndex, point)) openRun();
            },
            onDrag: (_pageIndex, dx, dy, to) => {
              if (clipping || duplicating) return;
              // What is still typed or picked for it goes in first, by the names it has now; then it goes where it was shown.
              moveSelected(dx, dy, commitFields() !== null, to);
              focusPages();
            },
          }
        : null,
    [
      content.active,
      contentHover,
      contentSelect,
      dropPress,
      commitForPress,
      forget,
      clearGroup,
      toggle,
      gather,
      focusPages,
      openRun,
      moveSelected,
      commitFields,
      placeText,
      placeImage,
      painterPress,
      dropGiven,
      endsDoubleClick,
      clipping,
      duplicating,
    ],
  );

  /** A picture pasted in the page: like an insert by a press, it takes the selection. */
  const { followImage } = content;
  const pasting = useMemo<PasteIntoContent>(
    () => ({
      begin: () => {
        commitForPress();
        forget();
        clearGroup();
        dropPress();
      },
      // A cut under way goes first: it still has to remove what it named before the page changes.
      after: clipping ? clipSettled() : null,
      follow: followImage,
    }),
    [commitForPress, forget, clearGroup, dropPress, clipping, clipSettled, followImage],
  );

  /** The keys the pages take for the selected item or group; `true` when one was used. */
  const onKey = useCallback(
    (key: string, shift: boolean, repeat = false) => {
      // An image being cropped is not moved nor deleted: its keys are the crop's. Never with the painter armed: each ends the other.
      if (cropKey(key, repeat) || painterKey(key, repeat)) return true;
      // While `clipping`, a Delete or an arrow would edit what is being read: taken, and nothing done.
      if (clipping && heldWhileClipping(key)) return true;
      // An arrow or a Delete goes by names what is still typed or picked is about to change: that goes in
      // first, the arrow after it; a Delete is dropped, as any pressed while a step runs.
      if (heldWhileClipping(key) && commitFields()) {
        const nudge = nudgeOf(key, shift);
        if (nudge) moveSelected(nudge.dx, nudge.dy, true);
        return true;
      }
      return (
        insertKey(key) || paragraphKey(key, shift) || groupKey(key, shift) || runKey(key, shift) || imageKey(key, shift) || pathKey(key, shift)
      );
    },
    [cropKey, painterKey, clipping, commitFields, moveSelected, insertKey, paragraphKey, groupKey, runKey, imageKey, pathKey],
  );

  /** Lets go of everything selected (Escape on the pages). */
  const { clear: clearSingle } = content;
  const clear = useCallback(() => {
    clearSingle();
    clearGroup();
    forget();
    dropGiven();
  }, [clearSingle, clearGroup, forget, dropGiven]);

  const lookAndPlace = { commit: commitFields, refusedReason: fieldsRefused };
  const place = { commit: commitFrame, refusedReason: frameRefused };
  const t = useT();
  const buttons = contentButtons(
    (act, isReady, more) => first(lookAndPlace, { act, isReady, ...more }),
    (act, isReady, more) => first(place, { act, isReady, ...more }),
    parts,
    focusPages,
    () => clipboard.say(t('content.leftParagraph')),
  );

  return { content, group, insertion, painter, order, frame, transform, input, pasting, onKey, clear, imageFile, openImagePicker, commitForUndo, fieldsRefused, ...buttons };
}

export type ContentEditing = ReturnType<typeof useContentEditing>;

// The overlay over a page lives in its own module; the viewer takes both views from here.
export { ContentOverlay } from './ContentOverlay';

interface ContentToolbarProps {
  readonly editing: ContentEditing;
  /** Turns the mode off: its Done button. */
  readonly onDone: () => void;
}

/** The mode's status row, with Insert text, Insert image and the image file picker; nothing while the mode is off. */
export function ContentToolbar({ editing, onDone }: ContentToolbarProps) {
  const { content, group, insertion, images, clipboard, duplicate, painter, imageFile, openImagePicker } = editing;
  return (
    <>
      <ContentStatus
        status={content.active ? (images.prompt ?? insertion.prompt ?? clipboard.message ?? painter.prompt ?? editing.crop.prompt ?? group.status ?? content.status) : null}
        onDone={onDone}
        textLook={<TextLookControls editing={editing.textLook} />}
        format={<FormatControls painter={painter} />}
        order={<OrderControls order={editing.order} />}
        frame={<FrameControls editing={editing.frame} />}
        transform={<TransformControls editing={editing.transform} />}
        crop={<CropControls editing={editing.crop} />}
        insertingText={insertion.armed}
        onInsertText={() => {
          if (insertion.armed) return insertion.disarm();
          // One insert armed at a time.
          images.disarm();
          painter.disarm();
          insertion.arm();
        }}
        inserting={images.armed}
        onInsertImage={() => {
          if (images.armed) return images.disarm();
          insertion.disarm();
          painter.disarm();
          images.insert(openImagePicker);
        }}
        clipboard={{
          canCopy: clipboard.canCopy,
          canPaste: clipboard.canPaste,
          onCopy: clipboard.copy,
          onCut: clipboard.cut,
          onPaste: () => clipboard.paste(),
        }}
        canDuplicate={duplicate.canDuplicate}
        onDuplicate={duplicate.duplicateByButton}
      />
      {content.active && <ImageFileInput input={imageFile} onFile={images.picked} />}
    </>
  );
}

function ImageFileInput({ input, onFile }: { readonly input: RefObject<HTMLInputElement | null>; readonly onFile: (file: File) => Promise<void> }) {
  const t = useT();
  return (
    <input
      ref={input}
      type="file"
      className="viewer__image-file"
      accept={STAMP_ACCEPT}
      aria-label={t('content.imageFile')}
      tabIndex={-1}
      hidden
      onChange={(event) => {
        const file = event.currentTarget.files?.[0];
        if (file) void onFile(file);
      }}
    />
  );
}
