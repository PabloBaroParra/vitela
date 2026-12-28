import { act, cleanup, fireEvent, render, renderHook, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ContentClip, ContentImage, ContentItem, ContentMembers, ContentRun, Edit, Engine } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import type { Session } from '../annotations/useAnnotationEdits';
import type { ClipStore } from './clipStore';
import { ContentStatus } from './ContentStatus';
import type { PagePointer } from './selection';
import { beginSystemText } from './systemClipboard';
import { useContentClipboard } from './useContentClipboard';
import type { ContentGroup, ContentGroupState } from './useContentGroup';
import type { ContentMode } from './useContentMode';

afterEach(cleanup);

const photo: ContentImage = { kind: 'image', id: 3, pageIndex: 0, rect: { left: 100, top: 200, width: 200, height: 100 }, inline: false, pending: false };
const info = {
  pages: [
    { widthPt: 612, heightPt: 792, rotationDegrees: 0 },
    { widthPt: 612, heightPt: 792, rotationDegrees: 0 },
  ],
  pageIds: [9, 10],
};
const session: Session = { info, annotations: [] };
const clipOf = (fromEncrypted = false): ContentClip => ({
  pdf: new Uint8Array([37, 80, 68, 70]),
  bbox: [100, 492, 200, 100],
  rect: { left: 100, top: 200, width: 200, height: 100 },
  fromEncrypted,
});

interface Options {
  readonly selected?: ContentItem | null;
  readonly group?: ContentGroup | null;
  readonly clip?: ContentClip | null;
  readonly pending?: boolean;
  readonly pointer?: PagePointer | null;
  readonly engine?: Partial<Engine>;
  readonly removal?: 'changed' | 'failed';
  /** The turn of page 1 as drawn. */
  readonly rotation?: number;
}

const hello: ContentRun = { kind: 'run', id: 7, pageIndex: 0, rect: photo.rect, fontName: 'F1', fontKind: 'standard14', text: 'Hello', editable: true, pending: false };

function setup({ selected = photo, group = null, clip = null, pending = false, pointer = null, engine: overrides = {}, removal = 'changed', rotation = 0 }: Options = {}) {
  const shown = { ...info, pages: info.pages.map((page, index) => (index === 0 ? { ...page, rotationDegrees: rotation } : page)) };
  // The system clipboard writes begun: what each was given, in order. Empty text leaves the clipboard alone.
  const written: string[] = [];
  const begun: { settled: 'pending' | 'written' | 'rejected' }[] = [];
  const beginWrite = () => {
    const write = { settled: 'pending' as 'pending' | 'written' | 'rejected' };
    begun.push(write);
    return {
      resolve: (text: string) => {
        if (write.settled !== 'pending') return;
        write.settled = text ? 'written' : 'rejected';
        if (text) written.push(text);
      },
      reject: () => {
        if (write.settled === 'pending') write.settled = 'rejected';
      },
      written: Promise.resolve(true),
    };
  };
  const copies: [number, ContentMembers, boolean | undefined][] = [];
  const applied: (Edit | null)[] = [];
  const kept: ContentClip[] = [];
  const notices: string[] = [];
  const pasted: unknown[][] = [];
  let cleared = 0;
  const engine = fakeEngine({
    copyContentSelection: async (_document, page, members, forCut) => {
      copies.push([page, members, forCut]);
      return clipOf();
    },
    ...overrides,
  });
  const content = {
    active: true,
    following: false,
    selected: selected && { pageIndex: selected.pageIndex, key: 'A', item: selected },
    clear: () => void cleared++,
  } as unknown as ContentMode;
  const groupState = {
    group,
    following: false,
    clear: () => void cleared++,
    followPasted: (...args: unknown[]) => void pasted.push(args),
  } as unknown as ContentGroupState;
  const queue = {
    pending,
    apply: async (build: (session: Session) => Edit | null) => {
      applied.push(build(session));
      return { status: removal };
    },
    notify: (message: string) => void notices.push(message),
  };
  const store: ClipStore = { clip, keep: (next) => void kept.push(next), textWritten: () => {}, pictureIsNewer: () => false };
  const hook = renderHook(() =>
    useContentClipboard({ engine, handle: 1, info: shown, content, group: groupState, queue, store, pointer: () => pointer, visible: { first: 1, last: 1 }, beginWrite }),
  );
  return { hook, written, begun, copies, applied, kept, notices, pasted, cleared: () => cleared };
}

describe('useContentClipboard', () => {
  it('copies the one item selected into the session’s clip, and says so', async () => {
    const { hook, copies, kept, applied } = setup();
    expect(hook.result.current.canCopy).toBe(true);
    act(() => hook.result.current.copy());
    await waitFor(() => expect(kept).toEqual([clipOf()]));
    expect(copies).toEqual([[0, { runIds: [], imageIds: [3], pathIds: [] }, undefined]]);
    expect(applied).toEqual([]);
    await waitFor(() => expect(hook.result.current.message).toBe('Copied 1 item.'));
  });

  it('copies the group when there is one', async () => {
    const run = { ...photo, kind: 'run', id: 7, fontName: 'F1', fontKind: 'standard14', text: 'Hi', editable: true } as const;
    const { hook, copies } = setup({ selected: null, group: { pageIndex: 1, key: 'B', items: [run, { ...photo, pageIndex: 1 }] } });
    act(() => hook.result.current.copy());
    await waitFor(() => expect(copies).toEqual([[1, { runIds: [7], imageIds: [3], pathIds: [] }, undefined]]));
    await waitFor(() => expect(hook.result.current.message).toBe('Copied 2 items.'));
  });

  it('says the core’s refusal of a copy, and keeps no clip', async () => {
    const { hook, kept, notices } = setup({
      engine: {
        copyContentSelection: async () => {
          throw Object.assign(new Error('this document does not permit copying its text'), { name: 'TextExtractionDenied' });
        },
      },
    });
    act(() => hook.result.current.copy());
    await waitFor(() => expect(notices).toEqual(['This document does not permit copying its text.']));
    expect(kept).toEqual([]);
  });

  it('cuts: the copy for a cut, then the removal as one step; the clip is kept once the removal is in', async () => {
    const { hook, copies, applied, kept, cleared } = setup();
    act(() => hook.result.current.cut());
    await waitFor(() => expect(kept).toEqual([clipOf()]));
    expect(copies).toEqual([[0, { runIds: [], imageIds: [3], pathIds: [] }, true]]);
    expect(applied).toEqual([{ kind: 'removeContentSelection', page: 0, members: { runIds: [], imageIds: [3], pathIds: [] } }]);
    expect(cleared()).toBeGreaterThan(0);
    await waitFor(() => expect(hook.result.current.message).toBe('Cut 1 item.'));
  });

  it('is busy while the copy for a cut runs: a second cut asks nothing, and its key is left to the browser', async () => {
    let asked = 0;
    let release: (clip: ContentClip) => void = () => {};
    const { hook, applied, kept } = setup({
      clip: clipOf(),
      engine: {
        copyContentSelection: () => {
          asked++;
          return new Promise<ContentClip>((resolve) => (release = resolve));
        },
      },
    });
    act(() => {
      hook.result.current.cut();
      hook.result.current.cut();
    });
    expect(hook.result.current).toMatchObject({ clipping: true, canCopy: false, canPaste: false });
    const again = new KeyboardEvent('keydown', { key: 'x', ctrlKey: true, cancelable: true, bubbles: true });
    act(() => void window.dispatchEvent(again));
    expect(again.defaultPrevented).toBe(false);
    expect(asked).toBe(1);
    await act(async () => release(clipOf()));
    await waitFor(() => expect(kept).toEqual([clipOf()]));
    expect(applied).toHaveLength(1);
    expect(hook.result.current.clipping).toBe(false);
  });

  it('keeps no clip when a cut’s removal is refused', async () => {
    const { hook, applied, kept } = setup({ removal: 'failed' });
    act(() => hook.result.current.cut());
    await waitFor(() => expect(applied).toHaveLength(1));
    await Promise.resolve();
    expect(kept).toEqual([]);
  });

  it('puts the copied text on the system clipboard once the copy is in', async () => {
    const { hook, kept, written } = setup({ selected: null, group: { pageIndex: 0, key: 'B', items: [photo, hello] } });
    act(() => hook.result.current.copy());
    await waitFor(() => expect(kept).toEqual([clipOf()]));
    expect(written).toEqual(['Hello']);
  });

  it('starts the system clipboard write inside the press, before the core’s copy answers', async () => {
    let release: (clip: ContentClip) => void = () => {};
    const { hook, begun, written } = setup({
      selected: hello,
      engine: { copyContentSelection: () => new Promise<ContentClip>((resolve) => (release = resolve)) },
    });
    act(() => hook.result.current.copy());
    expect(begun).toEqual([{ settled: 'pending' }]);
    expect(written).toEqual([]);
    await act(async () => release(clipOf()));
    await waitFor(() => expect(written).toEqual(['Hello']));
    expect(begun).toHaveLength(1);
  });

  it('starts a cut’s write inside the press too', () => {
    const { hook, begun } = setup({
      selected: hello,
      engine: { copyContentSelection: () => new Promise<ContentClip>(() => {}) },
    });
    act(() => hook.result.current.cut());
    expect(begun).toEqual([{ settled: 'pending' }]);
  });

  it('starts the write from the key press itself', () => {
    const { begun } = setup({ selected: hello, engine: { copyContentSelection: () => new Promise<ContentClip>(() => {}) } });
    const press = new KeyboardEvent('keydown', { key: 'c', ctrlKey: true, cancelable: true, bubbles: true });
    act(() => void window.dispatchEvent(press));
    expect(press.defaultPrevented).toBe(true);
    expect(begun).toEqual([{ settled: 'pending' }]);
  });

  it('starts no write when nothing may be copied', () => {
    const { hook, begun } = setup({ selected: null });
    act(() => {
      hook.result.current.copy();
      hook.result.current.cut();
    });
    expect(begun).toEqual([]);
  });

  it('reads the copied text in the order of the page’s own frame when it is drawn turned', async () => {
    // Upright, "first" is above "second"; turned 90° clockwise, it is drawn to the right of it.
    const first: ContentRun = { ...hello, id: 1, text: 'first', rect: { left: 500, top: 100, width: 12, height: 40 } };
    const second: ContentRun = { ...hello, id: 2, text: 'second', rect: { left: 480, top: 100, width: 12, height: 50 } };
    const { hook, written } = setup({ selected: null, rotation: 90, group: { pageIndex: 0, key: 'B', items: [second, first] } });
    act(() => hook.result.current.copy());
    await waitFor(() => expect(written).toEqual(['first\nsecond']));
  });

  it('puts a cut’s text on the system clipboard only once the removal is in', async () => {
    const done = setup({ selected: hello });
    act(() => done.hook.result.current.cut());
    await waitFor(() => expect(done.written).toEqual(['Hello']));
    const refused = setup({ selected: hello, removal: 'failed' });
    act(() => refused.hook.result.current.cut());
    await waitFor(() => expect(refused.applied).toHaveLength(1));
    await waitFor(() => expect(refused.begun).toEqual([{ settled: 'rejected' }]));
    expect(refused.written).toEqual([]);
  });

  it('leaves the system clipboard alone for a copy with no text, or one the core refuses', async () => {
    const images = setup();
    act(() => images.hook.result.current.copy());
    await waitFor(() => expect(images.kept).toEqual([clipOf()]));
    expect(images.written).toEqual([]);
    expect(images.begun).toEqual([{ settled: 'rejected' }]);
    const denied = setup({
      selected: hello,
      engine: {
        copyContentSelection: async () => {
          throw new Error('this document does not permit copying its text');
        },
      },
    });
    act(() => denied.hook.result.current.copy());
    await waitFor(() => expect(denied.notices).toHaveLength(1));
    expect(denied.written).toEqual([]);
    expect(denied.begun).toEqual([{ settled: 'rejected' }]);
  });

  it('keeps the in-app copy when the system clipboard refuses the text, and says it is only there', async () => {
    const debug = vi.spyOn(console, 'debug').mockImplementation(() => {});
    const kept: ContentClip[] = [];
    const notices: string[] = [];
    const content = { active: true, following: false, selected: { pageIndex: 0, key: 'A', item: hello }, clear: () => {} } as unknown as ContentMode;
    const group = { group: null, following: false, clear: () => {}, followPasted: () => {} } as unknown as ContentGroupState;
    const hook = renderHook(() =>
      useContentClipboard({
        engine: fakeEngine({ copyContentSelection: async () => clipOf() }),
        handle: 1,
        info,
        content,
        group,
        queue: { pending: false, apply: async () => ({ status: 'changed' }), notify: (message: string) => void notices.push(message) },
        store: { clip: null, keep: (next) => void kept.push(next), textWritten: () => {}, pictureIsNewer: () => false },
        pointer: () => null,
        visible: { first: 0, last: 0 },
        beginWrite: () =>
          beginSystemText({ write: () => Promise.reject(new DOMException('Document is not focused.', 'NotAllowedError')) }, class {} as unknown as typeof ClipboardItem),
      }),
    );
    act(() => hook.result.current.copy());
    await waitFor(() => expect(hook.result.current.message).toBe('Copied 1 item. The browser kept its text from the system clipboard: it can be pasted only in Vitela.'));
    expect(kept).toEqual([clipOf()]);
    await waitFor(() => expect(debug).toHaveBeenCalled());
    expect(notices).toEqual([]);
    debug.mockRestore();
  });

  it('pastes at the pointer over a page, and follows what it adds there', async () => {
    const clip = clipOf(true);
    const { hook, applied, pasted } = setup({ clip, pointer: { pageIndex: 0, point: { x: 40, y: 50 } } });
    expect(hook.result.current.canPaste).toBe(true);
    act(() => hook.result.current.paste(true));
    // The clip goes back as the core handed it out, its provenance included.
    expect(applied).toEqual([{ kind: 'pasteContent', page: 0, clip, at: { x: 40, y: 50 } }]);
    expect(pasted).toEqual([[0, { left: 40, top: 50, width: 200, height: 100 }]]);
    await waitFor(() => expect(hook.result.current.message).toBe('Pasted on page 1. Drag it into place.'));
  });

  it('pastes from the button where the clip was copied from, on the first page in view', () => {
    const { hook, applied } = setup({ clip: clipOf(), pointer: { pageIndex: 0, point: { x: 40, y: 50 } } });
    act(() => hook.result.current.paste());
    expect(applied).toEqual([{ kind: 'pasteContent', page: 1, clip: clipOf(), at: { x: 100, y: 200 } }]);
  });

  it('offers nothing while a step runs, with nothing selected, or with no clip', () => {
    expect(setup({ pending: true, clip: clipOf() }).hook.result.current).toMatchObject({ canCopy: false, canPaste: false });
    expect(setup({ selected: null }).hook.result.current).toMatchObject({ canCopy: false, canPaste: false });
  });

  it('answers Ctrl/⌘ + C and V on the page, never in a text field, and leaves a key it has nothing for to the browser', async () => {
    const { hook, applied, copies } = setup({ clip: clipOf(), pointer: { pageIndex: 0, point: { x: 1, y: 2 } } });
    const copyKey = new KeyboardEvent('keydown', { key: 'c', ctrlKey: true, cancelable: true, bubbles: true });
    act(() => void window.dispatchEvent(copyKey));
    expect(copyKey.defaultPrevented).toBe(true);
    await waitFor(() => expect(copies).toHaveLength(1));
    // A paste waits for the copy to be read.
    await waitFor(() => expect(hook.result.current.clipping).toBe(false));

    const field = document.body.appendChild(document.createElement('input'));
    const typed = new KeyboardEvent('keydown', { key: 'v', ctrlKey: true, cancelable: true, bubbles: true });
    act(() => void field.dispatchEvent(typed));
    expect(typed.defaultPrevented).toBe(false);
    expect(applied).toEqual([]);
    field.remove();

    const pasteKey = new KeyboardEvent('keydown', { key: 'v', metaKey: true, cancelable: true, bubbles: true });
    act(() => void window.dispatchEvent(pasteKey));
    expect(pasteKey.defaultPrevented).toBe(true);
    expect(applied).toEqual([{ kind: 'pasteContent', page: 0, clip: clipOf(), at: { x: 1, y: 2 } }]);
    cleanup();

    setup({ selected: null });
    const nothing = new KeyboardEvent('keydown', { key: 'x', ctrlKey: true, cancelable: true, bubbles: true });
    act(() => void window.dispatchEvent(nothing));
    expect(nothing.defaultPrevented).toBe(false);
  });
});

describe('ContentStatus clipboard buttons', () => {
  it('copies, cuts and pastes, each enabled only when it may be pressed', () => {
    const pressed: string[] = [];
    const clipboard = (canCopy: boolean, canPaste: boolean) => ({
      canCopy,
      canPaste,
      onCopy: () => void pressed.push('copy'),
      onCut: () => void pressed.push('cut'),
      onPaste: () => void pressed.push('paste'),
    });
    const { rerender } = render(<ContentStatus status="x" onDone={() => {}} clipboard={clipboard(false, false)} />);
    const group = screen.getByRole('group', { name: 'Clipboard' });
    for (const name of ['Copy', 'Cut', 'Paste']) expect(screen.getByRole('button', { name }).hasAttribute('disabled')).toBe(true);
    rerender(<ContentStatus status="x" onDone={() => {}} clipboard={clipboard(true, true)} />);
    for (const name of ['Copy', 'Cut', 'Paste']) fireEvent.click(screen.getByRole('button', { name }));
    expect(pressed).toEqual(['copy', 'cut', 'paste']);
    expect(group).toBeTruthy();
  });
});
