// What the "Edit content" mode draws over one page (B26 T-258b..T-263): a new
// line being typed there, an open paragraph editor, else the selected item's
// views — a run's editor or toolbar, an image's or a path's handles and
// toolbar, or an image's crop. Presentational wiring of `useContentEditing`'s containers onto
// their views; the viewer mounts it inside that page's slot. Every busy flag
// it hands down already counts a cut being read (`clipping`).

import type { PageSize, RenderedPage } from '@vitela/core';
import type { ContentEditing } from './ContentEditing';
import { CropOverlay } from './CropOverlay';
import { ImageOverlay } from './ImageOverlay';
import { PathOverlay } from './PathOverlay';
import { TextBlockEditor } from './TextBlockEditor';
import { TextInsertEditor } from './TextInsertEditor';
import { TextRunOverlay, textRunOverlayPage } from './TextRunOverlay';

interface ContentOverlayProps {
  readonly editing: ContentEditing;
  readonly pageIndex: number;
  readonly scale: number;
  readonly pages: readonly PageSize[];
  readonly focusPages: () => void;
  /** Draws a page as it is drawn there, with nothing of one image hidden. */
  readonly renderWhole: (pageIndex: number, imageId: number) => Promise<RenderedPage>;
}

/**
 * What is drawn over page `pageIndex`: a new line being typed there, and an
 * open paragraph editor, else the selected item's run editor and toolbar, or
 * an image's or a path's handles and toolbar.
 */
export function ContentOverlay({ editing, pageIndex, scale, pages, focusPages, renderWhole }: ContentOverlayProps) {
  const { insertion, paragraphs } = editing;
  const rotationDegrees = pages[pageIndex]?.rotationDegrees ?? 0;
  const inserting = insertion.editor?.pageIndex === pageIndex ? insertion.editor : null;
  const paragraph = paragraphs.editor;
  return (
    <>
      {inserting && (
        <TextInsertEditor
          key={`${inserting.pageKey}@${inserting.at.x},${inserting.at.y}`}
          editor={inserting}
          scale={scale}
          rotationDegrees={rotationDegrees}
          onCommit={insertion.commit}
          onCancel={insertion.cancel}
          onType={insertion.typing}
          onAttach={insertion.attach}
          onDetach={insertion.detach}
        />
      )}
      {paragraph ? (
        paragraph.pageIndex === pageIndex && (
          <TextBlockEditor
            key={`${paragraph.pageKey}#${paragraph.block.runIds.join(',')}`}
            editor={paragraph}
            scale={scale}
            rotationDegrees={rotationDegrees}
            onCommit={paragraphs.commit}
            onCancel={paragraphs.cancel}
            onType={paragraphs.typing}
            onAttach={paragraphs.attach}
            onDetach={paragraphs.detach}
          />
        )
      ) : (
        <SelectedItemOverlay editing={editing} pageIndex={pageIndex} scale={scale} pages={pages} focusPages={focusPages} renderWhole={renderWhole} />
      )}
    </>
  );
}

/** The selected item's views over page `pageIndex`: the run's editor or toolbar, or the image's or path's handles. */
function SelectedItemOverlay({ editing, pageIndex, scale, pages, focusPages, renderWhole }: ContentOverlayProps) {
  const { content, textRuns, paragraphs, images, paths, duplicate, transform, crop, openImagePicker } = editing;
  const onDuplicate = () => {
    duplicate.duplicateByButton();
    focusPages();
  };
  const state = content.stateAt(pageIndex);
  const page = pages[pageIndex];
  const snapTo = page && { ...page, content: state?.status === 'ready' ? state.content : null };
  if (textRunOverlayPage(textRuns) === pageIndex) {
    return (
      <TextRunOverlay
        textRuns={textRuns}
        scale={scale}
        pages={pages}
        focusPages={focusPages}
        onEditParagraph={paragraphs.paragraph ? paragraphs.open : undefined}
        onDuplicate={onDuplicate}
      />
    );
  }
  if (paths.path?.pageIndex === pageIndex) {
    return (
      <PathOverlay
        path={paths.path}
        scale={scale}
        snapTo={snapTo}
        busy={paths.busy}
        onResize={(rect) => {
          paths.resize(rect);
          focusPages();
        }}
        onDuplicate={onDuplicate}
        onRemove={() => {
          paths.remove();
          focusPages();
        }}
      />
    );
  }
  if (images.image?.pageIndex !== pageIndex) return null;
  if (crop.frame) return <CropOverlay crop={crop} frame={crop.frame} scale={scale} renderWhole={renderWhole} />;
  return (
    <ImageOverlay
      oblique={transform.oblique}
      image={images.image}
      scale={scale}
      snapTo={snapTo}
      busy={images.busy}
      replaceable={images.replaceable}
      replaceRefusal={images.replaceRefusal}
      onResize={(rect) => {
        images.resize(rect);
        focusPages();
      }}
      onReplace={() => images.replace(openImagePicker)}
      onDuplicate={onDuplicate}
      onCrop={crop.beside.start}
      cropOff={crop.view?.off ?? true}
      cropRefusal={crop.view?.why}
      onRemove={() => {
        images.remove();
        focusPages();
      }}
    />
  );
}
