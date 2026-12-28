// The selected text's right-click menu: Copy, Find in document (which Linux
// keeps in its selection toolbar's More menu), Highlight, Underline and
// Strikeout, in Linux's order. As there, what is not possible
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
  readonly onFind: () => void;
  readonly markup: MarkupControls;
  readonly onReturnFocus: () => void;
  readonly onClose: () => void;
}

export function SelectionMenu({ anchor, over, onCopy, onFind, markup, onReturnFocus, onClose }: SelectionMenuProps) {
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
      tools={[{ label: t('text.copy'), onSelect: onCopy }, { label: t('text.find'), onSelect: onFind }, ...marks]}
      anchor={anchor}
      over={over}
      onReturnFocus={onReturnFocus}
      onClose={onClose}
    />
  );
}
