import { act, renderHook, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { EDIT_NOT_PERMITTED } from '@vitela/core';
import type { Edit, Engine, FormField } from '@vitela/core';
import type { ChangeOutcome, Session } from '../annotations/useAnnotationEdits';
import { fakeEngine } from '../../test/fakeEngine';
import { useFormAuthoring, type FormAuthoringQueue } from './useFormAuthoring';

const PLACED: FormField = {
  id: 9,
  pageIndex: 1,
  kind: 'text',
  name: 'Text_1',
  rect: { left: 72, top: 100, width: 144, height: 36 },
  existing: false,
  multiline: false,
  maxLength: null,
  value: '',
};

const pages = [
  { widthPt: 612, heightPt: 792, rotationDegrees: 0 },
  { widthPt: 792, heightPt: 612, rotationDegrees: 90 },
];
const session: Session = { info: { pages, pageIds: [10, 11] }, annotations: [], formFields: [PLACED] };

/** A queue that runs each step at once over `session`, and records what it would send. */
function queue(failure?: { readonly kind: string; readonly message: string }) {
  const sent: Edit[] = [];
  const apply = vi.fn(async (build: (now: Session) => Edit | null): Promise<ChangeOutcome> => {
    let edit: Edit | null;
    try {
      edit = build(session);
    } catch (error) {
      return { status: 'failed', kind: null, message: (error as Error).message };
    }
    if (!edit) return { status: 'changed' };
    if (failure) return { status: 'failed', ...failure };
    sent.push(edit);
    return { status: 'changed' };
  });
  return { editing: { apply } satisfies FormAuthoringQueue, sent };
}

function engineRefusing(reason: string | null): Engine {
  return fakeEngine({ formFieldEditingRefusal: async () => reason });
}

async function authoring(editing: FormAuthoringQueue, reason: string | null = null) {
  const engine = engineRefusing(reason);
  const shown = [PLACED];
  const hook = renderHook(() => useFormAuthoring(engine, 1, editing, shown));
  await waitFor(() => expect(hook.result.current.refusal).not.toBeUndefined());
  return hook;
}

describe('useFormAuthoring', () => {
  it('places the armed kind where the page is clicked, turned with the page, named as typed, then disarms', async () => {
    const { editing, sent } = queue();
    const { result } = await authoring(editing);
    expect(result.current.allowed).toBe(true);
    act(() => result.current.arm('text'));
    act(() => result.current.setName('  Signatory '));
    expect(result.current.armed).toEqual({ mode: 'place', kind: 'text' });

    await act(() => result.current.click(1, '11/90', { x: 100, y: 50 }));
    expect(sent).toEqual([
      { kind: 'addFormField', page: 1, fieldKind: 'text', rect: { left: 100, top: 50, width: 36, height: 144 }, name: 'Signatory' },
    ]);
    expect(result.current.armed).toBeNull();
    expect(result.current.name).toBe('');
  });

  it('names a field after its kind when no name is typed, and choosing the armed kind again disarms it', async () => {
    const { editing, sent } = queue();
    const { result } = await authoring(editing);
    act(() => result.current.arm('checkbox'));
    await act(() => result.current.click(0, '10/0', { x: 10, y: 10 }));
    expect(sent[0]).toMatchObject({ fieldKind: 'checkbox', name: null, rect: { width: 18, height: 18 } });
    act(() => result.current.arm('radio'));
    act(() => result.current.arm('radio'));
    expect(result.current.armed).toBeNull();
  });

  it('places nothing when the clicked page is no longer the one shown', async () => {
    const { editing, sent } = queue();
    const { result } = await authoring(editing);
    act(() => result.current.arm('text'));
    await act(() => result.current.click(0, '99/0', { x: 10, y: 10 }));
    expect(sent).toEqual([]);
    expect(result.current.armed).toEqual({ mode: 'place', kind: 'text' });
  });

  it("moves an armed field's top-left corner to the click on its own page only", async () => {
    const { editing, sent } = queue();
    const { result } = await authoring(editing);
    act(() => result.current.armMove(PLACED));
    expect(result.current.armed).toEqual({ mode: 'move', fieldId: 9, pageIndex: 1 });
    await act(() => result.current.click(0, '10/0', { x: 10, y: 10 }));
    expect(sent).toEqual([]);
    await act(() => result.current.click(1, '11/90', { x: 300, y: 200 }));
    expect(sent).toEqual([{ kind: 'moveFormField', fieldId: 9, rect: { left: 300, top: 200, width: 144, height: 36 } }]);
    expect(result.current.armed).toBeNull();
  });

  it('resizes keeping the top-left corner, renames (not to the name it has) and removes, each one step', async () => {
    const { editing, sent } = queue();
    const { result } = await authoring(editing);
    await act(async () => {
      await result.current.resize(PLACED, { width: 200, height: 50 });
      await result.current.rename(PLACED, ' Text_1 ');
      await result.current.rename(PLACED, 'Signatory');
      await result.current.remove(PLACED);
    });
    expect(sent).toEqual([
      { kind: 'resizeFormField', fieldId: 9, rect: { left: 72, top: 100, width: 200, height: 50 } },
      { kind: 'renameFormField', fieldId: 9, name: 'Signatory' },
      { kind: 'removeFormField', fieldId: 9 },
    ]);
  });

  it("keeps the core's refusal of a name next to the field, and of a placement under Add field", async () => {
    const { editing } = queue({ kind: 'UnsupportedOperation', message: 'invalid field value: "plan" is already used by another field' });
    const { result } = await authoring(editing);
    await act(() => result.current.rename(PLACED, 'plan').then(() => {}));
    expect(result.current.errors.get(9)).toBe('invalid field value: "plan" is already used by another field');
    act(() => result.current.arm('text'));
    await act(() => result.current.click(0, '10/0', { x: 1, y: 1 }));
    expect(result.current.placeError).toMatch(/already used/);
    expect(result.current.armed).toEqual({ mode: 'place', kind: 'text' });
  });

  it("is off with the core's reason when the document refuses authoring, asked up front or on an edit", async () => {
    const refused = await authoring(queue().editing, 'this document does not permit creating or modifying its form fields');
    expect(refused.result.current.allowed).toBe(false);
    act(() => refused.result.current.arm('text'));
    expect(refused.result.current.armed).toBeNull();

    const { editing } = queue({ kind: EDIT_NOT_PERMITTED, message: 'annotation editing is not permitted' });
    const { result } = await authoring(editing);
    await act(() => result.current.remove(PLACED).then(() => {}));
    expect(result.current.allowed).toBe(false);
    expect(result.current.refusal).toBe('annotation editing is not permitted');
  });
});
