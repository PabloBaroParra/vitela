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
  signedAtSource: null,
  status: 'valid',
  problem: null,
  unsupportedReason: null,
  identity: 'notTrusted',
  identityProblem: null,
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
  const view = renderHook(({ handle, trusted }) => useSignatures(engine, handle, trusted), {
    initialProps: { handle: 1, trusted: initialTrusted },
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
  it('checks once per document, not once per edit, and keeps the list shown while a new one loads', async () => {
    const { shown, settle, rerender, asked } = setup();
    expect(shown()).toEqual(['loading']);
    await settle(0, 'one');
    expect(shown()).toEqual(['ready', ['one']]);
    // A render for an edit: same document, same trust list.
    rerender({ handle: 1, trusted: [] });
    expect(asked).toHaveLength(1);
    // The document reopened: a new handle is a new document.
    rerender({ handle: 2, trusted: [] });
    expect(asked).toHaveLength(2);
    await settle(1, 'one', 'two');
    expect(shown()).toEqual(['ready', ['one', 'two']]);
  });

  it('checks against none while the trust list is not known, and against the list once it is', async () => {
    const { rerender, asked, settle, shown, result } = setup(null);
    expect(asked.map((ask) => ask.trusted)).toEqual([[]]);
    await settle(0, 'one');
    expect(shown()).toEqual(['ready', ['one']]);
    expect(result.current.identityKnown).toBe(false);
    const first = [new Uint8Array([1])];
    rerender({ handle: 1, trusted: first });
    expect(asked.map((ask) => ask.trusted)).toEqual([[], first]);
    expect(result.current.identityKnown).toBe(false);
    await settle(1, 'one');
    expect(result.current.identityKnown).toBe(true);
    const second = [new Uint8Array([1]), new Uint8Array([2])];
    rerender({ handle: 1, trusted: second });
    expect(asked.map((ask) => ask.trusted)).toEqual([[], first, second]);
    expect(shown()).toEqual(['ready', ['one']]);
  });

  it('takes an empty trust list as known without checking again', async () => {
    const { rerender, asked, settle, result } = setup(null);
    await settle(0, 'one');
    rerender({ handle: 1, trusted: [] });
    expect(asked).toHaveLength(1);
    expect(result.current.identityKnown).toBe(true);
  });

  it('asks once more, not once per change, for changes made while it is being answered', async () => {
    const { settle, rerender, asked } = setup();
    for (let i = 0; i < 5; i++) rerender({ handle: 1, trusted: [new Uint8Array([i])] });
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
