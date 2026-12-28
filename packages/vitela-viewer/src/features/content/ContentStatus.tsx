// The "Edit content" mode's status block in the tools panel (B26
// T-258b), there only while the mode is on. Presentational.
//
// The mode is turned on and off from the workspace's Tools menu (a
// `menuitemcheckbox`): the viewer's toolbar rows have no room left for a
// button at 1280 px or at 390 px. This row says what was selected, or how
// to select, in a polite live region, and has the one way out on the page
// itself: Done. Insert text (T-261) and Insert image (T-260) sit beside it:
// the content mode's own actions that need no selection; and Copy, Cut and
// Paste (T-262), enabled while there is something selected or a clip; and
// Duplicate: several items have no toolbar of their own over the page. How the
// selected text looks (`TextLookControls`), giving that to another
// (`FormatControls`), the order of what is selected (`OrderControls`), where it
// is and how large (`FrameControls`), mirroring and turning it
// (`TransformControls`) and cropping it (`CropControls`) go over the status line: a sentence longer or shorter moves none of them from
// under a finger.

import type { ReactNode } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { duplicateShortcut } from '../annotations/editKeys';
import { isApplePlatform } from '../document/historyKeys';
import { keepField } from './keepField';

interface ContentStatusProps {
  /** `null` while the mode is off. */
  readonly status: string | null;
  readonly onDone: () => void;
  /** The size and the colour of the selected text; absent without any. */
  readonly textLook?: ReactNode;
  /** Copy format; absent without a text to copy it from. */
  readonly format?: ReactNode;
  /** What is painted over what of the selected content; absent without any. */
  readonly order?: ReactNode;
  /** Where the selected content is and how large; absent without any. */
  readonly frame?: ReactNode;
  /** Mirroring and turning the selected content; absent without any. */
  readonly transform?: ReactNode;
  /** Cropping the selected image; absent without one. */
  readonly crop?: ReactNode;
  /** Arms the next press on a page to open a new line of text there (T-261); pressed again, disarms. */
  readonly onInsertText?: () => void;
  /** Whether Insert text waits for a press on a page. */
  readonly insertingText?: boolean;
  /** Picks an image and arms the next press on a page to place it (T-260); pressed again, disarms. */
  readonly onInsertImage?: () => void;
  /** Whether an insert waits for a press on a page. */
  readonly inserting?: boolean;
  /** The content clipboard's buttons (T-262); absent: none. */
  readonly clipboard?: ClipboardButtons;
  /** Copies what is selected beside it; absent: no button. */
  readonly onDuplicate?: () => void;
  /** Whether it may be pressed now. */
  readonly canDuplicate?: boolean;
}

/** What the Copy, Cut and Paste buttons do, and whether each may be pressed now. */
export interface ClipboardButtons {
  readonly canCopy: boolean;
  readonly canPaste: boolean;
  readonly onCopy: () => void;
  readonly onCut: () => void;
  readonly onPaste: () => void;
}

export function ContentStatus({
  status,
  onDone,
  textLook,
  format,
  order,
  frame,
  transform,
  crop,
  onInsertText,
  insertingText = false,
  onInsertImage,
  inserting = false,
  clipboard,
  onDuplicate,
  canDuplicate = false,
}: ContentStatusProps) {
  const t = useT();
  if (status === null) return null;
  const keep = keepField('.content-status');
  return (
    <div className="content-status" role="group" aria-label={t('content.mode')}>
      {textLook}
      {format}
      {order}
      {frame}
      {transform}
      {crop}
      <p className="content-status__text" role="status" aria-live="polite">
        {status}
      </p>
      {onInsertText && (
        <button type="button" className="content-status__insert" aria-pressed={insertingText} onClick={onInsertText}>
          {t('content.insertText')}
        </button>
      )}
      {onInsertImage && (
        <button type="button" className="content-status__insert" aria-pressed={inserting} onClick={onInsertImage}>
          {t('content.insertImage')}
        </button>
      )}
      {clipboard && (
        <div className="content-status__clipboard" role="group" aria-label={t('content.clipboard')} {...keep}>
          <button type="button" disabled={!clipboard.canCopy} onClick={clipboard.onCopy}>
            {t('content.copy')}
          </button>
          <button type="button" disabled={!clipboard.canCopy} onClick={clipboard.onCut}>
            {t('content.cut')}
          </button>
          <button type="button" disabled={!clipboard.canPaste} onClick={clipboard.onPaste}>
            {t('content.paste')}
          </button>
        </div>
      )}
      {onDuplicate && (
        <button
          type="button"
          className="content-status__duplicate"
          // Not `disabled`: off while the copy is made, it would lose the focus.
          aria-disabled={canDuplicate ? undefined : 'true'}
          aria-keyshortcuts={duplicateShortcut(isApplePlatform())}
          onMouseDown={keep.onMouseDown}
          onClick={(event) => {
            if (canDuplicate) onDuplicate();
            keep.onClick(event);
          }}
        >
          {t('content.duplicate')}
        </button>
      )}
      <button type="button" className="content-status__done" onClick={onDone}>
        {t('content.done')}
      </button>
    </div>
  );
}
