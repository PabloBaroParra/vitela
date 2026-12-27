// The comments panel, the note reader and Previous/Next annotation in Spanish.

import type { ReactNode } from 'react';
import { cleanup, render } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import type { Comment } from '@vitela/core';
import { viewerCatalogs } from '../../i18n/catalog';
import { LocaleProvider } from '../../i18n/LocaleContext';
import { createTranslator } from '../../i18n/translate';
import { CommentsPanel } from './CommentsPanel';
import { NavigationToolbar } from './NavigationToolbar';
import { NoteDialog } from './NoteDialog';
import { commentEntries, stopLabel, stopsOf, type CommentEntry } from './stops';
import type { CommentFilter } from './useCommentFilter';

beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.removeAttribute('open');
  };
});
afterEach(cleanup);

const spanish = ({ children }: { children: ReactNode }) => <LocaleProvider locale="es">{children}</LocaleProvider>;
const es = createTranslator(viewerCatalogs, 'es');

const comment: Comment = {
  pageIndex: 1,
  rect: { left: 0, top: 0, width: 10, height: 10 },
  contents: 'Revisar esta cifra',
  author: null,
  date: null,
  annotationId: null,
};
const entries = commentEntries([comment], String, []);
const unfiltered = (shown: readonly CommentEntry[]): CommentFilter => ({
  query: '',
  authors: [],
  picked: new Set(),
  shown,
  active: false,
  onQuery: vi.fn(),
  onAuthor: vi.fn(),
  onClear: vi.fn(),
});

describe('the comments in Spanish', () => {
  it('lists the comments by page, each with its note to read', () => {
    const { getByRole, getByText } = render(
      <CommentsPanel
        id="comments"
        state={{ status: 'ready', comments: [comment] }}
        entries={entries}
        filter={unfiltered(entries)}
        currentKey={null}
        onGo={vi.fn()}
        onRead={vi.fn()}
        onRetry={vi.fn()}
        onClose={vi.fn()}
      />,
      { wrapper: spanish },
    );
    expect(getByRole('complementary', { name: 'Comentarios' })).toBeTruthy();
    expect(getByRole('button', { name: 'Cerrar comentarios' })).toBeTruthy();
    expect(getByText('Página 2')).toBeTruthy();
    expect(getByRole('button', { name: 'Leer la nota de la página 2: Revisar esta cifra' }).textContent).toBe('Leer nota');
  });

  it('says why the comments could not be listed', () => {
    const { getByRole } = render(
      <CommentsPanel
        id="comments"
        state={{ status: 'failed', comments: [], message: 'boom' }}
        entries={[]}
        filter={unfiltered([])}
        currentKey={null}
        onGo={vi.fn()}
        onRead={vi.fn()}
        onRetry={vi.fn()}
        onClose={vi.fn()}
      />,
      { wrapper: spanish },
    );
    expect(getByRole('alert').textContent).toBe('No se pudieron listar los comentarios: boom');
    expect(getByRole('button', { name: 'Reintentar' })).toBeTruthy();
  });

  it('steps between annotations and says where it is', () => {
    const stops = stopsOf([], entries);
    const { getByRole, getAllByRole } = render(
      <NavigationToolbar
        stops={stops}
        current={stops[0]!}
        onStep={vi.fn()}
        commentsToggle={{ current: null }}
        commentsId="comments"
        commentsShown={false}
        commentsFailed
        onComments={vi.fn()}
      />,
      { wrapper: spanish },
    );
    expect(getByRole('toolbar', { name: 'Anotaciones' })).toBeTruthy();
    for (const name of ['Anotación anterior', 'Anotación siguiente', 'Comentarios']) expect(getByRole('button', { name })).toBeTruthy();
    const statuses = getAllByRole('status').map(({ textContent }) => textContent);
    expect(statuses).toContain('No se pudieron listar los comentarios. Abre Comentarios para volver a intentarlo.');
    expect(statuses).toContain('Comentario en la página 2, 1 de 1');
    expect(stopLabel(stops[0]!, es)).toBe('Comentario en la página 2');
  });

  it('reads a note', () => {
    const { getByRole } = render(<NoteDialog note={comment} onClose={vi.fn()} />, { wrapper: spanish });
    expect(getByRole('dialog', { name: 'Nota de la página 2' })).toBeTruthy();
    expect(getByRole('textbox', { name: 'Nota' })).toBeTruthy();
    expect(getByRole('button', { name: 'Cerrar' })).toBeTruthy();
  });
});
