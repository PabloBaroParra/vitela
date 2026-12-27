// Export summary from the comments panel: the menu, the question asked when
// the filter hides some comments, the file delivered and what is said.

import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import type { CommentThread, Engine } from '@vitela/core';
import { LocaleProvider } from '../../i18n/LocaleContext';
import type { Locale } from '../../i18n/locale';
import { fakeEngine } from '../../test/fakeEngine';
import type { OpenDocument } from '../document/useDocument';
import { callbackDelivery } from '../save/callbackDelivery';
import type { DeliverRequest, Delivery } from '../save/delivery';
import { CommentExportControls } from './CommentExportControls';
import { CommentsPanel } from './CommentsPanel';
import { commentEntries } from './stops';
import type { CommentsState } from './useComments';
import { commentExportBusy, useCommentExport } from './useCommentExport';
import { useCommentFilter } from './useCommentFilter';

beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.removeAttribute('open');
  };
});
afterEach(cleanup);

const thread = (contents: string, author: string | null, top: number, replies: CommentThread['replies'] = []): CommentThread => ({
  pageIndex: 0,
  rect: { left: 0, top, width: 10, height: 10 },
  subtype: 'Text',
  contents,
  author,
  date: null,
  color: null,
  resolved: false,
  replies,
  listed: [{ author, contents }, ...replies],
});
/** In the file's order, not the page's. */
const three = [thread('Totals again', 'Bea', 300), thread('Totals', 'Ana', 100), thread('Typo', null, 200)];
const answered = [thread('Totals', 'Ana', 100, [{ contents: 'Done', author: 'Bea', date: null }]), thread('Typo', null, 200)];

interface Options {
  readonly threads?: readonly CommentThread[];
  readonly allowed?: boolean;
  readonly locale?: Locale;
  readonly delivery?: Delivery;
  readonly settle?: () => Promise<unknown>;
  readonly read?: Engine['commentThreads'];
  readonly generation?: number;
  readonly state?: CommentsState;
}

function Host({ threads = three, allowed = true, delivery, settle, read, generation = 1, state }: Options & { delivery: Delivery }) {
  const engine = fakeEngine({ commentThreads: read ?? (async () => [...threads]) });
  const document = { name: 'report.pdf', handle: 7, generation } as OpenDocument;
  // What the panel lists: each reply is a comment of its own.
  const flat = threads.flatMap((root) =>
    [root, ...root.replies].map(({ contents, author }) => ({ pageIndex: 0, rect: root.rect, contents, author, date: null, annotationId: null })),
  );
  const entries = commentEntries(flat, String, []);
  const filter = useCommentFilter(entries, true);
  const session = useCommentExport(engine, document, delivery, settle);
  return (
    <>
      <CommentExportControls session={session} />
      <CommentsPanel
        id="comments"
        state={state ?? { status: 'ready', comments: flat }}
        entries={entries}
        filter={filter}
        currentKey={null}
        onGo={vi.fn()}
        onRead={vi.fn()}
        onRetry={vi.fn()}
        onClose={vi.fn()}
        summary={{ allowed, busy: commentExportBusy(session.activity), onExport: (format) => void session.start(format, filter.active ? filter : null) }}
      />
    </>
  );
}

function open(options: Options = {}) {
  const delivered: DeliverRequest[] = [];
  const delivery: Delivery = options.delivery ?? {
    prepare: async () => {
      throw new Error('a new file needs no destination prepared');
    },
    deliver: async (request) => {
      delivered.push(request);
      return { how: 'downloaded', name: request.name, fellBack: null };
    },
  };
  const host = (props: Options) => (
    <LocaleProvider locale={options.locale ?? 'en'}>
      <Host {...props} delivery={delivery} />
    </LocaleProvider>
  );
  const view = render(host(options));
  const menu = (name = 'Export summary') => screen.getByRole('button', { name });
  return {
    delivered,
    menu,
    text: (at = 0) => new TextDecoder('utf-8', { ignoreBOM: true }).decode(delivered[at]!.bytes),
    search: (value: string) => fireEvent.change(screen.getByRole('searchbox'), { target: { value } }),
    pick: async (item: string, name?: string) => {
      fireEvent.keyDown(menu(name), { key: 'Enter' });
      await act(async () => {
        fireEvent.click(screen.getByRole('menuitem', { name: item }));
      });
    },
    press: (name: string) =>
      act(async () => {
        fireEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name }));
      }),
    show: (next: Options) => view.rerender(host({ ...options, ...next })),
  };
}
const said = () => screen.queryAllByRole('status').map(({ textContent }) => textContent).filter(Boolean);

describe('Export summary', () => {
  it('writes every comment, in reading order, without a question when none is hidden', async () => {
    const settle = vi.fn(async () => {});
    const { pick, delivered, text, menu } = open({ settle });
    await pick('Markdown (.md)');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(settle).toHaveBeenCalledOnce();
    expect(delivered).toHaveLength(1);
    expect(delivered[0]).toMatchObject({ name: 'report-comments.md', type: 'text/markdown', destination: { kind: 'newFile' } });
    expect(text().match(/^> .*$/gm)).toEqual(['> Totals', '> Typo', '> Totals again']);
    expect(text()).toContain('3 comments.');
    expect(said()).toContain('Downloaded report-comments.md: summary of 3 comments.');
    expect(document.activeElement).toBe(menu());
    expect(menu().getAttribute('aria-disabled')).toBeNull();
  });

  it('asks which when the search hides some, and writes the shown ones or all', async () => {
    const { pick, search, press, delivered, text, menu } = open();
    search('totals');
    await pick('CSV spreadsheet (.csv)');
    const dialog = screen.getByRole('dialog', { name: 'Export which comments?' });
    expect(dialog.textContent).toContain('The search and filter show 2 of 3 comments.');
    expect(dialog.textContent).not.toContain('Replies');
    expect(within(dialog).getAllByRole('button').map((button) => button.textContent)).toEqual(['Cancel', 'All (3)', 'Shown (2)']);
    // Enter takes what the user narrowed to.
    expect(document.activeElement?.textContent).toBe('Shown (2)');
    expect(delivered).toEqual([]);
    await press('Shown (2)');
    expect(delivered[0]).toMatchObject({ name: 'report-comments.csv', type: 'text/csv' });
    expect(text()).toBe(
      '\uFEFFThread,Page,Type,Entry,Author,Date,Color,Status,Text\r\n1,1,Note,Comment,Ana,,,Open,Totals\r\n2,1,Note,Comment,Bea,,,Open,Totals again\r\n',
    );
    expect(said()).toContain('Downloaded report-comments.csv: summary of 2 comments.');
    expect(document.activeElement).toBe(menu());

    await pick('Markdown (.md)');
    await press('All (3)');
    expect(text(1)).toContain('\n3 comments.\n');
  });

  it('exports nothing when the question is cancelled, with its button or Escape', async () => {
    const { pick, search, press, delivered, menu } = open();
    search('typo');
    await pick('Markdown (.md)');
    await press('Cancel');
    expect(said()).toContain('Comment summary not exported.');
    await pick('Markdown (.md)');
    fireEvent(screen.getByRole('dialog'), new Event('cancel', { cancelable: true }));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(delivered).toEqual([]);
    expect(document.activeElement).toBe(menu());
  });

  it('offers only all of them when the search shows none', async () => {
    const { pick, search } = open();
    search('nowhere');
    await pick('Markdown (.md)');
    const buttons = within(screen.getByRole('dialog')).getAllByRole('button');
    expect(buttons.map((button) => button.textContent)).toEqual(['Cancel', 'All (3)']);
    expect(document.activeElement).toBe(buttons[1]);
  });

  it('takes a reply with its comment, and says so in the question', async () => {
    const { pick, search, press, text } = open({ threads: answered });
    search('done');
    await pick('Markdown (.md)');
    expect(screen.getByRole('dialog').textContent).toContain('Replies count, and are exported, with the comment they answer.');
    await press('Shown (1)');
    expect(text()).toContain('> Totals\n\n- **Bea**: Done\n');
    expect(text()).toContain('1 of 2 comments');
  });

  it('is off without comments, saying why', () => {
    const { menu } = open({ threads: [] });
    expect(menu().getAttribute('aria-disabled')).toBe('true');
    expect(document.getElementById(menu().getAttribute('aria-describedby')!)!.textContent).toBe('There are no comments to export.');
    fireEvent.click(menu());
    expect(screen.queryByRole('menu')).toBeNull();
  });

  it.each<[string, CommentsState, Locale, string]>([
    ['load', { status: 'loading', comments: [] }, 'en', 'The comments are still being read.'],
    ['load', { status: 'loading', comments: [] }, 'es', 'Todavía se están leyendo los comentarios.'],
    ['failed to load', { status: 'failed', comments: [], message: 'No.' }, 'en', 'The comments could not be read, so there are none to export.'],
  ])('is off while the comments %s, saying why', (_when, state, locale, why) => {
    const { menu } = open({ threads: [], state, locale });
    const button = menu(locale === 'es' ? 'Exportar resumen' : undefined);
    expect(button.getAttribute('aria-disabled')).toBe('true');
    expect(document.getElementById(button.getAttribute('aria-describedby')!)?.textContent).toBe(why);
  });

  it('is off, for all to read why, where the text may not be taken out', () => {
    const { menu } = open({ allowed: false });
    expect(menu().getAttribute('aria-disabled')).toBe('true');
    const why = document.getElementById(menu().getAttribute('aria-describedby')!)!;
    expect(why.textContent).toBe('This document does not permit copying or extracting its text, so its comments cannot be exported.');
    expect(why.className).not.toContain('visually-hidden');
  });

  it('says why it failed, and can be tried again', async () => {
    const { pick, menu } = open({ read: () => Promise.reject(new Error('the worker stopped')) });
    await pick('Markdown (.md)');
    expect(screen.getByRole('alert').textContent).toBe('The comment summary could not be exported: The worker stopped.');
    expect(menu().getAttribute('aria-disabled')).toBeNull();
  });

  it('says so too when the summary cannot be written, and can be tried again', async () => {
    const broken = { ...three[0]!, get subtype(): string { throw new RangeError('too long'); } };
    const { pick, menu, delivered } = open({ read: async () => [broken] });
    await pick('Markdown (.md)');
    expect(screen.getByRole('alert').textContent).toBe('The comment summary could not be exported: Too long.');
    expect(menu().getAttribute('aria-disabled')).toBeNull();
    expect(delivered).toEqual([]);
  });

  it('hands the file to an embedding page instead of downloading it', async () => {
    const saved: [string, string][] = [];
    const onSave = (_bytes: Uint8Array, name: string, type: string) => void saved.push([name, type]);
    const { pick } = open({ delivery: callbackDelivery(onSave) });
    await pick('CSV spreadsheet (.csv)');
    expect(saved).toEqual([['report-comments.csv', 'text/csv']]);
    expect(said()).toContain('Saved report-comments.csv: summary of 3 comments.');
  });

  it('drops an export whose document is no longer the one on screen', async () => {
    let answer = (_: CommentThread[]) => {};
    const { pick, show, delivered, menu } = open({ read: () => new Promise((resolve) => (answer = resolve)) });
    await pick('Markdown (.md)');
    expect(menu().getAttribute('aria-disabled')).toBe('true');
    show({ generation: 2 });
    expect(menu().getAttribute('aria-disabled')).toBeNull();
    await act(async () => answer([...three]));
    expect(delivered).toEqual([]);
    expect(said()).toEqual([]);
  });

  it('speaks Spanish', async () => {
    const { pick, search, press, delivered } = open({ locale: 'es' });
    search('totals');
    await pick('Hoja de cálculo CSV (.csv)', 'Exportar resumen');
    expect(screen.getByRole('dialog', { name: '¿Qué comentarios quieres exportar?' })).toBeTruthy();
    await press('Mostrados (2)');
    expect(delivered[0]!.name).toBe('report-comentarios.csv');
    expect(said()).toContain('Se descargó report-comentarios.csv: resumen de 2 comentarios.');
  });
});
