// One page's place in the viewer: sized and positioned by the layout,
// rendered at `dpi` while it is mounted, with the session's annotations over
// the bitmap, its text layer (search highlights, selection) on top and, over
// that, what makes the annotations selectable and editable — or, while a drawing tool is armed, the drawing layer over all of them. A
// PNG or JPEG dropped on the page is stamped where it was dropped. The
// viewer mounts only the slots near the viewport, so far-away pages hold no
// canvas, no annotation layer and no text layer at all. While the "Edit
// content" mode is on, its layer is over all of them and has the pointer.

import { memo, type DragEvent, type ReactNode } from 'react';
import { useT } from '../../i18n/LocaleContext';
import type { Annotation, ContentItem, DocumentHandle, Engine, PageRect, PageRects, PageSize, Rgb, StrokeStyle } from '@vitela/core';
import { AnnotationEditLayer } from '../annotations/AnnotationEditLayer';
import { AnnotationLayer } from '../annotations/AnnotationLayer';
import { clampPoint, type ArmedTool, type Gesture } from '../annotations/drawing';
import { DrawingLayer } from '../annotations/DrawingLayer';
import { stampFileOf } from '../annotations/stamps';
import { useAnnotationDrag } from '../annotations/useAnnotationDrag';
import type { AnnotationInput } from '../annotations/useAnnotationEditing';
import type { ImageDrop } from '../annotations/useStamps';
import { AnnotationRing } from '../comments/AnnotationRing';
import { ContentLayer, type ContentInput } from '../content/ContentLayer';
import { FieldPlacementLayer, type FieldPlacementInput } from '../forms/FieldPlacementLayer';
import type { PageContentState } from '../content/contentModel';
import { PageCanvas } from '../render/PageCanvas';
import { usePageRender } from '../render/usePageRender';
import { toPagePoint } from '../text/pageRects';
import { TextLayer } from '../text/TextLayer';
import type { TextInput } from '../text/useTextSelection';
import type { Rect } from './layout';

interface PageSlotProps {
  readonly engine: Engine;
  readonly document: DocumentHandle;
  readonly index: number;
  /** The page as drawn: size in points and turn. */
  readonly page: PageSize;
  /** What is at this position (page id and turn): a change repaints it. */
  readonly pageKey: string;
  /** What pdfium draws of its form fields: a change repaints it, keeping the old bitmap meanwhile. */
  readonly paintKey?: string;
  /** Leave the file's own annotations out of the bitmap (the caller hands no session ones then). */
  readonly hideAnnotations?: boolean;
  /** This page's session annotations, in paint order. */
  readonly annotations: readonly Annotation[];
  /** The image of each stamp added this session, by annotation id. */
  readonly stampImages: ReadonlyMap<number, string> | undefined;
  readonly slot: Rect;
  readonly dpi: number;
  readonly label: string;
  /** CSS px per PDF point at the current zoom. */
  readonly scale: number;
  readonly hits?: readonly PageRects[];
  readonly currentHit?: PageRects;
  readonly selection?: PageRects;
  readonly textInput: TextInput | null;
  /** The armed drawing tool; `null` while Select is: the text layer has the pointer. */
  readonly drawing: DrawingInput | null;
  /** Selecting and editing annotations; `null` while a tool is armed or the document forbids it. */
  readonly editing: AnnotationInput | null;
  /** The selected annotation, when it is on this page. */
  readonly selectedId: number | null;
  /** What Previous/Next or the comments panel showed here, when it is not selected instead (drawn points). */
  readonly marked: PageRect | null;
  /** A PNG or JPEG dropped on the page, at the drop point (drawn points, kept on the page). */
  readonly onImageDrop: ImageDrop;
  /** The "Edit content" mode's pointer handling; `null` while the mode is off. */
  readonly content?: ContentInput | null;
  /** This page's parse in the mode. */
  readonly contentState?: PageContentState;
  /** The item under the pointer on this page, and the selected one when it is on this page. */
  readonly contentHovered?: ContentItem | null;
  readonly contentSelected?: ContentItem | null;
  /** The several items selected on this page, or `null`. */
  readonly contentGroup?: readonly ContentItem[] | null;
  /** The selected run's toolbar and editor, on its page only. */
  readonly contentOverlay?: ReactNode;
  /** Whether the next press on the content is for a copied format. */
  readonly contentArmed?: boolean;
  /** A form field armed to be placed or moved (T-270): the next click on the page is it. */
  readonly fieldPlacement?: FieldPlacementInput | null;
}

/** What the drawing layer needs from the viewer, the same for every page. */
export interface DrawingInput {
  readonly tool: ArmedTool;
  readonly color: Rgb;
  /** The line it draws; `null` when it draws none. */
  readonly stroke: StrokeStyle | null;
  /** The size of the text of the box it places. */
  readonly textSizePt?: number;
  readonly busy: boolean;
  readonly onGesture: (pageIndex: number, pageKey: string, tool: ArmedTool, gesture: Gesture) => void;
}

export const PageSlot = memo(function PageSlot(props: PageSlotProps) {
  const { engine, document, index, page, pageKey, paintKey, hideAnnotations, annotations, stampImages, slot, dpi, label, scale } = props;
  const { hits, currentHit, selection, textInput, drawing, editing, selectedId, marked, onImageDrop } = props;
  const { content, contentState, contentHovered = null, contentSelected = null, contentGroup = null, contentOverlay = null, contentArmed = false } = props;
  const { fieldPlacement = null } = props;
  const placing = fieldPlacement && (fieldPlacement.pageIndex === null || fieldPlacement.pageIndex === index) ? fieldPlacement : null;
  const t = useT();
  const render = usePageRender(engine, document, index, dpi, pageKey, paintKey, hideAnnotations);
  const { shown: shownAnnotations, drag } = useAnnotationDrag(annotations, page, pageKey, scale, editing);
  const shown = render.status === 'rendered' ? render.page : render.status === 'rendering' ? render.previous : undefined;
  // An image dropped here is stamped, not opened: claiming the drop
  // (`preventDefault`) tells the workspace's window-wide listener, which sees
  // it next, to open nothing. A drop with a PDF in it is still the workspace's.
  // The drop point is kept on the page, as a click's is (`finishGesture`).
  const dropped = (event: DragEvent<HTMLDivElement>) => {
    const file = stampFileOf([...(event.dataTransfer?.files ?? [])]);
    if (!file) return;
    event.preventDefault();
    const box = event.currentTarget.getBoundingClientRect();
    const point = toPagePoint(event.clientX - box.left, event.clientY - box.top, scale);
    onImageDrop(index, pageKey, clampPoint(point, page), file);
  };
  return (
    <div
      className="page-slot"
      style={{ top: slot.top, left: slot.left, width: slot.width, height: slot.height }}
      // E2E waits on these: which page, and whether its bitmap is current.
      data-page={index + 1}
      data-state={render.status}
      data-dpi={dpi}
      onDrop={dropped}
    >
      {shown && <PageCanvas page={shown} label={label} />}
      <AnnotationLayer page={page} annotations={shownAnnotations} stampImages={stampImages} />
      <TextLayer
        pageIndex={index}
        scale={scale}
        hits={hits}
        currentHit={currentHit}
        selection={selection}
        input={drawing ? null : textInput}
      />
      {editing && shownAnnotations.length > 0 && (
        <AnnotationEditLayer
          annotations={shownAnnotations}
          pageKey={pageKey}
          scale={scale}
          selectedId={selectedId}
          input={editing}
          drag={drag}
        />
      )}
      {marked && <AnnotationRing rect={marked} scale={scale} />}
      {drawing && (
        <DrawingLayer
          pageIndex={index}
          page={page}
          pageKey={pageKey}
          scale={scale}
          tool={drawing.tool}
          color={drawing.color}
          stroke={drawing.stroke}
          textSizePt={drawing.textSizePt}
          busy={drawing.busy}
          onGesture={drawing.onGesture}
        />
      )}
      {placing && <FieldPlacementLayer pageIndex={index} page={page} pageKey={pageKey} scale={scale} input={placing} />}
      {content && (
        <ContentLayer
          pageIndex={index}
          page={page}
          scale={scale}
          state={contentState}
          hovered={contentHovered}
          selected={contentSelected}
          group={contentGroup}
          input={content}
          armed={contentArmed}
        >
          {contentOverlay}
        </ContentLayer>
      )}
      {render.status === 'failed' && (
        <p className="page-slot__error" role="alert">{t('viewer.renderFailed', { reason: render.message })}</p>
      )}
    </div>
  );
});
