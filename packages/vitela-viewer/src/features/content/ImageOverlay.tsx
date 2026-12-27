// What the "Edit content" mode lays over the selected image (B26 T-260):
// eight resize handles on its box — a corner keeps the proportions, Shift
// frees them, a side changes one dimension — with the box it would take
// drawn while a handle is dragged, and a small toolbar with Replace,
// Duplicate and Delete. Presentational: the box a drag ends in is reported, what it
// records is the container's (`useImageEditing`). Moving the image is a drag
// of its body, which the content layer itself reports.

import type { ContentImage, PageRect } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { DuplicateButton } from './DuplicateButton';
import { ItemToolbar } from './ItemToolbar';
import { IMAGE_HANDLES, resizedRect } from './images';
import { ResizeHandles, useHandleDrag } from './ResizeHandles';

interface ImageOverlayProps {
  readonly image: ContentImage;
  /** CSS px per PDF point. */
  readonly scale: number;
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
  readonly onRemove: () => void;
}

export function ImageOverlay({ image, scale, busy, replaceable, replaceRefusal = null, onResize, onReplace, onDuplicate, onRemove }: ImageOverlayProps) {
  const t = useT();
  // A corner keeps the proportions; Shift frees them.
  const drag = useHandleDrag((handle, dx, dy, shift) => resizedRect(image.rect, handle, dx, dy, shift), scale, onResize);
  const { preview } = drag;
  return (
    <>
      <ResizeHandles rect={image.rect} scale={scale} handles={IMAGE_HANDLES} drag={drag} busy={busy} />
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
          {onDuplicate && <DuplicateButton busy={busy} onDuplicate={onDuplicate} />}
          <button type="button" aria-label={t('content.deleteImage')} disabled={busy} onClick={onRemove}>
            {t('content.delete')}
          </button>
        </ItemToolbar>
      )}
    </>
  );
}
