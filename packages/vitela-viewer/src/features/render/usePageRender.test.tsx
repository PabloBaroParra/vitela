import { renderHook, waitFor } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { Engine, RenderedPage } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { usePageRender } from './usePageRender';

const page: RenderedPage = { width: 1, height: 1, rgba: new Uint8ClampedArray(4) };

function engineWith(renderPage: Engine['renderPage']): Engine {
  return fakeEngine({ renderPage });
}

describe('usePageRender', () => {
  it('renders nothing while there is no document', () => {
    const calls: unknown[] = [];
    const engine = engineWith(async (...args) => {
      calls.push(args);
      return page;
    });
    const { result } = renderHook(() => usePageRender(engine, null, 0, 144));
    expect(result.current).toEqual({ status: 'idle' });
    expect(calls).toHaveLength(0);
  });

  it('renders the requested page of the given document at the requested dpi', async () => {
    const calls: [number, number, number][] = [];
    const engine = engineWith(async (document, index, dpi) => {
      calls.push([document, index, dpi]);
      return page;
    });
    const { result } = renderHook(() => usePageRender(engine, 7, 0, 144));
    expect(result.current).toEqual({ status: 'rendering' });
    await waitFor(() => expect(result.current).toEqual({ status: 'rendered', page }));
    expect(calls).toEqual([[7, 0, 144]]);
  });

  it('re-renders when another document is given', async () => {
    let calls = 0;
    const engine = engineWith(async () => {
      calls++;
      return page;
    });
    const { result, rerender } = renderHook(({ document }) => usePageRender(engine, document, 0, 144), {
      initialProps: { document: 1 },
    });
    await waitFor(() => expect(result.current.status).toBe('rendered'));
    rerender({ document: 2 });
    await waitFor(() => expect(calls).toBe(2));
  });

  it('reports a failed render with the engine message', async () => {
    const engine = engineWith(() => Promise.reject(new Error('render: out of memory')));
    const { result } = renderHook(() => usePageRender(engine, 1, 0, 144));
    await waitFor(() => expect(result.current).toEqual({ status: 'failed', message: 'render: out of memory' }));
  });

  it('keeps showing the previous bitmap while a new dpi renders, then swaps it', async () => {
    const sharp: RenderedPage = { width: 2, height: 2, rgba: new Uint8ClampedArray(16) };
    let resolveSharp!: (page: RenderedPage) => void;
    const engine = engineWith((_document, _index, dpi) =>
      dpi === 72 ? Promise.resolve(page) : new Promise((resolve) => (resolveSharp = resolve)),
    );
    const { result, rerender } = renderHook(({ dpi }) => usePageRender(engine, 1, 0, dpi), {
      initialProps: { dpi: 72 },
    });
    await waitFor(() => expect(result.current).toEqual({ status: 'rendered', page }));

    rerender({ dpi: 144 });
    expect(result.current).toEqual({ status: 'rendering', previous: page });
    resolveSharp(sharp);
    await waitFor(() => expect(result.current).toEqual({ status: 'rendered', page: sharp }));
  });

  it('ignores a render that finishes after the dpi moved on', async () => {
    const pending: ((page: RenderedPage) => void)[] = [];
    const engine = engineWith(() => new Promise((resolve) => pending.push(resolve)));
    const { result, rerender } = renderHook(({ dpi }) => usePageRender(engine, 1, 0, dpi), {
      initialProps: { dpi: 72 },
    });
    rerender({ dpi: 144 });
    const late: RenderedPage = { width: 1, height: 2, rgba: new Uint8ClampedArray(8) };
    const current: RenderedPage = { width: 2, height: 4, rgba: new Uint8ClampedArray(32) };
    pending[1]!(current);
    await waitFor(() => expect(result.current).toEqual({ status: 'rendered', page: current }));
    pending[0]!(late);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(result.current).toEqual({ status: 'rendered', page: current });
  });

  it('never carries a bitmap over to another document', async () => {
    const engine = engineWith(() => Promise.resolve(page));
    const { result, rerender } = renderHook(({ document }) => usePageRender(engine, document, 0, 72), {
      initialProps: { document: 1 },
    });
    await waitFor(() => expect(result.current.status).toBe('rendered'));
    rerender({ document: 2 });
    expect(result.current).toEqual({ status: 'rendering' });
  });

  it('re-renders, without the old bitmap, when another page comes to this position', async () => {
    let calls = 0;
    const engine = engineWith(async () => {
      calls++;
      return page;
    });
    const { result, rerender } = renderHook(({ pageKey }) => usePageRender(engine, 1, 0, 72, pageKey), {
      initialProps: { pageKey: '4/0' },
    });
    await waitFor(() => expect(result.current.status).toBe('rendered'));
    // The same page again (an annotation step): nothing to paint.
    rerender({ pageKey: '4/0' });
    expect(calls).toBe(1);
    // Undoing a move or a turn: the position shows another page now.
    rerender({ pageKey: '4/90' });
    expect(result.current).toEqual({ status: 'rendering' });
    await waitFor(() => expect(result.current.status).toBe('rendered'));
    expect(calls).toBe(2);
  });

  it('paints the same page again, keeping its bitmap meanwhile, when what pdfium draws on it changed', async () => {
    const filled: RenderedPage = { width: 1, height: 1, rgba: new Uint8ClampedArray([1, 2, 3, 4]) };
    let calls = 0;
    const engine = engineWith(async () => (++calls === 1 ? page : filled));
    const { result, rerender } = renderHook(({ paintKey }) => usePageRender(engine, 1, 0, 72, '4/0', paintKey), {
      initialProps: { paintKey: 'a' },
    });
    await waitFor(() => expect(result.current).toEqual({ status: 'rendered', page }));
    rerender({ paintKey: 'a' });
    expect(calls).toBe(1);
    // A form field on it was filled in: the same page, other pixels.
    rerender({ paintKey: 'b' });
    expect(result.current).toEqual({ status: 'rendering', previous: page });
    await waitFor(() => expect(result.current).toEqual({ status: 'rendered', page: filled }));
    expect(calls).toBe(2);
  });

  it('paints the page again when its annotations are hidden or shown, and drops a render under the old setting', async () => {
    const asked: { readonly hide: boolean | undefined; readonly land: (page: RenderedPage) => void }[] = [];
    const engine = engineWith((_document, _index, _dpi, options) =>
      new Promise((resolve) => asked.push({ hide: options?.hideAnnotations, land: resolve })),
    );
    const { result, rerender } = renderHook(({ hide }) => usePageRender(engine, 1, 0, 72, '4/0', '', hide), {
      initialProps: { hide: false },
    });
    asked[0]!.land(page);
    await waitFor(() => expect(result.current).toEqual({ status: 'rendered', page }));

    // Hidden, then shown before that render lands: it is dropped, whenever it lands.
    rerender({ hide: true });
    expect(result.current).toEqual({ status: 'rendering', previous: page });
    rerender({ hide: false });
    expect(asked.map(({ hide }) => hide)).toEqual([false, true, false]);
    const bare: RenderedPage = { width: 1, height: 1, rgba: new Uint8ClampedArray([1, 2, 3, 4]) };
    const marked: RenderedPage = { width: 1, height: 1, rgba: new Uint8ClampedArray([5, 6, 7, 8]) };
    asked[2]!.land(marked);
    await waitFor(() => expect(result.current).toEqual({ status: 'rendered', page: marked }));
    asked[1]!.land(bare);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(result.current).toEqual({ status: 'rendered', page: marked });
  });
});
