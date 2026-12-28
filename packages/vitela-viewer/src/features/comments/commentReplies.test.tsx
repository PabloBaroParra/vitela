// The conversation of each comment in the panel: its replies and its status,
// what folds and unfolds them, and what a screen reader is told.

import { act, cleanup, fireEvent, render, renderHook, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { CommentReply, CommentThread } from '@vitela/core';
import { LocaleProvider } from '../../i18n/LocaleContext';
import type { Locale } from '../../i18n/locale';
import { commentThread } from '../../test/commentThread';
import { CommentsPanel } from './CommentsPanel';
import { NoteDialog } from './NoteDialog';
import { commentEntries } from './stops';
import { useCommentFilter, type CommentFilter } from './useCommentFilter';

afterEach(cleanup);

const reply = (contents: string, author: string | null = null, date: string | null = null): CommentReply => ({ contents, author, date });
const talk = commentThread('Check the totals', {
  author: 'Ana',
  resolved: true,
  status: 'Completed',
  replies: [reply('Fixed', 'Ben', "D:20261211090500+01'00'"), reply('  '), reply('شكرا', 'سارة', 'D:20261212100000Z')],
});
const two = [talk, commentThread('Typo', { author: 'Eve', replies: [reply('Where?', 'Ana')] })];

const onGo = vi.fn();

function Host({ comments, current, locale }: { comments: readonly CommentThread[]; current: string | null; locale: Locale }) {
  const entries = commentEntries(comments, String, []);
  return (
    <LocaleProvider locale={locale}>
      <CommentsPanel
        id="comments"
        state={{ status: 'ready', comments }}
        entries={entries}
        filter={useCommentFilter(entries, true)}
        currentKey={current}
        onGo={onGo}
        onRead={vi.fn()}
        onRetry={vi.fn()}
        onClose={vi.fn()}
      />
    </LocaleProvider>
  );
}

function open(comments: readonly CommentThread[] = two, locale: Locale = 'en') {
  const host = (shown: readonly CommentThread[], current: string | null) => <Host comments={shown} current={current} locale={locale} />;
  const view = render(host(comments, null));
  return {
    ...view,
    show: (shown: readonly CommentThread[], current: string | null = null) => view.rerender(host(shown, current)),
    type: (value: string) => fireEvent.change(view.getByRole('searchbox'), { target: { value } }),
    rows: () => [...view.container.querySelectorAll<HTMLElement>('.comment-row')],
    toggle: (name: string | RegExp) => view.getByRole('button', { name }),
    replies: () => [...view.container.querySelectorAll('.comment-reply')].map((one) => one.textContent),
  };
}
const FIRST = '3 replies to: Check the totals';
const expanded = (button: HTMLElement) => button.getAttribute('aria-expanded');

describe('the replies of a comment', () => {
  it('are folded under it, no rows of their own, and unfold in order as a named list inside its row', () => {
    const { rows, toggle, replies, getByRole } = open();
    expect(rows()).toHaveLength(2);
    expect(toggle(FIRST).textContent).toBe('3 replies');
    expect(expanded(toggle(FIRST))).toBe('false');
    expect(replies()).toEqual([]);
    fireEvent.click(toggle(FIRST));
    expect(expanded(toggle(FIRST))).toBe('true');
    const list = getByRole('list', { name: 'Replies' });
    expect(rows()[0]!.contains(list)).toBe(true);
    expect(toggle(FIRST).getAttribute('aria-controls')).toBe(list.id);
    expect(within(list).getAllByRole('listitem')).toHaveLength(3);
    expect(replies()).toEqual(['Ben · 2026-12-11 09:05Fixed', '(no text)', 'سارة · 2026-12-12 10:00شكرا']);
    expect([...list.querySelectorAll('.comment-reply__text')].every((text) => text.getAttribute('dir') === 'auto')).toBe(true);
    fireEvent.click(toggle(FIRST));
    expect(replies()).toEqual([]);
  });

  it('are not offered where there are none', () => {
    const { rows } = open([commentThread('Alone')]);
    expect(rows()[0]!.querySelector('[aria-expanded]')).toBeNull();
  });

  it('unfold on the comment gone to, and fold when another one is', () => {
    const { rows, show, replies, toggle } = open();
    fireEvent.click(rows()[1]!.querySelector('.comment-row__go')!);
    expect(onGo).toHaveBeenCalledWith('file:0:1');
    show(two, 'file:0:1');
    expect(replies()).toEqual(['AnaWhere?']);
    show(two, 'file:0:0');
    expect(replies()).toHaveLength(3);
    fireEvent.click(toggle(FIRST));
    expect(replies()).toEqual([]);
  });

  it('forget a fold set by hand once something else is gone to, or looked for', () => {
    const { show, toggle, replies, type } = open();
    show(two, 'file:0:0');
    fireEvent.click(toggle(FIRST));
    expect(replies()).toEqual([]);
    show(two, 'file:0:1');
    show(two, 'file:0:0');
    expect(replies()).toHaveLength(3);

    show(two);
    type('fixed');
    fireEvent.click(toggle(FIRST));
    expect(replies()).toEqual([]);
    type('check');
    type('fixed');
    expect(replies()).toHaveLength(3);
  });

  it('hand the focus to the next comment when an undo takes theirs away, and to the panel when only they go', () => {
    const next = { ...two[1]!, pageIndex: 1 };
    const { toggle, show, rows, getByRole } = open([talk, next]);
    toggle(FIRST).focus();
    show([next]);
    expect(document.activeElement).toBe(rows()[0]!.querySelector('.comment-row__go'));
    toggle('1 reply to: Typo').focus();
    show([{ ...next, replies: [] }]);
    expect(document.activeElement).toBe(getByRole('complementary'));
  });
});

describe('searching the replies', () => {
  it('unfolds the ones that match, and counts comments', () => {
    const { type, rows, replies, container, toggle } = open();
    type('fixed');
    expect(rows()).toHaveLength(1);
    expect(replies()).toHaveLength(3);
    expect(container.querySelector('.comments-filter__count')!.textContent).toBe('1 of 2 comments');
    // Folded by hand it stays so, until something else is looked for.
    fireEvent.click(toggle(FIRST));
    expect(replies()).toEqual([]);
    type('ben');
    expect(replies()).toHaveLength(3);
    type('');
    expect(replies()).toEqual([]);
  });

  it('leaves them folded when only the comment matches', () => {
    const { type, rows, replies } = open();
    type('check');
    expect([rows().length, replies().length]).toEqual([1, 0]);
  });

  it('unfolds what an author picked answered', () => {
    const { getByLabelText, replies } = open();
    fireEvent.click(getByLabelText('Ben'));
    expect(replies()).toHaveLength(3);
  });
});

describe('the dates', () => {
  it('are read as the file writes them, on the comment and on its replies', () => {
    const dated = commentThread('One', {
      author: 'Ana',
      date: 'D:20240101000000Z',
      fileDate: 'D:2024',
      replies: [{ ...reply('Two', 'Ben', 'D:20240305000000Z'), fileDate: 'D:20240305' }, { ...reply('Three', 'Ben'), fileDate: 'last week' }],
    });
    const { rows, replies } = (() => {
      const view = open([dated]);
      fireEvent.click(view.toggle('2 replies to: One'));
      return view;
    })();
    expect(rows()[0]!.querySelector('.comment-row__go')!.textContent).toBe('OneAna · 2024');
    expect(replies()).toEqual(['Ben · 2024-03-05Two', 'Ben · last weekThree']);
  });

  it('and the name read the same in the note, a right-to-left name kept apart from the date', () => {
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.setAttribute('open', '');
    };
    HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
      this.removeAttribute('open');
    };
    const note = commentThread('x', { author: ' سارة ', date: 'D:20240305000000Z', fileDate: 'D:20240305' });
    const { container } = render(<NoteDialog note={note} onClose={vi.fn()} />);
    const byline = container.querySelector('.note-dialog__byline')!;
    expect(byline.textContent).toBe('سارة · 2024-03-05');
    expect(byline.querySelector('bdi')!.textContent).toBe('سارة');
    cleanup();
    expect(render(<NoteDialog note={commentThread('x')} onClose={vi.fn()} />).container.querySelector('.note-dialog__byline')).toBeNull();
  });
});

it('never says how many of a search it has not made yet', () => {
  const entries = commentEntries(two, String, []);
  const seen: (number | null)[] = [];
  const { result } = renderHook(() => {
    const filter: CommentFilter = useCommentFilter(entries, true);
    seen.push(filter.active ? filter.shown.length : null);
    return filter;
  });
  act(() => result.current.onQuery('fixed'));
  expect(result.current.query).toBe('fixed');
  expect(new Set(seen)).toEqual(new Set([null, 1]));
});

describe('the status', () => {
  it('is written on the comment, and only on one that has it', () => {
    const { rows, getByRole } = open();
    expect(getByRole('button', { name: /Check the totals.*Status: Completed/ })).toBeTruthy();
    expect(rows()[1]!.textContent).not.toContain('Status');
  });

  it.each([
    ['Accepted', 'Status: Accepted', 'Estado: Aceptado'],
    ['Rejected', 'Status: Rejected', 'Estado: Rechazado'],
    ['Completed', 'Status: Completed', 'Estado: Completado'],
  ] as const)('%s reads in both languages', (status, en, es) => {
    const comments = [commentThread('x', { status, resolved: true })];
    expect(open(comments).rows()[0]!.textContent).toContain(en);
    cleanup();
    expect(open(comments, 'es').rows()[0]!.textContent).toContain(es);
  });
});

it('speaks Spanish', () => {
  const { toggle, getByRole, replies } = open(two, 'es');
  expect(toggle('1 respuesta a: Typo').textContent).toBe('1 respuesta');
  fireEvent.click(toggle('3 respuestas a: Check the totals'));
  expect(getByRole('list', { name: 'Respuestas' })).toBeTruthy();
  expect(replies()[1]).toBe('(sin texto)');
});
