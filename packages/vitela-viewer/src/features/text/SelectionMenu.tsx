// The selected text's right-click menu: Copy, Highlight, Underline and
// Strikeout, in the order of the native shells. As there, what is not possible
// now is listed but off; a PDF that forbids annotations says so. Presentational.

import type { RefObject } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { ContextMenu } from '../../ui/ContextMenu';
import type { Anchor } from '../../ui/menuPlacement';
import { MARKUP, type MarkupControls } from './MarkupButtons';

interface SelectionMenuProps {
  /** Where it was opened, in the viewport. */
  readonly anchor: Anchor;
  /** The scrolling pages. */
  readonly over: RefObject<Element | null>;
  readonly onCopy: () => void;
  readonly markup: MarkupControls;
  readonly onReturnFocus: () => void;
  readonly onClose: () => void;
}

export function SelectionMenu({ anchor, over, onCopy, markup, onReturnFocus, onClose }: SelectionMenuProps) {
  const t = useT();
  const { allowed, canMark, onMark } = markup;
  const marks = MARKUP.map(({ kind, label }) => ({
    label: t(label),
    disabled: !allowed || !canMark,
    description: allowed ? undefined : t('text.markupBlocked'),
    onSelect: () => onMark(kind),
  }));
  return (
    <ContextMenu
      label={t('text.selectionToolbar')}
      tools={[{ label: t('text.copy'), onSelect: onCopy }, ...marks]}
      anchor={anchor}
      over={over}
      onReturnFocus={onReturnFocus}
      onClose={onClose}
    />
  );
}
