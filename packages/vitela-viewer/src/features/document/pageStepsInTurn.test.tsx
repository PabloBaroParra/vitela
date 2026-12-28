// A page step still running in one screen of the workspace while the user goes
// on in another: whatever is asked there is for the page that was pressed,
// wherever the steps before it leave it. A small in-memory page list stands in
// for the core; each step is applied as it is sent, and answered only once the
// test lets it, as a busy worker would.

import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DocumentInfo, Edit, EditedDocument, PageEdit, SignaturePlacement } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import type { Delivery } from '../save/delivery';
import { DocumentWorkspace } from './DocumentWorkspace';

const LETTER = { widthPt: 612, heightPt: 792, rotationDegrees: 0 };
const infoOf = (ids: readonly number[]): DocumentInfo => ({
  pageCount: ids.length,
  pages: ids.map(() => LETTER),
  pageIds: ids,
  textExtractionAllowed: true,
  documentAssemblyAllowed: true,
  blocks: [{ source: { kind: 'base' }, part: null, start: 0, count: ids.length }],
  importRefusal: null,
  annotationEditingAllowed: true,
  formFillAllowed: true,
  printAllowed: true,
});

beforeEach(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.removeAttribute('open');
  };
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(1000);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(2500);
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ putImageData: () => {} } as unknown as CanvasRenderingContext2D);
  vi.stubGlobal('ImageData', class {});
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

async function open() {
  let list = [10, 11, 12, 13];
  let next = 50;
  let handle = 0;
  const past: number[][] = [];
  const undone: number[][] = [];
  /** What was done, in the ids of the pages it was done to. */
  const log: string[] = [];
  const signed: SignaturePlacement[] = [];
  const waiting: (() => void)[] = [];
  /** Set, the core refuses the steps on this page once their turn comes. */
  const refusing: { page: number | null } = { page: null };
  const answer = async (): Promise<EditedDocument> => {
    const edited = { info: infoOf(list), canUndo: past.length > 0, canRedo: undone.length > 0, annotations: [], addedAnnotationId: null, formFields: [] };
    await new Promise<void>((resolve) => waiting.push(resolve));
    return edited;
  };
  const become = (pages: number[]) => {
    past.push(list);
    undone.length = 0;
    list = pages;
  };
  const engine = fakeEngine({
    open: async () => ({ handle: ++handle, info: infoOf(list) }),
    renderPage: async () => ({ width: 1, height: 1, rgba: new Uint8ClampedArray(4) }),
    extractionRefusal: async () => null,
    extractSourceIsSigned: async () => false,
    signingRefusal: async () => null,
    openSigningCertificate: async () => ({ id: 4, identities: [{ id: 'k', displayName: 'alias', signerName: 'Ana' }] }),
    closeSigningCertificate: async () => true,
    signToBytes: async (_handle, _certificate, _identity, placement) => {
      log.push(`sign ${list[placement.pageIndex]}`);
      signed.push(placement);
      return new Uint8Array([37]);
    },
    applyEdit: async (_handle, any: Edit) => {
      const edit = any as PageEdit;
      if (edit.kind === 'insertBlank') {
        log.push(`blank after ${list[edit.at - 1]}`);
        become([...list.slice(0, edit.at), next++, ...list.slice(edit.at)]);
        return answer();
      }
      const taken = list.slice(edit.from, edit.from + edit.count);
      if (taken.includes(refusing.page!)) {
        await new Promise<void>((resolve) => waiting.push(resolve));
        throw new Error('the core cannot');
      }
      const rest = list.filter((id) => !taken.includes(id));
      if (edit.kind === 'remove') become(rest);
      else if (edit.kind === 'move') become([...rest.slice(0, edit.to), ...taken, ...rest.slice(edit.to)]);
      else become([...list]);
      log.push(`${edit.kind} ${taken.join('+')}`);
      return answer();
    },
    duplicatePages: async (_handle, from, count) => {
      log.push(`duplicate ${list.slice(from, from + count).join('+')}`);
      become([...list.slice(0, from + count), next++, ...list.slice(from + count)]);
      return { ...(await answer()), notes: [] };
    },
    undo: async () => {
      log.push('undo');
      undone.push(list);
      list = past.pop()!;
      return answer();
    },
    redo: async () => {
      log.push('redo');
      past.push(list);
      list = undone.pop()!;
      return answer();
    },
  });
  const delivery: Delivery = { prepare: async () => ({ kind: 'copy' }), deliver: async ({ name }) => ({ how: 'delivered', name }) };
  const view = render(<DocumentWorkspace engine={engine} intro={(action) => action} delivery={delivery} />);
  const pick = (name: string) =>
    act(async () => void fireEvent.change(view.getByLabelText('Open PDF'), { target: { files: [new File([new Uint8Array([37])], name, { type: 'application/pdf' })] } }));
  const press = (element: Element) => act(async () => void fireEvent.click(element));
  const button = (name: string) => screen.getByRole('button', { name });
  const mode = (name: string) => press(within(screen.getByRole('group', { name: 'Modes' })).getByRole('button', { name }));
  /** Chooses `name` in the menu of the page at `number`, from the editor. */
  const pageStep = async (number: number, name: string) => {
    const layer = view.container.querySelector(`.page-slot[data-page="${number}"] .text-layer`)!;
    fireEvent.pointerDown(layer, { button: 2, pointerId: 1, isPrimary: true, clientX: 400, clientY: 500 });
    fireEvent.contextMenu(layer, { button: 2, clientX: 400, clientY: 500 });
    await press(screen.getByRole('menuitem', { name }));
  };
  /** An undo or a redo by its keys, on the screen shown. */
  const key = (name: 'undo' | 'redo') => {
    const target = view.container.querySelector('.page-card') ?? view.container.querySelector('.page-slot')!;
    return act(async () => void fireEvent.keyDown(target, { key: 'z', ctrlKey: true, shiftKey: name === 'redo' }));
  };
  const card = (id: number) => view.container.querySelector<HTMLElement>(`.page-card[data-page-id="${id}"]`)!;
  const selected = () => [...view.container.querySelectorAll<HTMLElement>('.page-card[aria-selected="true"]')].map(({ dataset }) => Number(dataset.pageId));
  /** Lets every step asked for so far end, one by one. */
  const land = async () => {
    for (let quiet = 0; quiet < 3; ) {
      const go = waiting.shift();
      quiet = go ? 0 : quiet + 1;
      await act(async () => {
        go?.();
        await new Promise((done) => setTimeout(done, 0));
      });
    }
  };
  await pick('a.pdf');
  await waitFor(() => expect(view.container.querySelector('.page-slot')).not.toBeNull());
  return { ...view, log, refusing, signed, pick, press, button, mode, pageStep, key, card, selected, land, order: () => list };
}

describe('a page step still running', () => {
  it.each([
    ['Delete', 'remove 12', 13],
    ['Rotate right', 'rotate 12', 12],
    ['Move later', 'move 12', 12],
    ['Duplicate', 'duplicate 12', 50],
  ])('Organize’s %s is for the page of its card, and what it leaves selected is right', async (name, done, left) => {
    const view = await open();
    await view.pageStep(1, 'Delete page');
    await view.mode('Organize');
    await view.press(view.card(12));
    await view.press(view.button(name));
    await view.land();
    expect(view.log).toEqual(['remove 10', done]);
    expect(view.selected()).toEqual([left]);
    if (name === 'Move later') expect(view.order()).toEqual([11, 13, 12]);
  });

  it('Organize’s blank page goes in after the page selected', async () => {
    const view = await open();
    await view.pageStep(1, 'Delete page');
    await view.mode('Organize');
    await view.press(view.card(12));
    await view.press(view.button('Add blank page'));
    await view.press(screen.getByRole('menuitem', { name: 'Portrait A4' }));
    await view.land();
    expect(view.log).toEqual(['remove 10', 'blank after 12']);
    expect(view.selected()).toEqual([50]);
  });

  it('Organize’s Extract asks for the page selected, once it is known where it is', async () => {
    const view = await open();
    await view.pageStep(1, 'Delete page');
    await view.mode('Organize');
    await view.press(view.card(12));
    await view.press(view.button('Extract'));
    await view.land();
    expect(screen.getByLabelText<HTMLInputElement>('Pages to extract').value).toBe('2');
  });

  it('the pages selected in Organize stay selected as the step lands', async () => {
    const view = await open();
    await view.pageStep(1, 'Delete page');
    await view.mode('Organize');
    await view.press(view.card(12));
    await view.land();
    expect(view.selected()).toEqual([12]);
  });

  it('a page selected in Organize that the step takes away is said to be gone, and no other is touched', async () => {
    const view = await open();
    await view.pageStep(1, 'Delete page');
    await view.mode('Organize');
    await view.press(view.card(10));
    await view.press(view.button('Rotate right'));
    await view.land();
    expect(view.log).toEqual(['remove 10']);
    expect(screen.getByText(/^Could not change the pages: .*no longer/)).toBeTruthy();
  });

  it('an undo asked for in the viewer moves pages too', async () => {
    const view = await open();
    await view.pageStep(1, 'Delete page');
    await view.land();
    await view.press(view.button('Undo'));
    await view.mode('Organize');
    await view.press(view.card(12));
    await view.press(view.button('Rotate right'));
    await view.land();
    expect(view.log).toEqual(['remove 10', 'undo', 'rotate 12']);
  });

  it('back in the viewer before it lands, the next step still finds its page', async () => {
    const view = await open();
    await view.pageStep(1, 'Delete page');
    await view.mode('Organize');
    await view.mode('Annotate');
    await view.pageStep(3, 'Rotate page right');
    await view.land();
    expect(view.log).toEqual(['remove 10', 'rotate 12']);
  });

  it('one of Organize’s own holds the viewer’s next', async () => {
    const view = await open();
    await view.mode('Organize');
    await view.press(view.card(10));
    await view.press(view.button('Delete'));
    await view.mode('Annotate');
    await view.pageStep(3, 'Rotate page right');
    await view.land();
    expect(view.log).toEqual(['remove 10', 'rotate 12']);
  });

  it('a refusal waited for in Organize is said once, in its own words', async () => {
    const view = await open();
    await view.pageStep(1, 'Delete page');
    await view.pageStep(1, 'Rotate page right');
    await view.mode('Organize');
    await view.land();
    expect(screen.getByText('Could not change the pages: That page is no longer in the document.')).toBeTruthy();
  });

  it.each([
    ['the viewer', 'Organize'],
    ['Organize', 'the viewer'],
  ])('an undo pressed for a step of %s that is then refused takes nothing back in %s', async (from) => {
    const view = await open();
    await view.pageStep(1, 'Rotate page right');
    await view.land();
    view.refusing.page = 11;
    if (from === 'the viewer') {
      await view.pageStep(2, 'Rotate page right');
      await view.mode('Organize');
    } else {
      await view.mode('Organize');
      await view.press(view.card(11));
      await view.press(view.button('Rotate right'));
      await view.mode('Annotate');
    }
    await view.press(view.button('Undo'));
    await view.land();
    expect(view.log).toEqual(['rotate 10']);
    expect(screen.getByText(/the core cannot/)).toBeTruthy();
    // Pressed once that is known, it is for the step before.
    await view.press(view.button('Undo'));
    await view.land();
    expect(view.log).toEqual(['rotate 10', 'undo']);
  });

  it.each([
    ['the viewer', 'Organize'],
    ['Organize', 'the viewer'],
  ])('an undo still running in %s is there for the redo, or the undo, pressed next in %s', async (from) => {
    const view = await open();
    const [first, next] = from === 'Organize' ? ['Organize', 'Annotate'] : ['Annotate', 'Organize'];
    const pressed = async (one: 'undo' | 'redo', two: 'undo' | 'redo') => {
      view.log.length = 0;
      await view.mode(first!);
      await view.key(one);
      await view.mode(next!);
      await view.key(two);
      await view.land();
      return view.log;
    };
    await view.pageStep(1, 'Rotate page right');
    await view.land();
    // The only step there is: its undo leaves nothing to undo, and that to redo.
    expect(await pressed('undo', 'undo')).toEqual(['undo']);
    expect(await pressed('redo', 'undo')).toEqual(['redo', 'undo']);
    expect(await pressed('redo', 'redo')).toEqual(['redo']);
    expect(await pressed('undo', 'redo')).toEqual(['undo', 'redo']);
  });

  it('a redo pressed in Organize behind a step that goes in does nothing', async () => {
    const view = await open();
    await view.pageStep(1, 'Rotate page right');
    await view.land();
    await view.key('undo');
    await view.land();
    await view.pageStep(2, 'Rotate page right');
    await view.mode('Organize');
    await view.key('redo');
    await view.land();
    expect(view.log).toEqual(['rotate 10', 'undo', 'rotate 11']);
  });

  it('a refused Extract is said until the next one', async () => {
    const view = await open();
    await view.pageStep(1, 'Delete page');
    await view.mode('Organize');
    await view.press(view.card(10));
    await view.press(view.button('Extract'));
    await view.land();
    expect(screen.getByText(/^Could not extract the pages/)).toBeTruthy();
    await view.press(view.button('Extract'));
    await view.land();
    expect(screen.getByRole('dialog', { name: 'Extract pages' })).toBeTruthy();
    expect(screen.queryByText(/^Could not extract the pages/)).toBeNull();
  });

  it('a certificate signs the page clicked, and none when that one went', async () => {
    for (const [number, done] of [[2, 'sign 11'], [1, null]] as const) {
      const view = await open();
      await view.mode('Sign');
      await view.press(view.button('Sign with certificate…'));
      const dialog = await screen.findByRole('dialog', { name: 'Sign with a certificate' });
      fireEvent.change(view.getByLabelText('Signing certificate (.pfx, .p12)'), { target: { files: [new File([new Uint8Array([48])], 'me.pfx')] } });
      fireEvent.change(view.getByLabelText('Certificate password'), { target: { value: 'pw' } });
      await view.press(dialog.querySelector('button[type="submit"]')!);
      await screen.findByText('Click a page to place the signature of Ana.');

      await view.pageStep(1, 'Delete page');
      const layer = view.container.querySelector(`.page-slot[data-page="${number}"] .field-placement-layer`)!;
      const at = { pointerId: 1, button: 0, isPrimary: true, clientX: 150, clientY: 120 };
      await act(async () => {
        fireEvent.pointerDown(layer, at);
        fireEvent.pointerUp(layer, at);
      });
      await view.land();
      expect(view.log).toEqual(done ? ['remove 10', done] : ['remove 10']);
      if (!done) expect(screen.getByText(/^Could not sign a\.pdf: The page changed/)).toBeTruthy();
      view.unmount();
    }
  });

  it('Extract still waiting when another PDF opens is let go', async () => {
    const view = await open();
    await view.pageStep(1, 'Rotate page right');
    await view.pageStep(2, 'Extract page…');
    await view.pick('b.pdf');
    await screen.findByText('b.pdf — 4 pages');
    await view.land();
    expect(screen.queryByRole('dialog')).toBeNull();
    await view.mode('Organize');
    expect(view.button('Extract').getAttribute('aria-disabled')).toBe('false');
  });
});
