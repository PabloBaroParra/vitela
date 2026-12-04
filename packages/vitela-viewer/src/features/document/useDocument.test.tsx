import { act, renderHook, waitFor } from '@testing-library/react';
import { StrictMode } from 'react';
import { describe, expect, it } from 'vitest';
import { EngineError } from '@vitela/core';
import type { DocumentInfo, Engine, OpenedDocument } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import type { WritableFileHandle } from '../../platform/fileHandle';
import { checkFileStamp } from '../../platform/fileStamp';
import { useDocument } from './useDocument';

function file(name: string, bytes = [37, 80, 68, 70]): File {
  return new File([new Uint8Array(bytes)], name, { type: 'application/pdf' });
}

function info(pageCount: number): DocumentInfo {
  return {
    pageCount,
    pages: Array(pageCount).fill({ widthPt: 612, heightPt: 792, rotationDegrees: 0 }),
    pageIds: Array.from({ length: pageCount }, (_, index) => index),
    textExtractionAllowed: true,
    documentAssemblyAllowed: true,
    blocks: [{ source: { kind: 'base' }, part: null, start: 0, count: pageCount }],
    importRefusal: null,
    annotationEditingAllowed: true,
    formFillAllowed: true,
    printAllowed: true,
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: Error) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

/**
 * An engine whose `open` is `open` with a handle added per successful open
 * (1, 2, ...), recording which handles the hook closes.
 */
function engineWith(open: (bytes: Uint8Array, password?: string) => Promise<DocumentInfo>) {
  let nextHandle = 1;
  const closed: number[] = [];
  const engine: Engine = fakeEngine({
    open: async (bytes, password): Promise<OpenedDocument> => {
      const opened = await open(bytes, password);
      return { handle: nextHandle++, info: opened };
    },
    close: async (handle) => {
      closed.push(handle);
    },
  });
  return Object.assign(engine, { closed });
}

/** An engine guarding its one document with `password`, like the core does. */
function lockedEngine(password: string, seen: (string | undefined)[] = []) {
  return engineWith(async (_bytes, given) => {
    seen.push(given);
    if (given === undefined) throw new EngineError('PasswordRequired', 'the document is encrypted');
    if (given !== password) throw new EngineError('WrongPassword', 'the password does not open it');
    return info(1);
  });
}

describe('useDocument', () => {
  it('starts with no document and nothing in progress', () => {
    const { result } = renderHook(() => useDocument(engineWith(() => new Promise(() => {}))));
    expect(result.current.state).toEqual({ document: null, activity: { kind: 'idle' } });
  });

  it('passes the file bytes to the engine and reports the opened document', async () => {
    const seen: number[][] = [];
    const engine = engineWith(async (bytes) => {
      seen.push([...bytes]);
      return info(2);
    });
    const { result } = renderHook(() => useDocument(engine));

    act(() => result.current.open(file('a.pdf', [1, 2, 3])));
    expect(result.current.state.activity).toEqual({ kind: 'opening', name: 'a.pdf' });

    await waitFor(() => expect(result.current.state.document).not.toBeNull());
    expect(result.current.state).toEqual({
      document: { name: 'a.pdf', info: info(2), handle: 1, generation: 1 },
      activity: { kind: 'idle' },
    });
    expect(seen).toEqual([[1, 2, 3]]);
  });

  it('reports a failed open with the engine message and keeps the open document', async () => {
    let fail = false;
    const engine = engineWith(async () => {
      if (fail) throw new EngineError('InvalidDocument', 'not a PDF');
      return info(1);
    });
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('good.pdf')));
    await waitFor(() => expect(result.current.state.document?.name).toBe('good.pdf'));

    fail = true;
    act(() => result.current.open(file('broken.pdf')));
    await waitFor(() =>
      expect(result.current.state.activity).toEqual({ kind: 'failed', name: 'broken.pdf', message: 'not a PDF' }),
    );
    expect(result.current.state.document?.name).toBe('good.pdf');
  });

  it('asks for a password when the document needs one', async () => {
    const { result } = renderHook(() => useDocument(lockedEngine('secret')));
    act(() => result.current.open(file('locked.pdf')));
    await waitFor(() =>
      expect(result.current.state.activity).toEqual({ kind: 'password', name: 'locked.pdf', wrong: false, checking: false }),
    );
    expect(result.current.state.document).toBeNull();
  });

  it('re-reads the file for each password attempt and flags a wrong password', async () => {
    const seen: (string | undefined)[] = [];
    const { result } = renderHook(() => useDocument(lockedEngine('secret', seen)));
    act(() => result.current.open(file('locked.pdf')));
    await waitFor(() => expect(result.current.state.activity.kind).toBe('password'));

    act(() => result.current.submitPassword('guess'));
    expect(result.current.state.activity).toMatchObject({ kind: 'password', checking: true });
    await waitFor(() =>
      expect(result.current.state.activity).toEqual({ kind: 'password', name: 'locked.pdf', wrong: true, checking: false }),
    );

    act(() => result.current.submitPassword('secret'));
    await waitFor(() => expect(result.current.state.document?.name).toBe('locked.pdf'));
    expect(result.current.state.activity).toEqual({ kind: 'idle' });
    expect(seen).toEqual([undefined, 'guess', 'secret']);
  });

  it('cancelling the password prompt keeps the previously open document', async () => {
    let locked = false;
    const engine = engineWith(async (_bytes, password) => {
      if (locked && password === undefined) throw new EngineError('PasswordRequired', 'encrypted');
      return info(3);
    });
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('first.pdf')));
    await waitFor(() => expect(result.current.state.document?.name).toBe('first.pdf'));

    locked = true;
    act(() => result.current.open(file('locked.pdf')));
    await waitFor(() => expect(result.current.state.activity.kind).toBe('password'));
    act(() => result.current.cancelPassword());

    expect(result.current.state).toEqual({
      document: { name: 'first.pdf', info: info(3), handle: 1, generation: 1 },
      activity: { kind: 'idle' },
    });
  });

  it('shows a non-password failure during a password attempt as a failed open', async () => {
    const engine = engineWith(async (_bytes, password) => {
      if (password === undefined) throw new EngineError('PasswordRequired', 'encrypted');
      throw new EngineError('UnsupportedSecurityHandler', 'cannot decrypt this handler');
    });
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('odd.pdf')));
    await waitFor(() => expect(result.current.state.activity.kind).toBe('password'));
    act(() => result.current.submitPassword('x'));
    await waitFor(() =>
      expect(result.current.state.activity).toEqual({
        kind: 'failed',
        name: 'odd.pdf',
        message: 'cannot decrypt this handler',
      }),
    );
  });

  it('ignores a slower earlier open once a later one was started', async () => {
    const first = deferred<DocumentInfo>();
    const second = deferred<DocumentInfo>();
    const pending = [first, second];
    const engine = engineWith(() => pending.shift()!.promise);
    const { result } = renderHook(() => useDocument(engine));

    act(() => result.current.open(file('first.pdf')));
    act(() => result.current.open(file('second.pdf')));
    await act(async () => second.resolve(info(5)));
    await act(async () => first.resolve(info(1)));

    expect(result.current.state.document).toMatchObject({ name: 'second.pdf', info: info(5) });
  });

  it('ignores a password submitted after a newer file was picked', async () => {
    const seen: (string | undefined)[] = [];
    const { result } = renderHook(() => useDocument(lockedEngine('secret', seen)));
    act(() => result.current.open(file('locked.pdf')));
    await waitFor(() => expect(result.current.state.activity.kind).toBe('password'));
    act(() => result.current.cancelPassword());
    act(() => result.current.submitPassword('secret'));
    expect(result.current.state.activity).toEqual({ kind: 'idle' });
    expect(seen).toEqual([undefined]);
  });

  it('closes the document it replaces, once the new one opened', async () => {
    const engine = engineWith(async () => info(1));
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('first.pdf')));
    await waitFor(() => expect(result.current.state.document?.handle).toBe(1));
    expect(engine.closed).toEqual([]);

    act(() => result.current.open(file('second.pdf')));
    await waitFor(() => expect(result.current.state.document?.handle).toBe(2));
    expect(engine.closed).toEqual([1]);
  });

  it('closes a document whose password check finished after Cancel, and keeps the shown one', async () => {
    const check = deferred<DocumentInfo>();
    let locked = false;
    const engine = engineWith(async (_bytes, password) => {
      if (!locked) return info(3);
      if (password === undefined) throw new EngineError('PasswordRequired', 'encrypted');
      return check.promise;
    });
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('first.pdf')));
    await waitFor(() => expect(result.current.state.document?.handle).toBe(1));

    locked = true;
    act(() => result.current.open(file('locked.pdf')));
    await waitFor(() => expect(result.current.state.activity.kind).toBe('password'));
    act(() => result.current.submitPassword('secret'));
    act(() => result.current.cancelPassword());
    // The engine opened it anyway: the UI must hand it back, not ignore it.
    await act(async () => check.resolve(info(1)));

    expect(result.current.state.document).toMatchObject({ name: 'first.pdf', handle: 1 });
    expect(engine.closed).toEqual([2]);
  });

  it('closes a slower earlier open that a later one superseded', async () => {
    const first = deferred<DocumentInfo>();
    const second = deferred<DocumentInfo>();
    const pending = [first, second];
    const engine = engineWith(() => pending.shift()!.promise);
    const { result } = renderHook(() => useDocument(engine));

    act(() => result.current.open(file('first.pdf')));
    act(() => result.current.open(file('second.pdf')));
    await act(async () => second.resolve(info(5)));
    await act(async () => first.resolve(info(1)));

    // second.pdf resolved first and got handle 1; the late first.pdf got 2.
    expect(result.current.state.document).toMatchObject({ name: 'second.pdf', handle: 1 });
    expect(engine.closed).toEqual([2]);
  });

  it('keeps the file handle it was given, through a password prompt', async () => {
    const fileHandle = { name: 'locked.pdf' } as WritableFileHandle;
    const { result } = renderHook(() => useDocument(lockedEngine('secret')));
    act(() => result.current.open(file('locked.pdf'), fileHandle));
    await waitFor(() => expect(result.current.state.activity.kind).toBe('password'));
    act(() => result.current.submitPassword('secret'));
    await waitFor(() => expect(result.current.state.document?.fileHandle).toBe(fileHandle));
  });

  it('a file opened without a handle does not inherit the previous one', async () => {
    const engine = engineWith(async () => info(1));
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('first.pdf'), { name: 'first.pdf' } as WritableFileHandle));
    await waitFor(() => expect(result.current.state.document?.fileHandle).toBeDefined());
    act(() => result.current.open(file('second.pdf')));
    await waitFor(() => expect(result.current.state.document?.name).toBe('second.pdf'));
    expect(result.current.state.document?.fileHandle).toBeUndefined();
  });

  it('records the opened file as it is on disk, so a later save can tell it changed', async () => {
    const disk = { lastModified: 1000, size: 4 };
    const fileHandle: WritableFileHandle = {
      name: 'a.pdf',
      createWritable: async () => ({ write: async () => {}, close: async () => {} }),
      getFile: async () => ({ ...disk }),
    };
    const engine = engineWith(async () => info(1));
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('a.pdf'), fileHandle));
    await waitFor(() => expect(result.current.state.document?.name).toBe('a.pdf'));

    expect(await checkFileStamp(fileHandle)).toBe('unchanged');
    disk.lastModified = 2000;
    expect(await checkFileStamp(fileHandle)).toBe('changed');
  });

  it('takes the baseline from the stamp the host read the file with, not from the disk at open', async () => {
    // A file read before the open (a launch, read while the engine loaded):
    // a change made since must count as a change.
    const disk = { lastModified: 2000, size: 5 };
    const fileHandle: WritableFileHandle = {
      name: 'a.pdf',
      createWritable: async () => ({ write: async () => {}, close: async () => {} }),
      getFile: async () => ({ ...disk }),
    };
    const engine = engineWith(async () => info(1));
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('a.pdf'), fileHandle, { lastModified: 1000, size: 4 }));
    await waitFor(() => expect(result.current.state.document?.name).toBe('a.pdf'));

    expect(await checkFileStamp(fileHandle)).toBe('changed');
    Object.assign(disk, { lastModified: 1000, size: 4 });
    expect(await checkFileStamp(fileHandle)).toBe('unchanged');
  });

  it('takes the edited page list and history of the document on screen', async () => {
    const engine = engineWith(async () => info(3));
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('a.pdf')));
    await waitFor(() => expect(result.current.state.document).not.toBeNull());

    let revised = false;
    act(() => {
      revised = result.current.revise(1, { info: info(2), canUndo: true, canRedo: false, annotations: [], addedAnnotationId: null, formFields: [] });
    });
    expect(revised).toBe(true);
    expect(result.current.state.document).toMatchObject({ info: info(2), generation: 1, canUndo: true, canRedo: false });
  });

  it('keeps the repaint in place every edit answers with, 0 when the engine does not say', async () => {
    const engine = engineWith(async () => info(1));
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('a.pdf')));
    await waitFor(() => expect(result.current.state.document).not.toBeNull());
    expect(result.current.state.document?.paintRevision ?? 0).toBe(0);
    const edited = { info: info(1), canUndo: true, canRedo: false, annotations: [], addedAnnotationId: null, formFields: [] };
    act(() => void result.current.revise(1, { ...edited, paintRevision: 4 }));
    expect(result.current.state.document?.paintRevision).toBe(4);
    act(() => void result.current.revise(1, edited));
    expect(result.current.state.document?.paintRevision).toBe(0);
  });

  it('keeps the annotation snapshot every edit answers with', async () => {
    const engine = engineWith(async () => info(1));
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('a.pdf')));
    await waitFor(() => expect(result.current.state.document).not.toBeNull());
    // A fresh session has none: the file's own annotations are in pdfium's bitmap.
    expect(result.current.state.document?.annotations ?? []).toEqual([]);

    const highlight = {
      id: 1,
      pageIndex: 0,
      kind: 'highlight' as const,
      rect: { left: 72, top: 100, width: 200, height: 18 },
      color: { r: 255, g: 220, b: 0 },
    };
    act(() => {
      result.current.revise(1, { info: info(1), canUndo: true, canRedo: false, annotations: [highlight], addedAnnotationId: 1, formFields: [] });
    });
    expect(result.current.state.document?.annotations).toEqual([highlight]);
    // An undo takes it away again.
    act(() => {
      result.current.revise(1, { info: info(1), canUndo: false, canRedo: true, annotations: [], addedAnnotationId: null, formFields: [] });
    });
    expect(result.current.state.document?.annotations).toEqual([]);
  });

  it('keeps the form fields every edit answers with', async () => {
    const engine = engineWith(async () => info(1));
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('a.pdf')));
    await waitFor(() => expect(result.current.state.document).not.toBeNull());
    // Not known at open: the viewer asks the engine for them.
    expect(result.current.state.document?.formFields).toBeUndefined();

    const field = {
      id: 1,
      pageIndex: 0,
      kind: 'checkbox' as const,
      name: 'subscribe',
      rect: { left: 72, top: 100, width: 14, height: 14 },
      existing: true,
      checked: true,
    };
    act(() => {
      result.current.revise(1, { info: info(1), canUndo: true, canRedo: false, annotations: [], addedAnnotationId: null, formFields: [field] });
    });
    expect(result.current.state.document?.formFields).toEqual([field]);
  });

  it('ignores an edit of a document that is no longer on screen', async () => {
    const engine = engineWith(async () => info(3));
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('a.pdf')));
    await waitFor(() => expect(result.current.state.document?.handle).toBe(1));
    act(() => result.current.open(file('b.pdf')));
    await waitFor(() => expect(result.current.state.document?.handle).toBe(2));

    let revised = true;
    act(() => {
      revised = result.current.revise(1, { info: info(1), canUndo: true, canRedo: false, annotations: [], addedAnnotationId: null, formFields: [] });
    });
    // The caller learns it, so it does not mark the new document dirty either.
    expect(revised).toBe(false);
    expect(result.current.state.document?.info).toEqual(info(3));
    expect(result.current.state.document?.canUndo).toBeUndefined();
  });
  it('remembers which file each imported PDF came from, for the document on screen only', async () => {
    const engine = engineWith(async () => info(3));
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('a.pdf')));
    await waitFor(() => expect(result.current.state.document?.handle).toBe(1));

    act(() => result.current.nameSources(1, [[1, 'b.pdf']]));
    act(() => result.current.nameSources(1, [[2, 'c.pdf']]));
    act(() => result.current.nameSources(9, [[3, 'x.pdf']]));
    expect([...(result.current.state.document?.sourceNames ?? [])]).toEqual([
      [1, 'b.pdf'],
      [2, 'c.pdf'],
    ]);

    act(() => result.current.open(file('d.pdf')));
    await waitFor(() => expect(result.current.state.document?.handle).toBe(2));
    expect(result.current.state.document?.sourceNames).toBeUndefined();
  });

  it('keeps each stamp’s image by its annotation id, for the document on screen only', async () => {
    const engine = engineWith(async () => info(3));
    const { result } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('a.pdf')));
    await waitFor(() => expect(result.current.state.document?.handle).toBe(1));
    expect(result.current.state.document?.stampImages).toBeUndefined();

    act(() => result.current.keepStampImage(1, 4, 'data:image/png;base64,AAAA'));
    act(() => result.current.keepStampImage(1, 9, 'data:image/jpeg;base64,BBBB'));
    act(() => result.current.keepStampImage(5, 1, 'data:image/png;base64,CCCC'));
    expect([...(result.current.state.document?.stampImages ?? [])]).toEqual([
      [4, 'data:image/png;base64,AAAA'],
      [9, 'data:image/jpeg;base64,BBBB'],
    ]);

    // An edit keeps them: an undone stamp comes back by redo with the same id.
    act(() => {
      result.current.revise(1, { info: info(3), canUndo: false, canRedo: true, annotations: [], addedAnnotationId: null, formFields: [] });
    });
    expect(result.current.state.document?.stampImages?.size).toBe(2);

    act(() => result.current.open(file('d.pdf')));
    await waitFor(() => expect(result.current.state.document?.handle).toBe(2));
    expect(result.current.state.document?.stampImages).toBeUndefined();
  });

  it('opens any named source of bytes, not only a File', async () => {
    const seen: number[][] = [];
    const engine = engineWith(async (bytes) => (seen.push([...bytes]), info(1)));
    const { result } = renderHook(() => useDocument(engine));
    const source = { name: 'fetched.pdf', arrayBuffer: async () => new Uint8Array([9, 8]).buffer };

    act(() => result.current.open(source));
    await waitFor(() => expect(result.current.state.document?.name).toBe('fetched.pdf'));
    expect(seen).toEqual([[9, 8]]);
  });

  it('reports a source whose bytes cannot be read as a failed open, with its message', async () => {
    const engine = engineWith(async () => info(1));
    const { result } = renderHook(() => useDocument(engine));
    const source = { name: 'gone.pdf', arrayBuffer: () => Promise.reject(new Error('HTTP 404 Not Found')) };

    act(() => result.current.open(source));
    await waitFor(() =>
      expect(result.current.state.activity).toEqual({ kind: 'failed', name: 'gone.pdf', message: 'HTTP 404 Not Found' }),
    );
  });

  it('closes the document on screen in the engine when it unmounts', async () => {
    const engine = engineWith(async () => info(1));
    const { result, unmount } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('a.pdf')));
    await waitFor(() => expect(result.current.state.document?.handle).toBe(1));

    unmount();
    expect(engine.closed).toEqual([1]);
  });

  it('closes a document the engine finishes opening after the editor unmounted', async () => {
    const opening = deferred<DocumentInfo>();
    const engine = engineWith(() => opening.promise);
    const { result, unmount } = renderHook(() => useDocument(engine));
    act(() => result.current.open(file('a.pdf')));

    unmount();
    await act(async () => opening.resolve(info(1)));
    expect(engine.closed).toEqual([1]);
  });

  it('keeps a document opened under StrictMode, whose effects run twice on mount', async () => {
    const engine = engineWith(async () => info(1));
    const { result } = renderHook(() => useDocument(engine), { wrapper: StrictMode });
    act(() => result.current.open(file('a.pdf')));

    await waitFor(() => expect(result.current.state.document?.handle).toBe(1));
    expect(engine.closed).toEqual([]);
  });
});
