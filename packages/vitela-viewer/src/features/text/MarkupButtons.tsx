// Highlight, Underline and Strikeout over the text selection: the same
// buttons in Annotate's panel and in the toolbar floating by the selection
// (and the same list, `MARKUP`, in its right-click menu).
// Presentational.
//
// They are `aria-disabled`, not `disabled`: a button that turns disabled
// under the keyboard focus (the selection is dropped once marked) would drop
// the focus to the page.

import type { MarkupKind } from '@vitela/core';
import type { en } from '../../i18n/messages/text';
import { useT } from '../../i18n/LocaleContext';

/** The markup actions over the text selection. */
export interface MarkupControls {
  /** `false` when the document forbids annotations. */
  readonly allowed: boolean;
  /** There is a selection to mark and no edit, undo or redo is still running. */
  readonly canMark: boolean;
  readonly onMark: (kind: MarkupKind) => void;
}

export const MARKUP: readonly { readonly kind: MarkupKind; readonly label: keyof typeof en }[] = [
  { kind: 'highlight', label: 'text.highlight' },
  { kind: 'underline', label: 'text.underline' },
  { kind: 'strikeout', label: 'text.strikeout' },
];

interface MarkupButtonsProps {
  readonly enabled: boolean;
  readonly onMark: (kind: MarkupKind) => void;
  /** The id of the note saying why they are off. */
  readonly describedBy?: string;
}

export function MarkupButtons({ enabled, onMark, describedBy }: MarkupButtonsProps) {
  const t = useT();
  return MARKUP.map(({ kind, label }) => (
    <button
      key={kind}
      type="button"
      className={`markup-button markup-button--${kind}`}
      aria-disabled={!enabled}
      aria-describedby={describedBy}
      onClick={enabled ? () => onMark(kind) : undefined}
    >
      {t(label)}
    </button>
  ));
}
