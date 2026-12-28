import { createRef } from 'react';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LocaleProvider } from '../../i18n/LocaleContext';
import type { MarkupControls } from './MarkupButtons';
import { SelectionMenu } from './SelectionMenu';

afterEach(cleanup);

function menu(markup: Partial<MarkupControls> = {}, locale: 'en' | 'es' = 'en') {
  const onCopy = vi.fn();
  const onFind = vi.fn();
  const onMark = vi.fn();
  render(
    <LocaleProvider locale={locale}>
      <SelectionMenu
        anchor={{ left: 0, top: 0, width: 0, height: 0 }}
        over={createRef()}
        onCopy={onCopy}
        onFind={onFind}
        markup={{ allowed: true, canMark: true, onMark, ...markup }}
        onReturnFocus={() => {}}
        onClose={() => {}}
      />
    </LocaleProvider>,
  );
  return { onCopy, onFind, onMark, items: screen.getAllByRole('menuitem') };
}

const off = (items: HTMLElement[]) => items.map((item) => item.getAttribute('aria-disabled') === 'true');

describe('SelectionMenu', () => {
  it('copies, finds and marks up the selection', () => {
    const { items, onCopy, onFind, onMark } = menu();
    expect(screen.getByRole('menu', { name: 'Selection actions' })).toBeTruthy();
    expect(items.map((item) => item.textContent)).toEqual(['Copy', 'Find in document', 'Highlight', 'Underline', 'Strikeout']);
    for (const item of items) fireEvent.click(item);
    expect(onCopy).toHaveBeenCalledTimes(1);
    expect(onFind).toHaveBeenCalledTimes(1);
    expect(onMark.mock.calls).toEqual([['highlight'], ['underline'], ['strikeout']]);
  });

  it('lists the markup switched off, and why, when the PDF does not allow annotations', () => {
    const { items, onMark } = menu({ allowed: false });
    expect(off(items)).toEqual([false, false, true, true, true]);
    const reason = document.getElementById(items[2]!.getAttribute('aria-describedby')!);
    expect(reason?.textContent).toContain('does not allow annotations');
    fireEvent.click(items[2]!);
    expect(onMark).not.toHaveBeenCalled();
  });

  it('switches the markup off while a step runs', () => {
    const { items } = menu({ canMark: false });
    expect(off(items)).toEqual([false, false, true, true, true]);
    expect(items[2]!.hasAttribute('aria-describedby')).toBe(false);
  });

  it('speaks Spanish', () => {
    const { items } = menu({}, 'es');
    expect(screen.getByRole('menu', { name: 'Acciones de la selección' })).toBeTruthy();
    expect(items.map((item) => item.textContent)).toEqual(['Copiar', 'Buscar en el documento', 'Resaltar', 'Subrayar', 'Tachar']);
  });
});
