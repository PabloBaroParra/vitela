// Searching the comments panel and filtering it by author: what is listed,
// what is said, and where the focus goes when a control leaves.

import { cleanup, fireEvent, render, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Comment } from '@vitela/core';
import { LocaleProvider } from '../../i18n/LocaleContext';
import type { Locale } from '../../i18n/locale';
import { CommentsPanel } from './CommentsPanel';
import { commentEntries } from './stops';
import { useCommentFilter } from './useCommentFilter';
import type { CommentsState } from './useComments';

afterEach(cleanup);

const comment = (contents: string, author: string | null, pageIndex = 0): Comment => ({
  pageIndex,
  rect: { left: 0, top: 0, width: 10, height: 10 },
  contents,
  author,
  date: null,
  annotationId: null,
});
const three = [comment('Revisión del total', 'Ana'), comment('Check the title', 'Bea', 1), comment('Loose end', null, 2)];
const ready = (comments: readonly Comment[]): CommentsState => ({ status: 'ready', comments });

const onClose = vi.fn();

function Host({ state, shown = true, locale = 'en' }: { state: CommentsState; shown?: boolean; locale?: Locale }) {
  const entries = commentEntries(state.comments, String, []);
  const filter = useCommentFilter(entries, state.status === 'ready');
  return (
    <LocaleProvider locale={locale}>
      {shown && (
        <CommentsPanel
          id="comments"
          state={state}
          entries={entries}
          filter={filter}
          currentKey={null}
          onGo={vi.fn()}
          onRead={vi.fn()}
          onRetry={vi.fn()}
          onClose={onClose}
        />
      )}
    </LocaleProvider>
  );
}

function open(comments: readonly Comment[] = three, locale?: Locale) {
  onClose.mockClear();
  const view = render(<Host state={ready(comments)} locale={locale} />);
  const panel = () => view.getByRole('complementary');
  const search = () => view.queryByRole('searchbox') as HTMLInputElement | null;
  return {
    ...view,
    panel,
    search,
    type: (value: string) => fireEvent.change(search()!, { target: { value } }),
    rows: () => [...panel().querySelectorAll('.comment-row__text')].map((row) => row.textContent),
    author: (name: string) => within(panel()).getByLabelText<HTMLInputElement>(name),
    authors: () => [...panel().querySelectorAll('.comments-filter__author')].map((label) => label.textContent),
    said: () => panel().querySelector('.comments-filter__count')?.textContent,
    clear: () => view.queryByRole('button', { name: 'Clear search and filter' }),
    show: (next: readonly Comment[]) => view.rerender(<Host state={ready(next)} locale={locale} />),
    become: (state: CommentsState, shown = true) => view.rerender(<Host state={state} shown={shown} locale={locale} />),
  };
}

describe('searching the comments', () => {
  it('lists the ones that match, with their pages only, and says how many', () => {
    const { type, rows, said, panel } = open();
    expect(said()).toBe('');
    type('REVISION ana');
    expect(rows()).toEqual(['Revisión del total']);
    expect(within(panel()).getAllByRole('heading', { level: 3 })).toHaveLength(1);
    expect(said()).toBe('1 of 3 comments');
    expect(panel().querySelector('.comments-filter__count')!.getAttribute('role')).toBe('status');
  });

  it('says that none match, not that there are none', () => {
    const { type, panel, rows } = open();
    type('nowhere');
    expect(rows()).toEqual([]);
    expect(panel().textContent).toContain('No comments match.');
    expect(panel().textContent).not.toContain('This document has no comments.');
  });

  it('is not offered with no comments', () => {
    const { search, panel } = open([]);
    expect(search()).toBeNull();
    expect(panel().textContent).toContain('This document has no comments.');
  });

  it('clears with Escape first, and closes with the next', () => {
    const { type, search, rows } = open();
    type('title');
    fireEvent.keyDown(search()!, { key: 'Escape' });
    expect(search()!.value).toBe('');
    expect(rows()).toHaveLength(3);
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.keyDown(search()!, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledOnce();
  });

  it('leaves the Escape that ends a composition to the input method', () => {
    const { type, search } = open();
    type('ti');
    fireEvent.keyDown(search()!, { key: 'Escape', isComposing: true });
    expect(search()!.value).toBe('ti');
    expect(onClose).not.toHaveBeenCalled();
  });

  it('is still there after an edit and after closing the panel', () => {
    const { type, search, show, become, rows } = open();
    type('title');
    show([...three, comment('Another title', 'Ana', 3)]);
    expect(rows()).toEqual(['Check the title', 'Another title']);
    become(ready(three), false);
    become(ready(three));
    expect(search()!.value).toBe('title');
    expect(rows()).toEqual(['Check the title']);
  });
});

describe('filtering by author', () => {
  it('offers every author, the comments without one last, and takes several', () => {
    const { authors, author, rows, said } = open();
    expect(authors()).toEqual(['Ana', 'Bea', 'No author']);
    fireEvent.click(author('Bea'));
    expect(rows()).toEqual(['Check the title']);
    fireEvent.click(author('No author'));
    expect(rows()).toEqual(['Check the title', 'Loose end']);
    expect(said()).toBe('2 of 3 comments');
    fireEvent.click(author('Bea'));
    expect(rows()).toEqual(['Loose end']);
  });

  it('is not offered with a single author', () => {
    const { search, authors } = open([three[0]!, comment('More', 'Ana')]);
    expect(search()).not.toBeNull();
    expect(authors()).toEqual([]);
  });

  it('drops an author with no comments left, for good', () => {
    const { author, show, rows } = open();
    fireEvent.click(author('Bea'));
    show([three[0]!, three[2]!]);
    expect(rows()).toEqual(['Revisión del total', 'Loose end']);
    show(three);
    expect(author('Bea').checked).toBe(false);
    expect(rows()).toHaveLength(3);
  });

  it('keeps the ones picked while the comments are asked for again', () => {
    const { author, become, rows } = open();
    fireEvent.click(author('Bea'));
    become({ status: 'loading', comments: [] });
    become({ status: 'failed', comments: [], message: 'broken' });
    become(ready(three));
    expect(author('Bea').checked).toBe(true);
    expect(rows()).toEqual(['Check the title']);
  });
});

describe('the focus and the filter', () => {
  it('clears both at once and goes back to the search', () => {
    const { type, author, clear, search, rows } = open();
    expect(clear()).toBeNull();
    type('e');
    fireEvent.click(author('Bea'));
    fireEvent.click(clear()!);
    expect([search()!.value, author('Bea').checked, rows().length]).toEqual(['', false, 3]);
    expect(clear()).toBeNull();
    expect(document.activeElement).toBe(search());
  });

  it('goes to the panel when the author, the clear button or every control leaves', () => {
    const { author, show, clear, panel, search } = open();
    author('Bea').focus();
    show([three[0]!, three[2]!]);
    expect(document.activeElement).toBe(panel());

    show(three);
    fireEvent.click(author('Bea'));
    clear()!.focus();
    show([three[0]!, three[2]!]);
    expect(document.activeElement).toBe(panel());

    author('Ana').focus();
    show([three[0]!]);
    expect(document.activeElement).toBe(panel());

    search()!.focus();
    show([]);
    expect(document.activeElement).toBe(panel());
  });
});

it('speaks Spanish', () => {
  const { search, type, said, authors, panel, getByRole } = open(three, 'es');
  expect(search()!.getAttribute('aria-label')).toBe('Buscar comentarios');
  expect(authors()).toEqual(['Ana', 'Bea', 'Sin autor']);
  type('nada');
  expect(said()).toBe('0 de 3 comentarios');
  expect(panel().textContent).toContain('Ningún comentario coincide.');
  expect(getByRole('button', { name: 'Quitar la búsqueda y el filtro' })).toBeTruthy();
});
