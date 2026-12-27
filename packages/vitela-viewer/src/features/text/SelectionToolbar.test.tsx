import { cleanup, fireEvent, render, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LocaleProvider } from '../../i18n/LocaleContext';
import type { Rect } from '../viewer/layout';
import { SelectionToolbar } from './SelectionToolbar';
import type { MarkupControls } from './MarkupButtons';

afterEach(cleanup);

const lines: Rect[] = [{ left: 100, top: 200, width: 80, height: 20 }];
const view: Rect = { left: 0, top: 0, width: 800, height: 600 };

function bar(markup: Partial<MarkupControls> = {}, locale: 'en' | 'es' = 'en') {
  const onCopy = vi.fn();
  const onMark = vi.fn();
  const onFocusLost = vi.fn();
  const element = (changes: Partial<MarkupControls> = {}) => (
    <LocaleProvider locale={locale}>
      <SelectionToolbar
        lines={lines}
        view={view}
        onCopy={onCopy}
        markup={{ allowed: true, canMark: true, onMark, ...markup, ...changes }}
        onFocusLost={onFocusLost}
      />
    </LocaleProvider>
  );
  const shown = render(element());
  return { ...shown, change: (changes: Partial<MarkupControls>) => shown.rerender(element(changes)), onCopy, onMark, onFocusLost };
}

const names = (toolbar: HTMLElement) => within(toolbar).getAllByRole('button').map((button) => button.textContent);

describe('SelectionToolbar', () => {
  it('copies and marks up the selection, without taking the focus when it appears', () => {
    const { getByRole, onCopy, onMark } = bar();
    const toolbar = getByRole('toolbar', { name: 'Selection actions' });
    expect(document.activeElement).toBe(document.body);
    expect(names(toolbar)).toEqual(['Copy', 'Highlight', 'Underline', 'Strikeout']);
    for (const button of within(toolbar).getAllByRole('button')) fireEvent.click(button);
    expect(onCopy).toHaveBeenCalledTimes(1);
    expect(onMark.mock.calls).toEqual([['highlight'], ['underline'], ['strikeout']]);
  });

  it('offers only Copy when the PDF does not allow annotations', () => {
    const { getByRole } = bar({ allowed: false });
    expect(names(getByRole('toolbar'))).toEqual(['Copy']);
  });

  it('keeps the markup buttons focusable, but inert, while a step runs', () => {
    const { getByRole, onMark } = bar({ canMark: false });
    const highlight = getByRole('button', { name: 'Highlight' });
    expect(highlight).toHaveProperty('disabled', false);
    expect(highlight.getAttribute('aria-disabled')).toBe('true');
    fireEvent.click(highlight);
    expect(onMark).not.toHaveBeenCalled();
  });

  it('is not the page: a press on it reaches nothing behind', () => {
    const pressed = vi.fn();
    const { getByRole } = render(
      <div onPointerDown={pressed} onDoubleClick={pressed}>
        <SelectionToolbar lines={lines} view={view} onCopy={() => {}} markup={{ allowed: true, canMark: true, onMark: () => {} }} onFocusLost={() => {}} />
      </div>,
    );
    fireEvent.pointerDown(getByRole('button', { name: 'Copy' }));
    fireEvent.doubleClick(getByRole('toolbar'));
    expect(pressed).not.toHaveBeenCalled();
  });

  it('hands the focus over when it goes away with it, or when its markup buttons do', () => {
    const first = bar();
    first.getByRole('button', { name: 'Underline' }).focus();
    first.change({ allowed: false });
    expect(first.onFocusLost).toHaveBeenCalledTimes(1);
    first.getByRole('button', { name: 'Copy' }).focus();
    first.unmount();
    expect(first.onFocusLost).toHaveBeenCalledTimes(2);

    const second = bar();
    second.unmount();
    expect(second.onFocusLost).not.toHaveBeenCalled();
  });

  it('speaks Spanish', () => {
    const { getByRole } = bar({}, 'es');
    expect(names(getByRole('toolbar', { name: 'Acciones de la selección' }))).toEqual(['Copiar', 'Resaltar', 'Subrayar', 'Tachar']);
  });
});
