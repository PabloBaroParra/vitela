// The page in view, as a number to type over (the Linux shell's
// page_field.rs): Enter goes to the page and leaves the field; Escape, or
// leaving it any other way, puts the page in view back. A number the document
// has no page for goes nowhere: it is put back, selected for another try, and
// handed to `onRefused`, which says so. While the field has the focus the
// number stays as typed, whatever scrolls. Presentational.

import { useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { parsePage } from './pageNumber';

export interface PageFieldProps {
  /** The page in view, from 1. */
  readonly page: number;
  readonly pageCount: number;
  readonly onGo: (pageIndex: number) => void;
  /** Enter on a page or Escape: the focus goes to the pages. */
  readonly onLeave: () => void;
  /** What was typed names no page; `null` once that is over. */
  readonly onRefused: (typed: string | null) => void;
  /** The id of what says so, while it does. */
  readonly refusalId?: string;
}

export function PageField({ page, pageCount, onGo, onLeave, onRefused, refusalId }: PageFieldProps) {
  const t = useT();
  const input = useRef<HTMLInputElement>(null);
  /** What the field holds while it has the focus. */
  const [typed, setTyped] = useState<string | null>(null);
  // The press that gives the focus would put the caret over the selection.
  const pressed = useRef(false);

  // Selected once the number put back is in the field.
  const [refusals, setRefusals] = useState(0);
  useLayoutEffect(() => {
    if (refusals > 0) input.current?.select();
  }, [refusals]);

  const leave = () => {
    setTyped(null);
    onLeave();
  };

  const enter = () => {
    const index = parsePage(typed ?? String(page), pageCount);
    if (index !== null) {
      onGo(index);
      leave();
      return;
    }
    onRefused(typed);
    setTyped(String(page));
    setRefusals((count) => count + 1);
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing || (event.key !== 'Enter' && event.key !== 'Escape')) return;
    // Escape here is not the armed tool's, nor the selection's.
    event.preventDefault();
    event.stopPropagation();
    if (event.key === 'Enter') enter();
    else leave();
  };

  return (
    <span className="page-field">
      <input
        ref={input}
        type="text"
        className="page-field__input"
        style={{ width: `calc(${Math.max(2, String(pageCount).length)}ch + 8px)` }}
        value={typed ?? page}
        // The whole keyboard on a phone: an iPhone's number pad has no Enter.
        enterKeyHint="go"
        autoComplete="off"
        maxLength={12}
        aria-label={t('viewer.goToPage')}
        title={t('viewer.goToPage')}
        aria-describedby={refusalId}
        onFocus={(event) => {
          setTyped(String(page));
          event.currentTarget.select();
        }}
        onPointerDown={(event) => {
          pressed.current = document.activeElement !== event.currentTarget;
        }}
        onClick={(event) => {
          if (pressed.current) event.currentTarget.select();
          pressed.current = false;
        }}
        onChange={(event) => {
          setTyped(event.target.value);
          onRefused(null);
        }}
        onBlur={() => {
          setTyped(null);
          onRefused(null);
        }}
        onKeyDown={onKeyDown}
      />
      <span aria-hidden="true">{`/ ${pageCount}`}</span>
      <span className="visually-hidden" aria-live="polite">
        {t('viewer.pageOf', { page, total: pageCount })}
      </span>
    </span>
  );
}
