// What the "Edit content" mode lays over the selected vector path (B26
// T-263): its resize handles — eight on a shape, a corner free unless Shift
// keeps the proportions; two at the ends of a rule, which stays flat — with
// the box it would take drawn while a handle is dragged, and a small toolbar
// with Duplicate and Delete. Presentational: the box a drag ends in is reported, what it
// records is the container's (`usePathEditing`). Moving the path is a drag of
// its body, which the content layer itself reports.

import type { ContentPath, PageRect } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { DuplicateButton } from './DuplicateButton';
import { ItemToolbar } from './ItemToolbar';
import { CORNER_HANDLES } from './images';
import { pathHandles, resizedPathRect } from './paths';
import { ResizeHandles, useHandleDrag } from './ResizeHandles';
import type { SnapPage } from './snapping';

interface PathOverlayProps {
  readonly path: ContentPath;
  /** CSS px per PDF point. */
  readonly scale: number;
  /** Its page, whose edges a resize snaps to. */
  readonly snapTo?: SnapPage;
  /** Another step is still running, or a cut is being read: nothing can be asked for yet. */
  readonly busy: boolean;
  /** A handle was dragged and let go: the box the path is to take, on the page as drawn. */
  readonly onResize: (rect: PageRect) => void;
  /** Copies it beside itself; absent: no button. */
  readonly onDuplicate?: () => void;
  readonly onRemove: () => void;
}

export function PathOverlay({ path, scale, snapTo, busy, onResize, onDuplicate, onRemove }: PathOverlayProps) {
  const t = useT();
  const handles = pathHandles(path.rect);
  const drag = useHandleDrag({
    item: path,
    boxOf: (handle, dx, dy, shift) => resizedPathRect(path.rect, handle, dx, dy, shift),
    keeps: (handle, shift) => shift && CORNER_HANDLES.includes(handle),
    scale,
    onResize,
    offered: busy ? [] : handles,
    snapTo,
  });
  return (
    <>
      <ResizeHandles rect={path.rect} scale={scale} handles={handles} drag={drag} busy={busy} />
      {!drag.preview && (
        <ItemToolbar label={t('content.shape')} rect={path.rect} scale={scale}>
          {onDuplicate && <DuplicateButton busy={busy} onDuplicate={onDuplicate} />}
          <button type="button" aria-label={t('content.deleteShape')} disabled={busy} onClick={onRemove}>
            {t('content.delete')}
          </button>
        </ItemToolbar>
      )}
    </>
  );
}
