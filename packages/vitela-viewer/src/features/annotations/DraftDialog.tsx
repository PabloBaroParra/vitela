// The dialog of a note or text box waiting for its text: the note's plain
// text area, or the text box's with the core's layout previewed under it.

import type { Engine } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { FreeTextDialog } from './FreeTextDialog';
import { TextDialog } from './TextDialog';
import type { Draft } from './useDrawing';

interface DraftDialogProps {
  readonly engine: Engine;
  readonly draft: Draft;
  readonly onChange: () => void;
  readonly onSubmit: (text: string) => void;
  readonly onCancel: () => void;
}

export function DraftDialog({ engine, draft, onChange, onSubmit, onCancel }: DraftDialogProps) {
  const t = useT();
  const shared = { busy: draft.busy, error: draft.error, onChange, onSubmit, onCancel };
  if (draft.tool === 'note') {
    return (
      <TextDialog
        title={t('annotations.noteTitle')}
        label={t('annotations.noteField')}
        submit={t('annotations.noteSubmit')}
        {...shared}
      />
    );
  }
  return (
    <FreeTextDialog
      engine={engine}
      title={t('annotations.freeTextTitle')}
      submit={t('annotations.freeTextSubmit')}
      frame={draft.frame}
      {...shared}
    />
  );
}
