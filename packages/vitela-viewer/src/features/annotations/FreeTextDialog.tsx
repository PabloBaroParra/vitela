// The dialog of a text box's text, new or already on the page, with the
// core's layout previewed under it in the box's own frame. Container for the
// preview (it asks the engine); the rest is `TextDialog`.

import { useState } from 'react';
import type { Engine, FreeTextStyle } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import type { Size } from './drawing';
import { FreeTextPreview } from './FreeTextPreview';
import { TextDialog } from './TextDialog';
import { useFreeTextPreview } from './useFreeTextPreview';

interface FreeTextDialogProps {
  readonly engine: Engine;
  readonly title: string;
  readonly submit: string;
  readonly initialText?: string;
  /** The box's own frame (sides swapped on a quarter-turned page). */
  readonly frame: Size;
  /** The page left under the box, when it is a new one (see `useFreeTextPreview`). */
  readonly roomPt?: number;
  /** The look of the text. */
  readonly style: FreeTextStyle;
  readonly busy: boolean;
  /** The core's refusal of the text sent. */
  readonly error: string | null;
  readonly onChange: () => void;
  readonly onSubmit: (text: string) => void;
  readonly onCancel: () => void;
}

export function FreeTextDialog(props: FreeTextDialogProps) {
  const { engine, title, submit, initialText = '', frame, roomPt, style, busy, error, onChange, onSubmit, onCancel } = props;
  const t = useT();
  const [text, setText] = useState(initialText);
  const preview = useFreeTextPreview(engine, text, frame.width, frame.height, style, roomPt);
  return (
    <TextDialog
      title={title}
      label={t('annotations.textField')}
      submit={submit}
      initialText={initialText}
      busy={busy}
      // The core's answer to what was sent first; until then, what the preview found.
      error={error ?? preview.error}
      onChange={(next) => {
        setText(next);
        onChange();
      }}
      onSubmit={onSubmit}
      onCancel={onCancel}
    >
      <FreeTextPreview frame={frame} style={style} layout={preview.layout} refusal={preview.refusal} />
    </TextDialog>
  );
}
