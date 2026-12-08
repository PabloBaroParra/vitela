import { act, renderHook } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { DocumentSignature, DocumentSignatures, Engine } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { useSignatures } from './useSignatures';

const signature = (fieldName: string): DocumentSignature => ({
  fieldName,
  pageIndex: 0,
  signerName: 'Ana',
  reason: null,
  location: null,
  signedAt: null,
  status: 'valid',
  problem: null,
  unsupportedReason: null,
  identity: 'notTrusted',
  signerCertificate: null,
});

function deferred() {
  let resolve!: (value: DocumentSignatures) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<DocumentSignatures>((yes, no) => {
    resolve = yes;
    reject = no;
  });
  return { promise, resolve, reject };
}

function setup(initialTrusted: readonly Uint8Array[] | null = []) {
  const asked: { trusted: readonly Uint8Array[]; answer: ReturnType<typeof deferred> }[] = [];
  const readSignatures = vi.fn((_handle: number, trusted: readonly Uint8Array[]) => {
    const answer = deferred();
    asked.push({ trusted, answer });
    return answer.promise;
  });
  const engine: Engine = fakeEngine({ readSignatures });
  const view = renderHook(({ revision, trusted }) => useSignatures(engine, 1, revision, trusted), {
    initialProps: { revision: {} as object, trusted: initialTrusted },
  });
  const shown = () => {
    const { state } = view.result.current;
    return state.status === 'ready' ? ['ready', state.read.signatures.map(({ fieldName }) => fieldName)] : [state.status];
  };
  const settle = (index: number, ...names: string[]) =>
    act(async () => asked[index]!.answer.resolve({ signatures: names.map(signature), pendingEdits: false }));
  return { ...view, asked, shown, settle };
}

describe('useSignatures', () => {
  it('loads, then keeps the list shown while an edit refreshes it', async () => {
    const { shown, settle, rerender, asked } = setup();
    expect(shown()).toEqual(['loading']);
    await settle(0, 'one');
    expect(shown()).toEqual(['ready', ['one']]);
    rerender({ revision: {}, trusted: [] });
    expect(asked).toHaveLength(2);
    expect(shown()).toEqual(['ready', ['one']]);
    await settle(1, 'one', 'two');
    expect(shown()).toEqual(['ready', ['one', 'two']]);
  });

  it('waits for the trust list, then verifies again whenever it changes', async () => {
    const { rerender, asked, settle, shown } = setup(null);
    expect(asked).toHaveLength(0);
    const revision = {};
    const first = [new Uint8Array([1])];
    rerender({ revision, trusted: first });
    expect(asked.map((ask) => ask.trusted)).toEqual([first]);
    await settle(0, 'one');
    const second = [new Uint8Array([1]), new Uint8Array([2])];
    rerender({ revision, trusted: second });
    expect(asked.map((ask) => ask.trusted)).toEqual([first, second]);
    expect(shown()).toEqual(['ready', ['one']]);
  });

  it('asks once more, not once per edit, for edits made while it is being answered', async () => {
    const { settle, rerender, asked } = setup();
    for (let i = 0; i < 5; i++) rerender({ revision: {}, trusted: [] });
    expect(asked).toHaveLength(1);
    await settle(0, 'old');
    expect(asked).toHaveLength(2);
  });

  it('says why it failed, and asks again on retry', async () => {
    const { result, asked, shown, settle } = setup();
    await act(async () => asked[0]!.answer.reject(Object.assign(new Error('no'), { name: 'UnsupportedOperation' })));
    expect(result.current.state).toMatchObject({ status: 'failed' });
    act(() => result.current.retry());
    expect(shown()).toEqual(['loading']);
    await settle(1, 'back');
    expect(shown()).toEqual(['ready', ['back']]);
  });
});
