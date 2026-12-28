// What the "Edit content" mode lays over the selected image (B26 T-260):
// eight resize handles on its box — a corner keeps the proportions, Shift
// frees them, a side changes one dimension; the four corners alone, which
// always keep them, for an image that leans on its page: any other box would
// slant it, as the Linux shell has it — with the box it would take
// drawn while a handle is dragged, and a small toolbar with Replace,
// Crop, Duplicate and Delete. Presentational: the box a drag ends in is reported, what it
// records is the container's (`useImageEditing`). Moving the image is a drag
// of its body, which the content layer itself reports.

import type { ContentImage, PageRect } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { DuplicateButton } from './DuplicateButton';
import { ItemToolbar } from './ItemToolbar';
import { CORNER_HANDLES, IMAGE_HANDLES, resizedRect, type ImageHandle } from './images';
import { ResizeHandles, useHandleDrag, type BoxOf } from './ResizeHandles';
import type { SnapPage } from './snapping';

interface ImageOverlayProps {
  readonly image: ContentImage;
  /** Whether its sides do not run along the page's; `null` until it is known: then nothing that would slant it is asked for. */
  readonly oblique: boolean | null;
  /** CSS px per PDF point. */
  readonly scale: number;
  /** Its page, whose edges a resize snaps to. */
  readonly snapTo?: SnapPage;
  /** Another step is still running: nothing can be asked for yet. */
  readonly busy: boolean;
  /** Whether the core said the image can be replaced (`false` while it is asked, or refused). */
  readonly replaceable: boolean;
  /** Why it cannot, as the core's sentence; `null` when it can or is still being asked. */
  readonly replaceRefusal?: string | null;
  /** A handle was dragged and let go: the box the image is to take, on the page as drawn. */
  readonly onResize: (rect: PageRect) => void;
  readonly onReplace: () => void;
  /** Copies it beside itself; absent: no button. */
  readonly onDuplicate?: () => void;
  /** Begins a crop, or says why it cannot; absent: no button. */
  readonly onCrop?: () => void;
  /** Whether it cannot be cropped now. */
  readonly cropOff?: boolean;
  /** Why not, if it is known. */
  readonly cropRefusal?: string | null;
  readonly onRemove: () => void;
}

export function ImageOverlay({ image, oblique, scale, snapTo, busy, replaceable, replaceRefusal = null, onResize, onReplace, onDuplicate, onCrop, cropOff = false, cropRefusal = null, onRemove }: ImageOverlayProps) {
  const t = useT();
  // A corner keeps the proportions; Shift frees them.
  const keeps = (handle: ImageHandle, shift: boolean) => CORNER_HANDLES.includes(handle) && !(shift && oblique === false);
  const boxOf: BoxOf = (handle, dx, dy, shift) => {
    if (oblique !== false && !CORNER_HANDLES.includes(handle)) return image.rect;
    return resizedRect(image.rect, handle, dx, dy, !keeps(handle, shift));
  };
  const handles = oblique ? CORNER_HANDLES : IMAGE_HANDLES;
  const resized = (rect: PageRect) => {
    if (rect !== image.rect) onResize(rect);
  };
  const drag = useHandleDrag({ item: image, boxOf, keeps, scale, onResize: resized, offered: busy ? [] : handles, snapTo });
  const { preview } = drag;
  return (
    <>
      <ResizeHandles rect={image.rect} scale={scale} handles={handles} drag={drag} busy={busy} />
      {!preview && (
        <ItemToolbar label={t('content.image')} rect={image.rect} scale={scale}>
          <button
            type="button"
            aria-label={t('content.replaceImage')}
            aria-disabled={busy || !replaceable ? 'true' : undefined}
            title={replaceRefusal ?? undefined}
            onClick={() => {
              if (!busy) onReplace();
            }}
          >
            {t('content.replace')}
          </button>
          {onCrop && (
            <button type="button" aria-disabled={cropOff ? 'true' : undefined} title={cropRefusal ?? undefined} onClick={onCrop}>
              {t('content.crop')}
            </button>
          )}
          {onDuplicate && <DuplicateButton busy={busy} onDuplicate={onDuplicate} />}
          <button type="button" aria-label={t('content.deleteImage')} disabled={busy} onClick={onRemove}>
            {t('content.delete')}
          </button>
        </ItemToolbar>
      )}
    </>
  );
}
