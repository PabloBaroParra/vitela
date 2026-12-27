// The small toolbar by the selected text run (B26 T-259): Edit text, Edit
// paragraph when the run is part of one (T-261), the bold / italic / underline toggles (pressed when the run looks that way,
// a queued restyle included), Duplicate and Delete. A style the core cannot take off
// (a bold font whose page has no regular sibling) is not offered off.
// Presentational.

import type { ContentRun, TextRunLookState } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { DuplicateButton } from './DuplicateButton';
import { ItemToolbar } from './ItemToolbar';
import type { FaceToggle } from './textRuns';

interface TextRunToolbarProps {
  readonly run: ContentRun;
  /** CSS px per PDF point. */
  readonly scale: number;
  /** How the run looks now; `null` while it is read, or when the file cannot say. */
  readonly look: TextRunLookState | null;
  /** Another step is still running: nothing can be asked for yet. */
  readonly busy: boolean;
  readonly onEdit: () => void;
  /** Opens the editor over the run's whole paragraph; absent for a run on one line. */
  readonly onEditParagraph?: () => void;
  readonly onToggle: (face: FaceToggle) => void;
  /** Copies it beside itself; absent: no button. */
  readonly onDuplicate?: () => void;
  readonly onRemove: () => void;
}

const FACES: readonly { readonly face: FaceToggle; readonly label: 'content.bold' | 'content.italic' | 'content.underline'; readonly glyph: string }[] = [
  { face: 'bold', label: 'content.bold', glyph: 'B' },
  { face: 'italic', label: 'content.italic', glyph: 'I' },
  { face: 'underline', label: 'content.underline', glyph: 'U' },
];

export function TextRunToolbar({ run, scale, look, busy, onEdit, onEditParagraph, onToggle, onDuplicate, onRemove }: TextRunToolbarProps) {
  const t = useT();
  const removable = (face: FaceToggle) =>
    !look || !look[face] || (face === 'bold' ? look.canRemoveBold : face === 'italic' ? look.canRemoveItalic : true);
  return (
    <ItemToolbar label={t('content.textRun')} rect={run.rect} scale={scale}>
      <button type="button" disabled={busy || !run.editable} onClick={onEdit}>
        {t('content.editText')}
      </button>
      {onEditParagraph && (
        <button type="button" disabled={busy || !run.editable} onClick={onEditParagraph}>
          {t('content.editParagraph')}
        </button>
      )}
      {FACES.map(({ face, label, glyph }) => (
        <button
          key={face}
          type="button"
          className={`text-run-toolbar__face text-run-toolbar__face--${face}`}
          aria-label={t(label)}
          title={t(label)}
          aria-pressed={look ? look[face] : false}
          disabled={busy || !look || !removable(face)}
          onClick={() => onToggle(face)}
        >
          {glyph}
        </button>
      ))}
      {onDuplicate && <DuplicateButton busy={busy} onDuplicate={onDuplicate} />}
      <button type="button" disabled={busy} onClick={onRemove}>
        {t('content.delete')}
      </button>
    </ItemToolbar>
  );
}
