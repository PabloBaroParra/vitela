import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { LocaleProvider } from '../../i18n/LocaleContext';
import { fakeSearch } from '../../test/fakeSearch';
import { SearchField } from './SearchField';
import type { Search } from './useSearch';

afterEach(cleanup);

function show(overrides: Partial<Search> = {}, { allowed = true, locale = 'en' }: { allowed?: boolean; locale?: 'en' | 'es' } = {}) {
  const onLeave = vi.fn();
  render(
    <LocaleProvider locale={locale}>
      <SearchField allowed={allowed} search={fakeSearch(overrides)} onLeave={onLeave} />
    </LocaleProvider>,
  );
  return { onLeave, field: screen.getByRole('searchbox') };
}

describe('SearchField', () => {
  it('ignores case until its toggle is pressed', () => {
    const changeMatchCase = vi.fn();
    show({ changeMatchCase });
    const toggle = screen.getByRole('button', { name: 'Match case' });
    expect(toggle.getAttribute('aria-pressed')).toBe('false');
    fireEvent.click(toggle);
    expect(changeMatchCase).toHaveBeenCalledWith(true);
    cleanup();
    show({ changeMatchCase, matchCase: true });
    expect(screen.getByRole('button', { name: 'Match case' }).getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(screen.getByRole('button', { name: 'Match case' }));
    expect(changeMatchCase).toHaveBeenLastCalledWith(false);
  });

  it('searches with Enter, back with Shift, and leaves with Escape, keeping what is typed', () => {
    const submit = vi.fn();
    const leave = vi.fn();
    const type = vi.fn();
    const { field, onLeave } = show({ typed: 'niña', submit, leave, type });
    expect(field).toHaveProperty('value', 'niña');
    fireEvent.submit(field.closest('form')!);
    fireEvent.keyDown(field, { key: 'Enter', shiftKey: true });
    expect(submit.mock.calls).toEqual([['niña', false], ['niña', true]]);

    // The one that ends a composition is the input method's.
    fireEvent.keyDown(field, { key: 'Escape', isComposing: true });
    expect(leave).not.toHaveBeenCalled();
    // Taken: Chromium empties a search box on Escape, and the drawing tools let go of theirs.
    expect(fireEvent.keyDown(field, { key: 'Escape' })).toBe(false);
    expect(leave).toHaveBeenCalledOnce();
    expect(onLeave).toHaveBeenCalledOnce();
    expect(type).not.toHaveBeenCalled();
  });

  it('says its keys', () => {
    const { field } = show();
    expect(field.getAttribute('aria-keyshortcuts')).toBe('Control+F');
    expect(field.title).toBe('Find in document (Ctrl+F)');
    expect(screen.getByRole('button', { name: 'Next match' }).getAttribute('aria-keyshortcuts')).toBe('F3');
    expect(screen.getByRole('button', { name: 'Previous match' }).getAttribute('aria-keyshortcuts')).toBe('Shift+F3');
  });

  it('is off, toggle and all, where the text is withheld', () => {
    const { field } = show({}, { allowed: false });
    expect(field).toHaveProperty('disabled', true);
    expect(screen.getByRole('button', { name: 'Match case' })).toHaveProperty('disabled', true);
  });

  it('speaks Spanish', () => {
    const { field } = show({}, { locale: 'es' });
    expect(field.title).toBe('Buscar en el documento (Ctrl+F)');
    expect(screen.getByRole('button', { name: 'Distinguir mayúsculas' })).toBeTruthy();
  });
});
