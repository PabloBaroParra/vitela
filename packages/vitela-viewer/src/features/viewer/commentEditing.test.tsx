// Replying to, editing, resolving and deleting a comment from the panel, in
// the viewer, over a small in-memory engine: what each step sends, one text
// open at a time, what sends it, where the focus goes and what is said.

import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EngineError } from '@vitela/core';
import type { CommentThread, EditedDocument, Edit, RenderedPage } from '@vitela/core';
import { LocaleProvider } from '../../i18n/LocaleContext';
import type { Locale } from '../../i18n/locale';
import { commentThread } from '../../test/commentThread';
import { fakeEngine } from '../../test/fakeEngine';
import type { OpenDocument } from '../document/useDocument';
import { MarkDirtyContext, SaveSendsTextContext } from '../save/MarkDirtyContext';
import { DocumentViewer } from './DocumentViewer';

const bitmap: RenderedPage = { width: 1, height: 1, rgba: new Uint8ClampedArray(4) };
const ana = commentThread('Check the total', { annotationId: 1, author: 'Ana', frozen: null, textEditable: true });
const typo = commentThread('Typo', { annotationId: 2, frozen: null, textEditable: true });
const last = commentThread('Last', { annotationId: 3, frozen: null, textEditable: true });

const info = (annotationEditingAllowed: boolean): OpenDocument['info'] => ({
  pageCount: 1,
  pages: [{ widthPt: 612, heightPt: 792, rotationDegrees: 0 }],
  pageIds: [0],
  textExtractionAllowed: true,
  documentAssemblyAllowed: true,
  blocks: [],
  importRefusal: null,
  annotationEditingAllowed,
  formFillAllowed: true,
  printAllowed: true,
});

interface Options {
  readonly allowed?: boolean;
  readonly locale?: Locale;
  /** Refuses the edits it answers an error for. */
  readonly refuse?: (edit: Edit) => Error | undefined;
  /** Each edit waits for it. */
  readonly pace?: () => Promise<void>;
  /** What an undo leaves, and the id of the page then at the front. */
  readonly undone?: { readonly threads: readonly CommentThread[]; readonly pageId?: number };
  /** Each reading of the comments waits for it. */
  readonly reading?: () => Promise<void>;
}

async function open(initial: readonly CommentThread[], { allowed = true, locale = 'en', refuse, pace, undone, reading }: Options = {}) {
  let threads = [...initial];
  const sent: Edit[] = [];
  const sends = new Map<() => void, boolean>();
  const answer = (): EditedDocument => ({ info: info(allowed), canUndo: true, canRedo: false, annotations: [], addedAnnotationId: null, formFields: [] });
  const engine = fakeEngine({
    renderPage: async () => bitmap,
    commentThreads: async () => {
      await reading?.();
      return threads;
    },
    undo: async () => {
      threads = [...undone!.threads];
      return { ...answer(), info: { ...info(allowed), pageIds: [undone!.pageId ?? 0] } };
    },
    applyEdit: async (_handle, edit) => {
      sent.push(edit);
      await pace?.();
      const refusal = refuse?.(edit);
      if (refusal) throw refusal;
      if (!('id' in edit)) return answer();
      // One grouped with it goes too (`subtype` says whose, here).
      if (edit.kind === 'removeCommentThread') threads = threads.filter(({ annotationId, subtype }) => annotationId !== edit.id && subtype !== `with ${edit.id}`);
      threads = threads.map((thread) => {
        if (thread.annotationId !== edit.id) return thread;
        if (edit.kind === 'setCommentText') return { ...thread, contents: edit.contents };
        if (edit.kind === 'setCommentResolved') return { ...thread, resolved: edit.resolved, status: edit.resolved ? 'Completed' : null };
        if (edit.kind === 'addCommentReply') return { ...thread, replies: [...thread.replies, { contents: edit.contents, author: null, date: null }] };
        return thread;
      });
      return answer();
    },
  });
  const opened: OpenDocument = { name: 'a.pdf', info: info(allowed), handle: 1, generation: 1, annotations: [], canUndo: undone !== undefined, canRedo: false };
  function Host() {
    const [document, setDocument] = useState(opened);
    return (
      <LocaleProvider locale={locale}>
        <MarkDirtyContext.Provider value={() => {}}>
          <SaveSendsTextContext.Provider value={(send, unsent) => (sends.set(send, unsent), () => void sends.delete(send))}>
            <DocumentViewer
              engine={engine}
              document={document}
              onEdited={(_handle, edited) => (setDocument((shown) => ({ ...shown, ...edited })), true)}
              onStampImage={() => {}}
            />
          </SaveSendsTextContext.Provider>
        </MarkDirtyContext.Provider>
      </LocaleProvider>
    );
  }
  const view = render(<Host />);
  await act(async () => {});
  const button = (name: string | RegExp) => view.getByRole('button', { name });
  const click = (name: string | RegExp) => act(async () => void fireEvent.click(button(name)));
  const field = () => view.container.querySelector<HTMLTextAreaElement>('.comment-composer textarea');
  await click(locale === 'es' ? 'Comentarios' : 'Comments');
  return {
    ...view,
    sent,
    button,
    click,
    field,
    type: (value: string) => fireEvent.change(field()!, { target: { value } }),
    press: (key: string, init: KeyboardEventInit = {}) => act(async () => void fireEvent.keyDown(field()!, { key, ...init })),
    /** What a save asked for does with what is being typed. */
    save: () => act(async () => [...sends.keys()].forEach((send) => send())),
    /** Whether the document counts as unsaved for a text not sent. */
    unsent: () => [...sends.values()].some(Boolean),
    said: () => view.container.querySelector('.viewer__pages > [aria-live]')!.textContent,
    failure: () => view.container.querySelector('.viewer__failure')?.textContent,
    rows: () => [...view.container.querySelectorAll('.comment-row__text')].map((row) => row.textContent),
    row: (index: number) => view.container.querySelectorAll('.comment-row__go')[index],
  };
}

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(1200);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(600);
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ putImageData: () => {} } as unknown as CanvasRenderingContext2D);
  vi.stubGlobal('ImageData', class {});
});
afterEach(cleanup);

const REPLY = 'Reply to Ana, Check the total';
const EDIT = 'Edit comment: Ana, Check the total';
const gone = () => new EngineError('AnnotationNotFound', 'no annotation with id 1');

describe('a comment in the panel', () => {
  it('is replied to with Ctrl+Enter, line breaks and all, and shows its reply', async () => {
    const { click, field, type, press, sent, said, button, getByText } = await open([ana, typo]);
    await click(REPLY);
    expect(document.activeElement).toBe(field());
    expect(field()!.getAttribute('aria-label')).toBe(REPLY);
    type(' First\n\nsecond ');
    await press('Enter');
    expect(sent).toEqual([]);
    await press('Enter', { ctrlKey: true });
    expect(sent).toEqual([{ kind: 'addCommentReply', id: 1, contents: ' First\n\nsecond ' }]);
    expect(field()).toBeNull();
    expect(getByText(/First\s+second/)).toBeTruthy();
    expect(said()).toBe('Reply added.');
    expect(document.activeElement).toBe(button(REPLY));
  });

  it('takes no blank reply, and Escape puts back what was typed without closing the panel', async () => {
    const { click, field, type, press, sent, button } = await open([ana]);
    await click(REPLY);
    type(' \n ');
    await press('Enter', { metaKey: true });
    expect(sent).toEqual([]);
    // Off, but never `disabled`: it would drop the focus.
    expect(button('Send').getAttribute('aria-disabled')).toBe('true');
    expect(button('Send').hasAttribute('disabled')).toBe(false);
    await click('Send');
    expect(sent).toEqual([]);
    type('no');
    await press('Escape');
    expect(field()).toBeNull();
    expect(document.activeElement).toBe(button(REPLY));
    await click(REPLY);
    expect(field()!.value).toBe('');
    // A word still being composed keeps the keys.
    type('に');
    await press('Escape', { isComposing: true });
    expect(field()!.value).toBe('に');
  });

  it('is edited from its text; the same text records nothing and an empty one is taken', async () => {
    const { click, field, type, sent, said, button } = await open([ana]);
    await click(EDIT);
    expect(field()!.value).toBe('Check the total');
    await click('Save comment');
    expect([sent, field()]).toEqual([[], null]);
    await click(EDIT);
    type('');
    await click('Save comment');
    expect(sent).toEqual([{ kind: 'setCommentText', id: 1, contents: '' }]);
    expect(said()).toBe('Comment edited.');
    expect(document.activeElement).toBe(button('Edit comment: Ana, (no text)'));
  });

  it('is resolved and reopened', async () => {
    const { click, sent, said } = await open([ana]);
    await click('Resolve comment: Ana, Check the total');
    expect(said()).toBe('Comment resolved.');
    await click('Reopen comment: Ana, Check the total');
    expect(said()).toBe('Comment reopened.');
    expect(sent).toEqual([true, false].map((resolved) => ({ kind: 'setCommentResolved', id: 1, resolved })));
  });

  it('is deleted without asking, and the focus goes to the next one, the one before, then the panel', async () => {
    const { click, sent, said, rows, row, getByRole } = await open([ana, typo, last]);
    await click('Delete comment: Typo');
    expect(sent).toEqual([{ kind: 'removeCommentThread', id: 2 }]);
    expect(rows()).toEqual(['Check the total', 'Last']);
    expect(said()).toBe('Comment deleted.');
    expect(document.activeElement).toBe(row(1));
    await click('Delete comment: Last');
    expect(document.activeElement).toBe(row(0));
    await click('Delete comment: Ana, Check the total');
    expect(document.activeElement).toBe(getByRole('complementary', { name: 'Comments' }));
  });
});

describe('the one text open', () => {
  it('is sent when another is opened, the panel is closed or the viewer goes', async () => {
    const { click, type, sent, field, unmount } = await open([ana, typo]);
    await click(REPLY);
    type('one');
    await click('Edit comment: Typo');
    expect(sent).toEqual([{ kind: 'addCommentReply', id: 1, contents: 'one' }]);
    expect(field()!.value).toBe('Typo');
    type('two');
    await click('Close comments');
    expect(sent.at(-1)).toEqual({ kind: 'setCommentText', id: 2, contents: 'two' });
    await click('Comments');
    expect(field()).toBeNull();
    await click(REPLY);
    type('three');
    unmount();
    await act(async () => {});
    expect(sent.at(-1)).toEqual({ kind: 'addCommentReply', id: 1, contents: 'three' });
  });

  it('is part of a save, wherever the focus is, and is sent once', async () => {
    const { click, type, save, sent, field, button } = await open([ana]);
    await click(REPLY);
    type('typed');
    button('Close comments').focus();
    await save();
    await save();
    expect(sent).toHaveLength(1);
    expect(field()).toBeNull();
    // It was not in the field: it stays where it is.
    expect(document.activeElement).toBe(button('Close comments'));
  });

  it('stays, with the reason, when it is refused, and goes with a comment that went', async () => {
    let refusal: Error = new EngineError('UnsupportedOperation', 'annotation 1 is locked');
    const { click, type, press, failure, field, said } = await open([ana], { refuse: () => refusal });
    await click(REPLY);
    type('kept');
    await press('Enter', { ctrlKey: true });
    expect(failure()).toBe('This comment is locked, so it cannot be changed.');
    expect(field()!.value).toBe('kept');
    expect(said()).toBe('');
    refusal = gone();
    await press('Enter', { ctrlKey: true });
    expect(failure()).toBe('This comment no longer exists.');
    expect(field()).toBeNull();
  });
});

describe('the button that sends', () => {
  it.each(['Send', 'Save comment'])('keeps the focus (%s) while the text goes in, and hands it back', async (name) => {
    let land = () => {};
    const { click, type, button, sent } = await open([ana], { pace: () => new Promise((resolve) => (land = resolve)) });
    await click(name === 'Send' ? REPLY : EDIT);
    type('typed');
    button(name).focus();
    await click(name);
    // On its way: a second press sends nothing.
    expect(button(name).getAttribute('aria-disabled')).toBe('true');
    expect(document.activeElement).toBe(button(name));
    await click(name);
    await act(async () => land());
    expect(sent).toHaveLength(1);
    expect(document.activeElement).toBe(button(name === 'Send' ? REPLY : 'Edit comment: Ana, typed'));
  });

  it('gives the focus to the text when it is refused', async () => {
    const { click, type, field } = await open([ana], { refuse: () => new EngineError('UnsupportedOperation', 'annotation 1 is locked') });
    await click(REPLY);
    type('kept');
    await click('Send');
    expect(field()!.value).toBe('kept');
    expect(document.activeElement).toBe(field());
  });
});

describe('a text not sent', () => {
  it('makes the document unsaved while it says something', async () => {
    const { click, type, press, unsent } = await open([ana]);
    await click(REPLY);
    expect(unsent()).toBe(false);
    type('x');
    expect(unsent()).toBe(true);
    type('  ');
    expect(unsent()).toBe(false);
    type('x');
    await press('Escape');
    expect(unsent()).toBe(false);
    await click(EDIT);
    type('other');
    expect(unsent()).toBe(true);
    type('Check the total');
    expect(unsent()).toBe(false);
    type('other');
    await press('Enter', { ctrlKey: true });
    expect(unsent()).toBe(false);
  });

  it('is kept when it is refused with another one being typed, and opens when that one is done', async () => {
    let refused = true;
    let land = () => {};
    const { click, type, field, press, sent, unsent } = await open([ana, typo], {
      refuse: (edit) => (refused && 'id' in edit && edit.id === 1 ? new EngineError('UnsupportedOperation', 'annotation 1 is locked') : undefined),
      pace: () => new Promise((resolve) => (land = resolve)),
    });
    await click(REPLY);
    type('first');
    await click('Reply to Typo');
    type('second');
    await act(async () => land());
    expect(field()!.value).toBe('second');
    await press('Enter', { ctrlKey: true });
    await act(async () => land());
    expect(field()!.value).toBe('first');
    expect(unsent()).toBe(true);
    // Its own button finds it too.
    await click('Edit comment: Typo');
    await act(async () => land());
    refused = false;
    await click(REPLY);
    expect(field()!.value).toBe('first');
    await press('Enter', { ctrlKey: true });
    await act(async () => land());
    expect(field()).toBeNull();
    expect(sent.filter((edit) => 'contents' in edit && edit.contents === 'second')).toHaveLength(1);
  });

  it('goes with its comment when that is deleted, and stays when the delete is refused', async () => {
    let refusal: Error | undefined = new EngineError('UnsupportedOperation', 'annotation 1 is locked');
    const { click, type, save, sent, failure, field, unsent } = await open([ana, typo], { refuse: () => refusal });
    await click(REPLY);
    type('half');
    await click('Delete comment: Ana, Check the total');
    expect(field()!.value).toBe('half');
    refusal = undefined;
    await click('Delete comment: Ana, Check the total');
    expect(unsent()).toBe(false);
    await save();
    expect(sent.map(({ kind }) => kind)).toEqual(['removeCommentThread', 'removeCommentThread']);
    expect(failure()).toBeUndefined();
  });

  it.each([
    ['an undo', undefined],
    ['its page', 7],
  ])('goes when its comment goes with %s, whether open or behind another', async (_what, pageId) => {
    let land = () => {};
    const { click, type, save, sent, failure, field, unsent } = await open([ana, typo], {
      undone: { threads: [typo], pageId },
      refuse: () => new EngineError('UnsupportedOperation', 'annotation 1 is locked'),
      pace: () => new Promise((resolve) => (land = resolve)),
    });
    await click(REPLY);
    type('refused');
    await click(EDIT);
    type('open');
    await act(async () => land());
    expect(field()!.value).toBe('open');
    expect(sent).toHaveLength(1);
    await click('Undo');
    expect([field(), unsent()]).toEqual([null, false]);
    await save();
    expect(sent).toHaveLength(1);
    expect(failure()).toBeUndefined();
  });

  it.each([
    ['only read again', undefined],
    ['read again for other pages', 7],
  ])('stays while the list is %s', async (_what, pageId) => {
    let wait: Promise<void> | undefined;
    let read = () => {};
    const { click, type, field, unsent } = await open([ana, typo], { undone: { threads: [ana], pageId }, reading: async () => wait });
    await click(REPLY);
    type('half');
    wait = new Promise((resolve) => (read = resolve));
    await click('Undo');
    expect(unsent()).toBe(true);
    await act(async () => read());
    expect(field()!.value).toBe('half');
    expect(unsent()).toBe(true);
  });
});

it('says how many comments grouped with the one deleted went with it', async () => {
  const grouped = (contents: string) => commentThread(contents, { frozen: 'readOnly', subtype: 'with 1' });
  const { click, rows, said } = await open([ana, grouped('Say it better'), grouped('Or so'), typo]);
  await click('Delete comment: Ana, Check the total');
  expect(rows()).toEqual(['Typo']);
  expect(said()).toBe('Comment deleted, with 2 comments grouped with it.');
});

describe('a comment that takes no change', () => {
  it.each([
    ['locked', 'This comment is locked, so it cannot be changed.'],
    ['certified', 'The certification of this document does not allow changing this comment.'],
    ['readOnly', 'This comment comes from an added PDF or is part of its page, so it can only be read.'],
  ] as const)('says why when it is %s, and offers nothing', async (frozen, reason) => {
    const { getByText, queryByRole, button } = await open([{ ...ana, frozen }, typo]);
    expect(getByText(reason)).toBeTruthy();
    expect(queryByRole('button', { name: REPLY })).toBeNull();
    expect(button('Reply to Typo')).toBeTruthy();
  });

  it('says once that the document forbids it', async () => {
    const { getAllByText, queryByRole } = await open([ana, typo], { allowed: false });
    expect(getAllByText('This PDF does not allow annotations, so its comments can only be read.')).toHaveLength(1);
    expect(queryByRole('button', { name: /^(Reply|Edit|Resolve|Delete)/ })).toBeNull();
  });

  it('offers no Edit for a text box the file drew', async () => {
    const { queryByRole, button } = await open([{ ...ana, textEditable: false }]);
    expect(queryByRole('button', { name: EDIT })).toBeNull();
    expect(button(REPLY)).toBeTruthy();
  });
});

it('speaks Spanish', async () => {
  const { click, type, said } = await open([ana], { locale: 'es' });
  await click('Responder a Ana, Check the total');
  type('Sí');
  await click('Enviar');
  expect(said()).toBe('Respuesta añadida.');
  await click('Resolver comentario: Ana, Check the total');
  expect(said()).toBe('Comentario resuelto.');
});
