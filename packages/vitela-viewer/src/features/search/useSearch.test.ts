import { act, renderHook, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { EngineError } from '@vitela/core';
import type { Engine, SearchHit } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { currentHit } from './searchState';
import { useSearch } from './useSearch';

const hit = (pageIndex: number): SearchHit => ({ pageIndex, rects: new Float32Array([0, 0, 1, 1]) });

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((res) => {
    resolve = res;
  });
  return { promise, resolve };
}

describe('useSearch', () => {
  it('searches the document it was given and starts at the first match', async () => {
    const calls: unknown[][] = [];
    const engine = fakeEngine({ search: async (...args) => (calls.push(args), [hit(2), hit(5)]) });
    const { result } = renderHook(() => useSearch(engine, 7, () => {}));

    act(() => result.current.submit('beta', false));
    expect(result.current.state).toEqual({ kind: 'searching', query: 'beta' });
    await waitFor(() => expect(result.current.state.kind).toBe('found'));
    expect(calls).toEqual([[7, 'beta', { matchCase: false }]]);
    expect(currentHit(result.current.state)?.pageIndex).toBe(2);
  });

  it('moves on when the same query is submitted again, and back with Shift', async () => {
    const engine = fakeEngine({ search: async () => [hit(0), hit(1), hit(2)] });
    const { result } = renderHook(() => useSearch(engine, 1, () => {}));
    act(() => result.current.submit('beta', false));
    await waitFor(() => expect(result.current.state.kind).toBe('found'));

    act(() => result.current.submit('beta', false));
    expect(currentHit(result.current.state)?.pageIndex).toBe(1);
    act(() => result.current.submit('beta', true));
    act(() => result.current.submit('beta', true));
    expect(currentHit(result.current.state)?.pageIndex).toBe(2);
    act(() => result.current.next());
    expect(currentHit(result.current.state)?.pageIndex).toBe(0);
  });

  it('keeps only the answer to the latest query', async () => {
    const slow = deferred<SearchHit[]>();
    const engine = fakeEngine({
      search: (_document, query) => (query === 'alpha' ? slow.promise : Promise.resolve([hit(9)])),
    });
    const { result } = renderHook(() => useSearch(engine, 1, () => {}));
    act(() => result.current.submit('alpha', false));
    act(() => result.current.submit('beta', false));
    await waitFor(() => expect(result.current.state.kind).toBe('found'));
    await act(async () => slow.resolve([hit(1)]));
    expect(result.current.state).toMatchObject({ query: 'beta' });
    expect(currentHit(result.current.state)?.pageIndex).toBe(9);
  });

  it('clears on an empty query without asking the engine', () => {
    const search = vi.fn();
    const { result } = renderHook(() => useSearch(fakeEngine({ search }), 1, () => {}));
    act(() => result.current.submit('', false));
    expect(result.current.state).toEqual({ kind: 'idle' });
    expect(search).not.toHaveBeenCalled();
  });

  it('reports TextExtractionDenied to the viewer instead of as a failure', async () => {
    const onDenied = vi.fn();
    const engine = fakeEngine({
      search: () => Promise.reject(new EngineError('TextExtractionDenied', 'text extraction is not permitted')),
    });
    const { result } = renderHook(() => useSearch(engine, 1, onDenied));
    act(() => result.current.submit('beta', false));
    await waitFor(() => expect(onDenied).toHaveBeenCalledOnce());
    expect(result.current.state).toEqual({ kind: 'idle' });
  });

  it('shows any other failure', async () => {
    const engine = fakeEngine({ search: () => Promise.reject(new EngineError('RenderFailed', 'pdfium said no')) });
    const { result } = renderHook(() => useSearch(engine, 1, () => {}));
    act(() => result.current.submit('beta', false));
    await waitFor(() => expect(result.current.state).toEqual({ kind: 'failed', query: 'beta', message: 'pdfium said no' }));
  });

  /** An engine that finds `hits` with match case on, and `all` with it off. */
  const caseEngine = (all: SearchHit[], hits: SearchHit[]) =>
    fakeEngine({ search: async (_document, _query, options) => (options?.matchCase ? hits : all) });

  it('searches again when match case changes, and stays by the current match', async () => {
    const { result } = renderHook(() => useSearch(caseEngine([hit(0), hit(1), hit(4), hit(6)], [hit(0), hit(4)]), 1, () => {}));
    act(() => result.current.type('beta'));
    act(() => result.current.submit('beta', false));
    await waitFor(() => expect(result.current.state.kind).toBe('found'));
    act(() => result.current.previous());
    expect(currentHit(result.current.state)?.pageIndex).toBe(6);

    act(() => result.current.changeMatchCase(true));
    expect(result.current.matchCase).toBe(true);
    await waitFor(() => expect(result.current.state).toMatchObject({ kind: 'found', current: 1 }));
    expect(currentHit(result.current.state)?.pageIndex).toBe(4);
    act(() => result.current.changeMatchCase(false));
    await waitFor(() => expect(result.current.state).toMatchObject({ kind: 'found', current: 2 }));
  });

  it('remembers the place through a search that finds nothing, and forgets it at the next query', async () => {
    const { result } = renderHook(() => useSearch(caseEngine([hit(0), hit(4)], []), 1, () => {}));
    act(() => result.current.type('beta'));
    act(() => result.current.submit('beta', true));
    await waitFor(() => expect(result.current.state.kind).toBe('found'));
    act(() => result.current.next());
    act(() => result.current.changeMatchCase(true));
    await waitFor(() => expect(result.current.state).toMatchObject({ kind: 'found', hits: [] }));
    act(() => result.current.changeMatchCase(false));
    await waitFor(() => expect(currentHit(result.current.state)?.pageIndex).toBe(4));
    act(() => result.current.submit('gamma', false));
    await waitFor(() => expect(result.current.state).toMatchObject({ kind: 'found', query: 'gamma', current: 0 }));
  });

  it('starts a word not searched yet at its first match, also from match case', async () => {
    const { result } = renderHook(() => useSearch(caseEngine([hit(0), hit(4)], [hit(1), hit(4)]), 1, () => {}));
    act(() => result.current.type('beta'));
    act(() => result.current.submit('beta', false));
    await waitFor(() => expect(result.current.state.kind).toBe('found'));
    act(() => result.current.next());
    act(() => result.current.type('gamma'));
    act(() => result.current.changeMatchCase(true));
    await waitFor(() => expect(result.current.state).toMatchObject({ kind: 'found', query: 'gamma', current: 0 }));
  });

  it('waits at Enter for the same query still being searched, and keeps the place when it retries a failed one', async () => {
    const answers = [Promise.resolve([hit(0), hit(4)]), Promise.reject(new EngineError('RenderFailed', 'no')), deferred<SearchHit[]>()] as const;
    answers[1].catch(() => {});
    const search = vi.fn<Engine['search']>();
    search.mockReturnValueOnce(answers[0]).mockReturnValueOnce(answers[1]).mockReturnValueOnce(answers[2].promise);
    const { result } = renderHook(() => useSearch(fakeEngine({ search }), 1, () => {}));
    act(() => result.current.type('beta'));
    act(() => result.current.submit('beta', false));
    await waitFor(() => expect(result.current.state.kind).toBe('found'));
    act(() => result.current.next());
    act(() => result.current.changeMatchCase(true));
    await waitFor(() => expect(result.current.state.kind).toBe('failed'));

    act(() => result.current.submit('beta', false));
    act(() => result.current.submit('beta', false));
    expect(search).toHaveBeenCalledTimes(3);
    await act(async () => answers[2].resolve([hit(0), hit(1), hit(4)]));
    expect(result.current.state).toMatchObject({ kind: 'found', current: 2 });
  });

  it('only notes match case with nothing typed', () => {
    const search = vi.fn();
    const { result } = renderHook(() => useSearch(fakeEngine({ search }), 1, () => {}));
    act(() => result.current.changeMatchCase(true));
    expect(result.current.matchCase).toBe(true);
    expect(search).not.toHaveBeenCalled();
  });

  it('searches again for a query that found nothing: the document may have changed', async () => {
    const search = vi.fn(async (): Promise<SearchHit[]> => []);
    const { result } = renderHook(() => useSearch(fakeEngine({ search }), 1, () => {}));
    for (const times of [1, 2]) {
      act(() => result.current.submit('beta', false));
      await waitFor(() => expect(result.current.state.kind).toBe('found'));
      expect(search).toHaveBeenCalledTimes(times);
    }
  });

  it('leaving stops a search still running and keeps matches already found; emptying the box drops them', async () => {
    const slow = deferred<SearchHit[]>();
    const engine = fakeEngine({ search: (_document, query) => (query === 'slow' ? slow.promise : Promise.resolve([hit(1)])) });
    const { result } = renderHook(() => useSearch(engine, 1, () => {}));
    act(() => result.current.submit('slow', false));
    act(() => result.current.leave());
    expect(result.current.state).toEqual({ kind: 'idle' });
    await act(async () => slow.resolve([hit(3)]));
    expect(result.current.state).toEqual({ kind: 'idle' });

    act(() => result.current.submit('beta', false));
    await waitFor(() => expect(result.current.state.kind).toBe('found'));
    act(() => result.current.leave());
    expect(result.current.state.kind).toBe('found');
    act(() => result.current.type('bet'));
    expect(result.current.state.kind).toBe('found');
    act(() => result.current.type(''));
    expect(result.current.state).toEqual({ kind: 'idle' });
  });
});
