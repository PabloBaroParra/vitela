// The small toolbar floating by a finished text selection: Copy and, unless
// the document forbids annotations, the markup buttons. Placed on the pages
// (so it scrolls with them) at its own size whatever the zoom; it measures
// itself to be placed (`placeToolbar`). Presentational.

import { useLayoutEffect, useRef, useState } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { useKeepFocus } from '../annotations/useKeepFocus';
import type { Rect } from '../viewer/layout';
import { MarkupButtons, type MarkupControls } from './MarkupButtons';
import { placeToolbar, VIEW_MARGIN } from './toolbarPlacement';

interface SelectionToolbarProps {
  /** The selected lines, and the part of the pages that shows: CSS px in the pages' content. */
  readonly lines: readonly Rect[];
  readonly view: Rect;
  readonly onCopy: () => void;
  readonly markup: MarkupControls;
  /** The focused control went away. */
  readonly onFocusLost: () => void;
}

export function SelectionToolbar({ lines, view, onCopy, markup, onFocusLost }: SelectionToolbarProps) {
  const t = useT();
  const toolbar = useRef<HTMLDivElement>(null);
  useKeepFocus(toolbar, onFocusLost);
  const [size, setSize] = useState({ width: 0, height: 0 });
  // After every commit, before paint: its labels and the room it has decide its size.
  useLayoutEffect(() => {
    const { offsetWidth: width, offsetHeight: height } = toolbar.current!;
    setSize((prior) => (prior.width === width && prior.height === height ? prior : { width, height }));
  });
  const { x, y } = placeToolbar(lines, view, size);
  return (
    <div
      ref={toolbar}
      className="selection-toolbar"
      role="toolbar"
      aria-label={t('text.selectionToolbar')}
      style={{ left: x, top: y, maxWidth: view.width - 2 * VIEW_MARGIN }}
      // The toolbar is not the page: a press on it selects nothing and lets nothing go.
      onPointerDown={(event) => event.stopPropagation()}
      onDoubleClick={(event) => event.stopPropagation()}
    >
      <button type="button" onClick={onCopy}>
        {t('text.copy')}
      </button>
      {markup.allowed && <Marks markup={markup} onFocusLost={onFocusLost} />}
    </div>
  );
}

/** The markup buttons, which may go on their own: the core can refuse a markup the open said was allowed. */
function Marks({ markup, onFocusLost }: Pick<SelectionToolbarProps, 'markup' | 'onFocusLost'>) {
  const group = useRef<HTMLSpanElement>(null);
  useKeepFocus(group, onFocusLost);
  return (
    <span ref={group} className="selection-toolbar__marks">
      <MarkupButtons enabled={markup.canMark} onMark={markup.onMark} />
    </span>
  );
}
