import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EngineError, type DocumentInfo, type DocumentProperties, type RenderedPage } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { createRef, type ReactNode } from 'react';
import type { WritableFileHandle } from '../../platform/fileHandle';
import { checkFileStamp } from '../../platform/fileStamp';
import type { DeliverRequest, Delivery } from '../save/delivery';
import { LocaleProvider } from '../../i18n/LocaleContext';
import { DocumentWorkspace, type WorkspaceHandle } from './DocumentWorkspace';

const info: DocumentInfo = {
  pageCount: 2,
  pages: Array(2).fill({ widthPt: 612, heightPt: 792, rotationDegrees: 0 }),
  pageIds: [0, 1],
  textExtractionAllowed: true,
  documentAssemblyAllowed: true,
  blocks: [{ source: { kind: 'base' }, part: null, start: 0, count: 2 }],
  importRefusal: null,
  annotationEditingAllowed: true,
  formFillAllowed: true,
  printAllowed: true,
};
const page: RenderedPage = { width: 1, height: 1, rgba: new Uint8ClampedArray(4) };
const engine = fakeEngine({
  open: async () => ({ handle: 1, info }),
  renderPage: async () => page,
});

beforeEach(() => {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
    putImageData: () => {},
  } as unknown as CanvasRenderingContext2D);
  vi.stubGlobal('ImageData', class {});
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function openPdf(getByLabelText: (label: string) => HTMLElement) {
  const pdf = new File([new Uint8Array([37, 80, 68, 70])], 'two.pdf', { type: 'application/pdf' });
  fireEvent.change(getByLabelText('Open PDF'), { target: { files: [pdf] } });
}

type ByRole = (role: string, options: { name: string }) => HTMLElement;

/** Opens `tool` from the bar's Tools menu, once the document is open. */
async function chooseTool(getByRole: ByRole, tool: string) {
  fireEvent.click(await waitFor(() => getByRole('button', { name: 'Tools' })));
  fireEvent.click(getByRole('menuitem', { name: tool }));
}

describe('DocumentWorkspace', () => {
  it('opens a document in the viewer by default', async () => {
    const { getByLabelText, getByRole } = render(<DocumentWorkspace engine={engine} intro={(action) => action} />);
    openPdf(getByLabelText);
    await waitFor(() => expect(getByRole('button', { name: 'View' }).getAttribute('aria-pressed')).toBe('true'));
  });

  it('opens a document in the screen its tool asks for', async () => {
    const { getByLabelText, getByRole } = render(
      <DocumentWorkspace engine={engine} intro={(action) => action} initialScreen="organize" />,
    );
    openPdf(getByLabelText);
    await waitFor(() => expect(getByRole('button', { name: 'Organize' }).getAttribute('aria-pressed')).toBe('true'));
  });

  it('carries the .vitela root class its stylesheet is scoped to', () => {
    const { container } = render(<DocumentWorkspace engine={engine} intro={(action) => action} />);
    expect(container.firstElementChild?.classList.contains('vitela')).toBe(true);
  });

  describe('dropped files', () => {
    /** Drops a PDF on `target` (jsdom has no DragEvent/DataTransfer). */
    function dropOn(target: Node) {
      const pdf = new File([new Uint8Array([37, 80, 68, 70])], 'dropped.pdf', { type: 'application/pdf' });
      for (const type of ['dragenter', 'dragover', 'drop']) {
        const event = new Event(type, { bubbles: true, cancelable: true });
        Object.defineProperty(event, 'dataTransfer', { value: { types: ['Files'], files: [pdf], dropEffect: 'none' } });
        fireEvent(target, event);
      }
    }

    it('opens only the ones dropped on the editor by default', async () => {
      const outside = document.body.appendChild(document.createElement('div'));
      const { container, getByRole, queryByRole } = render(<DocumentWorkspace engine={engine} intro={(action) => action} />);
      dropOn(outside);
      expect(container.querySelector('.drop-hint')).toBeNull();
      // Long enough for an open to land (the fake engine answers at once).
      await act(async () => {
        await new Promise((resolve) => setTimeout(resolve, 20));
      });
      expect(queryByRole('button', { name: 'View' })).toBeNull();
      dropOn(container.firstElementChild!);
      await waitFor(() => expect(getByRole('button', { name: 'View' })).toBeTruthy());
      outside.remove();
    });

    it('opens the ones dropped anywhere on the window when asked to', async () => {
      const outside = document.body.appendChild(document.createElement('div'));
      const { getByRole } = render(<DocumentWorkspace engine={engine} intro={(action) => action} eventScope="window" />);
      dropOn(outside);
      await waitFor(() => expect(getByRole('button', { name: 'View' })).toBeTruthy());
      outside.remove();
    });
  });

  it('can leave the file picker out, before and after a document is open', async () => {
    const workspace = createRef<WorkspaceHandle>();
    const { queryByLabelText, findByText } = render(
      <DocumentWorkspace engine={engine} intro={(action) => action} filePicker={false} ref={workspace} />,
    );
    expect(queryByLabelText('Open PDF')).toBeNull();
    act(() => workspace.current!.open(new File([new Uint8Array([37])], 'two.pdf')));
    expect(await findByText('two.pdf — 2 pages')).toBeTruthy();
    expect(queryByLabelText('Open PDF')).toBeNull();
  });

  it('opens a source and saves through its handle, delivering where it is told', async () => {
    const saved = new Uint8Array([1, 2, 3]);
    const delivered: DeliverRequest[] = [];
    const delivery: Delivery = {
      prepare: async () => ({ kind: 'copy' }),
      deliver: async (request) => (delivered.push(request), { how: 'delivered', name: request.name }),
    };
    const workspace = createRef<WorkspaceHandle>();
    const { findByText } = render(
      <DocumentWorkspace
        engine={fakeEngine({ open: async () => ({ handle: 1, info }), renderPage: async () => page, saveToBytes: async () => saved })}
        intro={(action) => action}
        delivery={delivery}
        ref={workspace}
      />,
    );
    act(() => workspace.current!.open({ name: 'from-host.pdf', arrayBuffer: async () => new ArrayBuffer(4) }));
    expect(await findByText('from-host.pdf — 2 pages')).toBeTruthy();

    act(() => workspace.current!.save());
    expect(await findByText('Saved from-host.pdf.')).toBeTruthy();
    expect(delivered).toEqual([{ bytes: saved, name: 'from-host.pdf', destination: { kind: 'copy' } }]);
  });

  it('opens a source with the handle a host got for it, and saves over that file', async () => {
    const prepared: (WritableFileHandle | undefined)[] = [];
    const delivery: Delivery = {
      prepare: async (_intent, source) => (prepared.push(source.fileHandle), { kind: 'copy' }),
      deliver: async (request) => ({ how: 'delivered', name: request.name }),
    };
    const fileHandle: WritableFileHandle = {
      name: 'launched.pdf',
      createWritable: async () => ({ write: async () => {}, close: async () => {} }),
    };
    const workspace = createRef<WorkspaceHandle>();
    const { findByText } = render(
      <DocumentWorkspace
        engine={fakeEngine({ open: async () => ({ handle: 1, info }), renderPage: async () => page, saveToBytes: async () => new Uint8Array([1]) })}
        intro={(action) => action}
        delivery={delivery}
        ref={workspace}
      />,
    );
    act(() => workspace.current!.open(new File([new Uint8Array([37])], 'launched.pdf'), fileHandle));
    expect(await findByText('launched.pdf — 2 pages')).toBeTruthy();

    act(() => workspace.current!.save());
    await waitFor(() => expect(prepared).toEqual([fileHandle]));
  });

  it('passes on the stamp a host read its file with, so Save notices a change made since', async () => {
    const fileHandle: WritableFileHandle = {
      name: 'launched.pdf',
      createWritable: async () => ({ write: async () => {}, close: async () => {} }),
      getFile: async () => ({ lastModified: 2000, size: 9 }),
    };
    const workspace = createRef<WorkspaceHandle>();
    const { findByText } = render(
      <DocumentWorkspace
        engine={fakeEngine({ open: async () => ({ handle: 1, info }), renderPage: async () => page })}
        intro={(action) => action}
        ref={workspace}
      />,
    );
    act(() => workspace.current!.open(new File([new Uint8Array([37])], 'launched.pdf'), fileHandle, { lastModified: 1000, size: 1 }));
    expect(await findByText('launched.pdf — 2 pages')).toBeTruthy();
    expect(await checkFileStamp(fileHandle)).toBe('changed');
  });

  it('tells the host each document that opens, once, with its page count and the handle Save writes to', async () => {
    const fileHandle: WritableFileHandle = {
      name: 'launched.pdf',
      createWritable: async () => ({ write: async () => {}, close: async () => {} }),
    };
    const opened: unknown[] = [];
    const workspace = createRef<WorkspaceHandle>();
    const { getByLabelText, findByText, rerender } = render(
      <DocumentWorkspace engine={engine} intro={(action) => action} onOpened={(doc) => opened.push(doc)} ref={workspace} />,
    );
    act(() => workspace.current!.open(new File([new Uint8Array([37])], 'launched.pdf'), fileHandle));
    expect(await findByText('launched.pdf — 2 pages')).toBeTruthy();
    // The host hears of a document after it renders, so wait for the report.
    await waitFor(() => expect(opened).toEqual([{ name: 'launched.pdf', pageCount: 2, fileHandle }]));

    // A new callback is not a new document.
    rerender(<DocumentWorkspace engine={engine} intro={(action) => action} onOpened={(doc) => opened.push(doc)} ref={workspace} />);
    // A picked file without a handle opens without one.
    openPdf(getByLabelText);
    expect(await findByText('two.pdf — 2 pages')).toBeTruthy();
    await waitFor(() =>
      expect(opened).toEqual([
        { name: 'launched.pdf', pageCount: 2, fileHandle },
        { name: 'two.pdf', pageCount: 2, fileHandle: undefined },
      ]),
    );
  });

  it('offers Compress in the Tools menu in both screens, delivering the smaller copy where saves go', async () => {
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.setAttribute('open', '');
    };
    HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
      this.removeAttribute('open');
    };
    const delivered: DeliverRequest[] = [];
    const delivery: Delivery = {
      prepare: async () => ({ kind: 'copy' }),
      deliver: async (request) => (delivered.push(request), { how: 'delivered', name: request.name }),
    };
    const bytes = new Uint8Array([9]);
    const compressing = fakeEngine({
      open: async () => ({ handle: 1, info }),
      renderPage: async () => page,
      compressPresets: async () => ['lossless', 'balanced', 'small'],
      compressionRefusal: async () => null,
      compressionInvalidatesSignatures: async () => false,
      saveCompressedToBytes: async () => ({ bytes, beforeBytes: 4000, afterBytes: 1000, savedBytes: 3000, reduced: true, refusals: [] }),
    });
    const { getByLabelText, getByRole, findByRole, findByText } = render(
      <DocumentWorkspace engine={compressing} intro={(action) => action} initialScreen="organize" delivery={delivery} />,
    );
    openPdf(getByLabelText);
    await waitFor(() => expect(getByRole('button', { name: 'Organize' }).getAttribute('aria-pressed')).toBe('true'));

    await chooseTool(getByRole, 'Compress');
    const dialog = await findByRole('dialog', { name: 'Compress PDF' });
    fireEvent.click(dialog.querySelector('button[type="submit"]')!);
    expect(await findByText('4 kB uncompressed → 1 kB compressed (75% smaller). Saved two-compressed.pdf.')).toBeTruthy();
    expect(delivered).toEqual([{ bytes, name: 'two-compressed.pdf', destination: { kind: 'newFile' } }]);
  });

  it('offers Export images in the Tools menu, delivering each page where saves go', async () => {
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.setAttribute('open', '');
    };
    HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
      this.removeAttribute('open');
    };
    const delivered: DeliverRequest[] = [];
    const delivery: Delivery = {
      prepare: async () => ({ kind: 'copy' }),
      deliver: async (request) => (delivered.push(request), { how: 'delivered', name: request.name }),
    };
    const exporting = fakeEngine({
      open: async () => ({ handle: 1, info }),
      renderPage: async () => page,
      firstPageTooLargeToExport: async () => null,
      pageImageFileNames: async (_name, pages) => pages.map((index) => `two-${index + 1}.png`),
      imageExportFormats: async () => ['png', 'jpeg'],
      openImageExport: async () => ({ handle: 3, pageCount: 2 }),
      exportPageImage: async (_export, index) => new Uint8Array([index]),
      closeImageExport: async () => true,
    });
    const { getByLabelText, getByRole, findByRole, findByText } = render(
      <DocumentWorkspace engine={exporting} intro={(action) => action} initialScreen="organize" delivery={delivery} />,
    );
    openPdf(getByLabelText);
    await waitFor(() => expect(getByRole('button', { name: 'Organize' }).getAttribute('aria-pressed')).toBe('true'));

    await chooseTool(getByRole, 'Export images');
    const dialog = await findByRole('dialog', { name: 'Export pages as images' });
    fireEvent.click(dialog.querySelector('button[type="submit"]')!);
    expect(await findByText('Exported 2 pages as PNG.')).toBeTruthy();
    expect(delivered.map(({ name, type, destination }) => [name, type, destination.kind])).toEqual([
      ['two-1.png', 'image/png', 'newFile'],
      ['two-2.png', 'image/png', 'newFile'],
    ]);
  });

  it('offers Protect in the Tools menu, delivering the protected copy where saves go after the queued edits', async () => {
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.setAttribute('open', '');
    };
    HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
      this.removeAttribute('open');
    };
    const delivered: DeliverRequest[] = [];
    const delivery: Delivery = {
      prepare: async () => ({ kind: 'copy' }),
      deliver: async (request) => (delivered.push(request), { how: 'delivered', name: request.name }),
    };
    const bytes = new Uint8Array([7]);
    const protecting = fakeEngine({
      open: async () => ({ handle: 1, info }),
      renderPage: async () => page,
      protectionRefusal: async () => null,
      protectionInvalidatesSignatures: async () => false,
      protectToBytes: async () => bytes,
    });
    const { getByLabelText, getByRole, findByRole, findByText } = render(
      <DocumentWorkspace engine={protecting} intro={(action) => action} initialScreen="organize" delivery={delivery} />,
    );
    openPdf(getByLabelText);
    await waitFor(() => expect(getByRole('button', { name: 'Organize' }).getAttribute('aria-pressed')).toBe('true'));

    await chooseTool(getByRole, 'Protect');
    const dialog = await findByRole('dialog', { name: 'Protect with a password' });
    fireEvent.change(getByLabelText('Password to open the document'), { target: { value: 'o' } });
    fireEvent.change(getByLabelText('Permissions password'), { target: { value: 'p' } });
    fireEvent.click(dialog.querySelector('button[type="submit"]')!);
    expect(await findByText('Saved two-protected.pdf, protected with a password. The open document is not protected.')).toBeTruthy();
    expect(delivered).toEqual([{ bytes, name: 'two-protected.pdf', destination: { kind: 'newFile' } }]);
  });

  it('arms a certificate placement on the pages from the Tools menu, and Cancel lets it go', async () => {
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.setAttribute('open', '');
    };
    HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
      this.removeAttribute('open');
    };
    const closed: number[] = [];
    const signing = fakeEngine({
      open: async () => ({ handle: 1, info }),
      renderPage: async () => page,
      signingRefusal: async () => null,
      openSigningCertificate: async () => ({ id: 4, identities: [{ id: 'k', displayName: 'alias', signerName: 'Ana' }] }),
      closeSigningCertificate: async (id) => (closed.push(id), true),
    });
    const { getByLabelText, getByRole, findByRole, findByText, container } = render(
      <DocumentWorkspace engine={signing} intro={(action) => action} initialScreen="organize" />,
    );
    openPdf(getByLabelText);
    await waitFor(() => expect(getByRole('button', { name: 'Organize' }).getAttribute('aria-pressed')).toBe('true'));

    await chooseTool(getByRole, 'Sign with certificate…');
    const dialog = await findByRole('dialog', { name: 'Sign with a certificate' });
    const pfx = new File([new Uint8Array([48])], 'me.pfx');
    fireEvent.change(getByLabelText('Signing certificate (.pfx, .p12)'), { target: { files: [pfx] } });
    fireEvent.change(getByLabelText('Certificate password'), { target: { value: 'pw' } });
    fireEvent.click(dialog.querySelector('button[type="submit"]')!);

    expect(await findByText('Click a page to place the signature of Ana.')).toBeTruthy();
    // The placement is armed on the pages, so the viewer comes back.
    await waitFor(() => expect(getByRole('button', { name: 'View' }).getAttribute('aria-pressed')).toBe('true'));
    await waitFor(() => expect(container.querySelector('[data-certificate-armed]')).not.toBeNull());

    fireEvent.click(getByRole('button', { name: 'Cancel' }));
    expect(await findByText('Signing cancelled.')).toBeTruthy();
    expect(closed).toEqual([4]);
    expect(container.querySelector('[data-certificate-armed]')).toBeNull();
  });

  it('edits the document properties from the Tools menu as an undoable edit that Save writes', async () => {
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.setAttribute('open', '');
    };
    HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
      this.removeAttribute('open');
    };
    const none: DocumentProperties = { title: null, author: null, subject: null, keywords: null, creator: null, producer: null };
    let properties = none;
    const edited = { info, annotations: [], addedAnnotationId: null, formFields: [] };
    const describing = fakeEngine({
      open: async () => ({ handle: 1, info }),
      renderPage: async () => page,
      documentProperties: async () => properties,
      metadataRefusal: async () => null,
      applyEdit: async (_handle, edit) => {
        if (edit.kind === 'setDocumentProperties') properties = edit.properties;
        return { ...edited, canUndo: true, canRedo: false };
      },
      undo: async () => ((properties = none), { ...edited, canUndo: false, canRedo: true }),
    });
    const { getByLabelText, getByRole, findByRole, findByText } = render(
      <DocumentWorkspace engine={describing} intro={(action) => action} />,
    );
    openPdf(getByLabelText);
    await chooseTool(getByRole, 'Document properties');
    const dialog = await findByRole('dialog', { name: 'Document properties' });
    fireEvent.change(getByLabelText('Title'), { target: { value: 'Annual report' } });
    fireEvent.click(dialog.querySelector('button[type="submit"]')!);
    expect(await findByText('Document properties updated. Changes are pending save.')).toBeTruthy();
    expect(await findByText('Unsaved changes.')).toBeTruthy();
    expect(properties).toMatchObject({ title: 'Annual report' });

    // The change is in the viewer's history: Undo takes it back.
    const undo = getByRole('button', { name: 'Undo' }) as HTMLButtonElement;
    await waitFor(() => expect(undo.disabled).toBe(false));
    fireEvent.click(undo);
    await waitFor(() => expect(properties).toBe(none));
  });

  it('stamps a watermark from the Tools menu as an undoable edit, and gives the focus back to Tools', async () => {
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.setAttribute('open', '');
    };
    HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
      this.removeAttribute('open');
    };
    const applied: unknown[] = [];
    const edited = { info, annotations: [], addedAnnotationId: null, formFields: [] };
    const stamping = fakeEngine({
      open: async () => ({ handle: 1, info }),
      renderPage: async () => page,
      watermarkDefaults: async () => ({
        fontSize: 60,
        textOpacity: 0.3,
        textRotationDegrees: 45,
        textBehind: false,
        pictureScale: 0.5,
        pictureOpacity: 0.3,
        pictureRotationDegrees: 0,
        pictureBehind: true,
      }),
      watermarkRefusal: async () => null,
      applyEdit: async (_handle, edit) => (applied.push(edit), { ...edited, canUndo: true, canRedo: false }),
    });
    const { getByLabelText, getByRole, findByRole, findByText } = render(
      <DocumentWorkspace engine={stamping} intro={(action) => action} />,
    );
    openPdf(getByLabelText);
    await chooseTool(getByRole, 'Watermark');
    const dialog = await findByRole('dialog', { name: 'Add watermark' });
    fireEvent.click(dialog.querySelector('button[type="submit"]')!);
    expect(await findByText('Watermark added to 2 pages.')).toBeTruthy();
    expect(await findByText('Unsaved changes.')).toBeTruthy();
    expect(applied).toEqual([
      {
        kind: 'addWatermark',
        pages: [0, 1],
        mark: { kind: 'text', text: 'DRAFT', fontSize: 60 },
        opacity: 0.3,
        rotationDegrees: 45,
        behind: false,
      },
    ]);
    await waitFor(() => expect(getByRole('button', { name: 'Tools' })).toBe(document.activeElement));
    const undo = getByRole('button', { name: 'Undo' }) as HTMLButtonElement;
    await waitFor(() => expect(undo.disabled).toBe(false));
  });

  it("extracts Organize's selection and splits from Organize, each file delivered where saves go", async () => {
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.setAttribute('open', '');
    };
    HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
      this.removeAttribute('open');
    };
    const delivered: DeliverRequest[] = [];
    const delivery: Delivery = {
      prepare: async () => ({ kind: 'copy' }),
      deliver: async (request) => (delivered.push(request), { how: 'delivered', name: request.name }),
    };
    const extracted: number[][] = [];
    const extracting = fakeEngine({
      open: async () => ({ handle: 1, info }),
      renderPage: async () => page,
      extractionRefusal: async () => null,
      extractSourceIsSigned: async () => false,
      parsePageSelection: async (input) => (input === '1' ? [0] : [0, 1]),
      extractPages: async (_handle, pages) => (extracted.push([...pages]), new Uint8Array(pages)),
      planSplit: async () => [
        { first: 0, last: 0, fileName: 'two-part1.pdf' },
        { first: 1, last: 1, fileName: 'two-part2.pdf' },
      ],
    });
    const { getByLabelText, getByRole, findByRole, findByText } = render(
      <DocumentWorkspace engine={extracting} intro={(action) => action} initialScreen="organize" delivery={delivery} />,
    );
    openPdf(getByLabelText);
    await waitFor(() => expect(getByRole('button', { name: 'Organize' }).getAttribute('aria-pressed')).toBe('true'));

    // Organize's Extract opens the dialog on its selection (the first page, as opened).
    fireEvent.click(getByRole('button', { name: 'Extract' }));
    const extractDialog = await findByRole('dialog', { name: 'Extract pages' });
    expect((getByLabelText('Pages to extract') as HTMLInputElement).value).toBe('1');
    fireEvent.click(extractDialog.querySelector('button[type="submit"]')!);
    expect(await findByText('Saved two-extract.pdf: 1 page extracted to a new PDF.')).toBeTruthy();

    fireEvent.click(getByRole('button', { name: 'Split' }));
    const splitDialog = await findByRole('dialog', { name: 'Split PDF' });
    fireEvent.change(getByLabelText('Split after page'), { target: { value: '1' } });
    fireEvent.click(splitDialog.querySelector('button[type="submit"]')!);
    expect(await findByText('Split into 2 PDFs.')).toBeTruthy();
    expect(extracted).toEqual([[0], [0], [1]]);
    expect(delivered.map(({ name, destination }) => [name, destination.kind])).toEqual([
      ['two-extract.pdf', 'newFile'],
      ['two-part1.pdf', 'newFile'],
      ['two-part2.pdf', 'newFile'],
    ]);
  });

  it('saves only once a pending Organize edit has landed, and keeps Extract and Split off until then', async () => {
    let land: () => void = () => {};
    const steps: string[] = [];
    const three: DocumentInfo = { ...info, pageCount: 3, pageIds: [0, 2, 1], pages: Array(3).fill(info.pages[0]) };
    const organizing = fakeEngine({
      open: async () => ({ handle: 1, info }),
      renderPage: async () => page,
      applyEdit: async () => {
        await new Promise<void>((resolve) => (land = resolve));
        steps.push('edit');
        return { info: three, canUndo: true, canRedo: false, annotations: [], formFields: [], addedAnnotationId: null };
      },
      saveToBytes: async () => (steps.push('save'), new Uint8Array([1])),
    });
    const delivery: Delivery = {
      prepare: async () => ({ kind: 'copy' }),
      deliver: async (request) => ({ how: 'delivered', name: request.name }),
    };
    const { getByLabelText, getByRole, findByRole } = render(
      <DocumentWorkspace engine={organizing} intro={(action) => action} initialScreen="organize" delivery={delivery} />,
    );
    openPdf(getByLabelText);
    await waitFor(() => expect(getByRole('button', { name: 'Organize' }).getAttribute('aria-pressed')).toBe('true'));
    fireEvent.click(getByRole('button', { name: 'Add blank page' }));
    fireEvent.click(await findByRole('menuitem', { name: 'Portrait A4' }));
    await waitFor(() => expect(getByRole('button', { name: 'Split' }).getAttribute('aria-disabled')).toBe('true'));
    expect(getByRole('button', { name: 'Extract' }).getAttribute('aria-disabled')).toBe('true');

    fireEvent.click(getByRole('button', { name: 'Save' }));
    await act(async () => new Promise((resolve) => setTimeout(resolve, 20)));
    expect(steps).toEqual([]);
    await act(async () => land());
    await waitFor(() => expect(steps).toEqual(['edit', 'save']));
    await waitFor(() => expect(getByRole('button', { name: 'Split' }).getAttribute('aria-disabled')).toBe('false'));
  });

  it('offers the document tools in one Tools menu, placed in the bar before Save, with no button of their own', async () => {
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.setAttribute('open', '');
    };
    HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
      this.removeAttribute('open');
    };
    const { getByLabelText, getByRole, findByRole, queryByRole } = render(
      <DocumentWorkspace engine={engine} intro={(action) => action} initialScreen="organize" />,
    );
    openPdf(getByLabelText);
    const tools = await waitFor(() => getByRole('button', { name: 'Tools' }));
    // DOM order is the order on screen: the menu sits before Save, and the tools have no buttons of their own.
    const bar = tools.closest('.workspace__bar')!;
    const order = [...bar.querySelectorAll('button')].map((button) => button.getAttribute('aria-label') ?? button.textContent);
    expect(order.indexOf('Tools')).toBeGreaterThan(order.indexOf('Organize'));
    expect(order.indexOf('Tools')).toBeLessThan(order.indexOf('Save'));
    for (const tool of ['Compress', 'Export images', 'Print', 'Protect', 'Watermark', 'Properties', 'Document properties']) {
      expect(order).not.toContain(tool);
    }

    fireEvent.click(tools);
    const menu = getByRole('menu', { name: 'Tools' });
    expect([...menu.querySelectorAll('[role="menuitem"]')].map((item) => item.textContent)).toEqual([
      'Compress',
      'Export images',
      'Print',
      'Protect',
      'Watermark',
      'Document properties',
      'Draw signature',
      'Sign with certificate…',
    ]);
    fireEvent.click(getByRole('menuitem', { name: 'Export images' }));
    expect(queryByRole('menu')).toBeNull();
    expect(await findByRole('dialog', { name: 'Export pages as images' })).toBeTruthy();
    // Nothing in the viewer's View toolbar opens a tool any more.
    expect(queryByRole('button', { name: 'Properties' })).toBeNull();
  });

  it('turns the Edit content mode on and off from the Tools menu, from either screen', async () => {
    const reads: number[] = [];
    const content = fakeEngine({
      open: async () => ({ handle: 1, info }),
      renderPage: async () => page,
      contentEditingRefusal: async () => null,
      readPageContent: async (_document, pageIndex) => (reads.push(pageIndex), { runs: [], images: [], paths: [] }),
    });
    const { getByLabelText, getByRole, queryByRole } = render(
      <DocumentWorkspace engine={content} intro={(action) => action} initialScreen="organize" />,
    );
    openPdf(getByLabelText);
    const tools = await waitFor(() => getByRole('button', { name: 'Tools' }));
    fireEvent.click(tools);
    const item = await waitFor(() => {
      const found = getByRole('menuitemcheckbox', { name: 'Edit content' });
      expect(found.getAttribute('aria-disabled')).toBeNull();
      return found;
    });
    expect(item.getAttribute('aria-checked')).toBe('false');
    fireEvent.click(item);
    // On from Organize: the viewer comes back with the mode on.
    await waitFor(() => expect(getByRole('button', { name: 'View' }).getAttribute('aria-pressed')).toBe('true'));
    expect(getByRole('group', { name: 'Edit content' })).toBeTruthy();
    fireEvent.click(tools);
    expect(getByRole('menuitemcheckbox', { name: 'Edit content' }).getAttribute('aria-checked')).toBe('true');
    fireEvent.click(getByRole('menuitemcheckbox', { name: 'Edit content' }));
    expect(queryByRole('group', { name: 'Edit content' })).toBeNull();

    // Done turns it off and gives the focus back to Tools; Organize does too.
    fireEvent.click(tools);
    fireEvent.click(getByRole('menuitemcheckbox', { name: 'Edit content' }));
    fireEvent.click(getByRole('button', { name: 'Done' }));
    expect(queryByRole('group', { name: 'Edit content' })).toBeNull();
    expect(document.activeElement).toBe(tools);
    fireEvent.click(tools);
    fireEvent.click(getByRole('menuitemcheckbox', { name: 'Edit content' }));
    fireEvent.click(getByRole('button', { name: 'Organize' }));
    fireEvent.click(getByRole('button', { name: 'View' }));
    expect(queryByRole('group', { name: 'Edit content' })).toBeNull();
  });

  it('opens the signature pad from the Tools menu, from either screen, and gives the focus back to Tools', async () => {
    // The pad's canvas paints nothing here (the shared stub draws page bitmaps only).
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.setAttribute('open', '');
    };
    HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
      this.removeAttribute('open');
    };
    const { getByLabelText, getByRole, queryByRole } = render(
      <DocumentWorkspace engine={engine} intro={(action) => action} initialScreen="organize" />,
    );
    openPdf(getByLabelText);
    await chooseTool(getByRole, 'Draw signature');
    // From Organize: the viewer comes back with the pad over it.
    await waitFor(() => expect(getByRole('button', { name: 'View' }).getAttribute('aria-pressed')).toBe('true'));
    expect(getByRole('dialog', { name: 'Draw your signature' })).toBeTruthy();
    fireEvent.click(getByRole('button', { name: 'Cancel' }));
    expect(queryByRole('dialog', { name: 'Draw your signature' })).toBeNull();
    expect(document.activeElement).toBe(getByRole('button', { name: 'Tools' }));
    // Escape cancels it too.
    await chooseTool(getByRole, 'Draw signature');
    expect(getByRole('dialog', { name: 'Draw your signature' })).toBeTruthy();
    fireEvent(getByRole('dialog'), new Event('cancel', { cancelable: true }));
    expect(queryByRole('dialog', { name: 'Draw your signature' })).toBeNull();
  });

  it('keeps Draw signature off, described, on a document that forbids annotations', async () => {
    const locked = fakeEngine({
      open: async () => ({ handle: 1, info: { ...info, annotationEditingAllowed: false } }),
      renderPage: async () => page,
    });
    const { getByLabelText, getByRole, queryByRole } = render(<DocumentWorkspace engine={locked} intro={(action) => action} />);
    openPdf(getByLabelText);
    fireEvent.click(await waitFor(() => getByRole('button', { name: 'Tools' })));
    const item = getByRole('menuitem', { name: 'Draw signature' });
    expect(item.getAttribute('aria-disabled')).toBe('true');
    expect(document.getElementById(item.getAttribute('aria-describedby')!)?.textContent).toBe(
      'This PDF does not allow annotations.',
    );
    fireEvent.click(item);
    expect(queryByRole('dialog', { name: 'Draw your signature' })).toBeNull();
  });

  it("keeps Edit content off on a refused document, described by the core's sentence", async () => {
    const refused = fakeEngine({
      open: async () => ({ handle: 1, info }),
      renderPage: async () => page,
      contentEditingRefusal: async () => 'content editing is not permitted',
    });
    const { getByLabelText, getByRole, queryByRole } = render(<DocumentWorkspace engine={refused} intro={(action) => action} />);
    openPdf(getByLabelText);
    fireEvent.click(await waitFor(() => getByRole('button', { name: 'Tools' })));
    const item = await waitFor(() => {
      const found = getByRole('menuitemcheckbox', { name: 'Edit content' });
      expect(found.getAttribute('aria-describedby')).not.toBeNull();
      return found;
    });
    expect(item.getAttribute('aria-disabled')).toBe('true');
    expect(document.getElementById(item.getAttribute('aria-describedby')!)?.textContent).toBe('Content editing is not permitted.');
    fireEvent.click(item);
    expect(queryByRole('group', { name: 'Edit content' })).toBeNull();
  });

  it('keeps Print off on a document that withholds printing, described, and Ctrl/⌘+P prints nothing', async () => {
    const opened: number[] = [];
    const unprintable = fakeEngine({
      open: async () => ({ handle: 1, info: { ...info, printAllowed: false } }),
      renderPage: async () => page,
      openPrintSnapshot: async (handle) => (opened.push(handle), { handle: 40, pageCount: 2 }),
    });
    const printed = vi.spyOn(window, 'print').mockImplementation(() => {});
    const { getByLabelText, getByRole } = render(<DocumentWorkspace engine={unprintable} intro={(action) => action} />);
    openPdf(getByLabelText);
    fireEvent.click(await waitFor(() => getByRole('button', { name: 'Tools' })));
    const item = getByRole('menuitem', { name: 'Print' });
    expect(item.getAttribute('aria-disabled')).toBe('true');
    expect(document.getElementById(item.getAttribute('aria-describedby')!)?.textContent).toBe(
      'This document does not permit printing.',
    );
    fireEvent.click(item);

    // The key is the editor's: taken, so the browser does not print the restricted pages on screen either.
    const key = new KeyboardEvent('keydown', { key: 'p', ctrlKey: true, bubbles: true, cancelable: true });
    act(() => void getByRole('button', { name: 'Tools' }).dispatchEvent(key));
    expect(key.defaultPrevented).toBe(true);
    await act(async () => {});
    expect(opened).toEqual([]);
    expect(printed).not.toHaveBeenCalled();
  });

  it('tells the host whether the open document has unsaved edits, and a new document starts clean', async () => {
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.setAttribute('open', '');
    };
    HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
      this.removeAttribute('open');
    };
    const edited = { info, annotations: [], addedAnnotationId: null, formFields: [] };
    const editing = fakeEngine({
      open: async () => ({ handle: 1, info }),
      renderPage: async () => page,
      documentProperties: async () => ({
        title: null,
        author: null,
        subject: null,
        keywords: null,
        creator: null,
        producer: null,
      }),
      metadataRefusal: async () => null,
      applyEdit: async () => ({ ...edited, canUndo: true, canRedo: false }),
    });
    const dirty: boolean[] = [];
    let edits = 0;
    const { getByLabelText, getByRole, findByRole, findByText } = render(
      <DocumentWorkspace
        engine={editing}
        intro={(action) => action}
        onDirtyChange={(value) => dirty.push(value)}
        onEdit={() => edits++}
      />,
    );
    expect(dirty).toEqual([false]);
    openPdf(getByLabelText);
    await chooseTool(getByRole, 'Document properties');
    const dialog = await findByRole('dialog', { name: 'Document properties' });
    fireEvent.change(getByLabelText('Title'), { target: { value: 'Annual report' } });
    fireEvent.click(dialog.querySelector('button[type="submit"]')!);
    expect(await findByText('Unsaved changes.')).toBeTruthy();
    expect(dirty.at(-1)).toBe(true);
    expect(edits).toBe(1);

    // Opening another document drops the old one's edits: clean again.
    openPdf(getByLabelText);
    await waitFor(() => expect(dirty.at(-1)).toBe(false));
  });

  describe('crash recovery', () => {
    const saved = new Uint8Array([37, 80, 68, 70, 9]);
    const source = { name: 'report.pdf', arrayBuffer: async () => new ArrayBuffer(4) };
    function recovering(overrides: Parameters<typeof fakeEngine>[0] = {}) {
      const workspace = createRef<WorkspaceHandle>();
      const dirty: boolean[] = [];
      const view = render(
        <DocumentWorkspace
          engine={fakeEngine({
            open: async () => ({ handle: 1, info }),
            renderPage: async () => page,
            holdsEncryptedContent: async () => false,
            saveToBytes: async () => saved,
            ...overrides,
          })}
          intro={(action) => action}
          onDirtyChange={(value) => dirty.push(value)}
          ref={workspace}
        />,
      );
      return { workspace, dirty, ...view };
    }

    it('has nothing to keep without a document, or while the document has no unsaved edits', async () => {
      const { workspace, findByText } = recovering();
      expect(await workspace.current!.snapshot()).toEqual({ kind: 'clean' });
      act(() => workspace.current!.open(source));
      await findByText('report.pdf — 2 pages');
      expect(await workspace.current!.snapshot()).toEqual({ kind: 'clean' });
    });

    it('reopens a recovery copy with unsaved changes, and hands out what a save would write with what Save needs', async () => {
      const fileHandle: WritableFileHandle = {
        name: 'report.pdf',
        createWritable: async () => ({ write: async () => {}, close: async () => {} }),
        getFile: async () => ({ lastModified: 2000, size: 9 }),
      };
      const { workspace, dirty, findByText } = recovering();
      act(() =>
        workspace.current!.open(source, fileHandle, { lastModified: 1000, size: 4 }, { breaksSignatures: false }),
      );
      expect(await findByText('Unsaved changes.')).toBeTruthy();
      expect(dirty.at(-1)).toBe(true);
      expect(await workspace.current!.snapshot()).toEqual({
        kind: 'document',
        bytes: saved,
        name: 'report.pdf',
        pageCount: 2,
        fileHandle,
        opened: { lastModified: 1000, size: 4 },
        breaksSignatures: false,
      });
    });

    it('never hands out the bytes of a document that holds encrypted content', async () => {
      let saves = 0;
      const { workspace, findByText } = recovering({
        holdsEncryptedContent: async () => true,
        saveToBytes: async () => (saves++, saved),
      });
      act(() => workspace.current!.open(source, undefined, undefined, { breaksSignatures: false }));
      await findByText('Unsaved changes.');
      expect(await workspace.current!.snapshot()).toEqual({ kind: 'protected' });
      expect(saves).toBe(0);
    });

    it("keeps a signed document's copy with its signature broken, and says so", async () => {
      const asked: boolean[] = [];
      const { workspace, findByText } = recovering({
        saveToBytes: async (_handle, invalidate) => {
          asked.push(invalidate);
          if (!invalidate) throw new EngineError('SignaturesWouldBeInvalidated', 'signed');
          return saved;
        },
      });
      act(() => workspace.current!.open(source, undefined, undefined, { breaksSignatures: false }));
      await findByText('Unsaved changes.');
      expect(await workspace.current!.snapshot()).toMatchObject({ kind: 'document', breaksSignatures: true });
      expect(asked).toEqual([false, true]);
    });
  });

  it('tells the host which document is open, by id, and closes it when asked, back to the intro', async () => {
    const changes: (number | null)[] = [];
    const workspace = createRef<WorkspaceHandle>();
    const closes: number[] = [];
    const closing = fakeEngine({
      open: async () => ({ handle: 1, info }),
      renderPage: async () => page,
      close: async (handle) => void closes.push(handle),
    });
    const { getByLabelText, findByText, getByText } = render(
      <DocumentWorkspace
        engine={closing}
        intro={(action) => (
          <>
            <p>Intro</p>
            {action}
          </>
        )}
        onDocumentChange={(id) => changes.push(id)}
        ref={workspace}
      />,
    );
    expect(changes).toEqual([null]);
    openPdf(getByLabelText);
    await findByText('two.pdf — 2 pages');
    const first = changes.at(-1);
    expect(typeof first).toBe('number');

    openPdf(getByLabelText);
    await waitFor(() => expect(changes.at(-1)).not.toBe(first));
    expect(typeof changes.at(-1)).toBe('number');

    act(() => workspace.current!.close());
    await waitFor(() => expect(changes.at(-1)).toBeNull());
    expect(getByText('Intro')).toBeTruthy();
    // The engine lets go of the closed document.
    await waitFor(() => expect(closes.length).toBeGreaterThan(0));
  });

  it('never touches the page history: that is the host app’s', async () => {
    const push = vi.spyOn(window.history, 'pushState');
    const replace = vi.spyOn(window.history, 'replaceState');
    const workspace = createRef<WorkspaceHandle>();
    const { getByLabelText, findByText } = render(
      <DocumentWorkspace engine={engine} intro={(action) => action} ref={workspace} />,
    );
    openPdf(getByLabelText);
    await findByText('two.pdf — 2 pages');
    act(() => workspace.current!.close());

    expect(push).not.toHaveBeenCalled();
    expect(replace).not.toHaveBeenCalled();
  });

  describe('hosted beside other workspaces (document tabs)', () => {
    const pdfFile = (name = 'two.pdf') => new File([new Uint8Array([37, 80, 68, 70])], name, { type: 'application/pdf' });

    it('hands a picked PDF to the host instead of opening it, before and after a document is open', async () => {
      const requests: string[] = [];
      const workspace = createRef<WorkspaceHandle>();
      const opens = vi.fn(async () => ({ handle: 1, info }));
      const counting = fakeEngine({ open: opens, renderPage: async () => page });
      const { getByLabelText, findByText } = render(
        <DocumentWorkspace
          engine={counting}
          intro={(action) => action}
          onOpenRequest={(source) => requests.push(source.name)}
          ref={workspace}
        />,
      );
      openPdf(getByLabelText);
      expect(requests).toEqual(['two.pdf']);
      await act(async () => {});
      expect(opens).not.toHaveBeenCalled();
      // The host opens it here with `open`; a later pick is handed over again.
      act(() => workspace.current!.open(pdfFile()));
      await findByText('two.pdf — 2 pages');
      openPdf(getByLabelText);
      expect(requests).toEqual(['two.pdf', 'two.pdf']);
      expect(opens).toHaveBeenCalledTimes(1);
    });

    it('hands a dropped PDF to the host too', async () => {
      const requests: string[] = [];
      const { container } = render(
        <DocumentWorkspace
          engine={engine}
          intro={(action) => action}
          eventScope="window"
          onOpenRequest={(source) => requests.push(source.name)}
        />,
      );
      for (const type of ['dragenter', 'dragover', 'drop']) {
        const event = new Event(type, { bubbles: true, cancelable: true });
        Object.defineProperty(event, 'dataTransfer', { value: { types: ['Files'], files: [pdfFile('dropped.pdf')], dropEffect: 'none' } });
        fireEvent(container.firstElementChild!, event);
      }
      await waitFor(() => expect(requests).toEqual(['dropped.pdf']));
    });

    it('shows the Open PDF picker when the host asks (its "+" button)', () => {
      const workspace = createRef<WorkspaceHandle>();
      const { getByLabelText } = render(<DocumentWorkspace engine={engine} intro={(action) => action} ref={workspace} />);
      const click = vi.spyOn(getByLabelText('Open PDF') as HTMLInputElement, 'click');
      act(() => workspace.current!.pick());
      expect(click).toHaveBeenCalledTimes(1);
    });

    it('tells the host an open ended without a document: failed, with its reason, or its password cancelled', async () => {
      const abandoned: ({ name: string; message: string } | null)[] = [];
      const workspace = createRef<WorkspaceHandle>();
      const failing = fakeEngine({
        open: async (_bytes, password) => {
          if (password === undefined) throw new EngineError('PasswordRequired', 'encrypted');
          return { handle: 1, info };
        },
        renderPage: async () => page,
      });
      HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
        this.setAttribute('open', '');
      };
      HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
        this.removeAttribute('open');
      };
      const { findByRole, getByRole } = render(
        <DocumentWorkspace
          engine={failing}
          intro={(action) => action}
          onOpenAbandoned={(failure) => abandoned.push(failure)}
          ref={workspace}
        />,
      );
      act(() => workspace.current!.open(pdfFile('locked.pdf')));
      const dialog = await findByRole('dialog', { name: 'Password required' });
      fireEvent.click(getByRole('button', { name: 'Cancel' }));
      await waitFor(() => expect(abandoned).toEqual([null]));
      expect(dialog.isConnected).toBe(false);

      act(() => workspace.current!.open({ name: 'broken.pdf', arrayBuffer: () => Promise.reject(new Error('unreadable')) }));
      await waitFor(() => expect(abandoned).toEqual([null, { name: 'broken.pdf', message: 'unreadable' }]));
    });

    it('while inactive: hidden and inert, no picker, and neither keys nor drops are its own', async () => {
      const requests: string[] = [];
      const opened: number[] = [];
      const printing = fakeEngine({
        open: async () => ({ handle: 1, info }),
        renderPage: async () => page,
        openPrintSnapshot: async (handle) => (opened.push(handle), { handle: 40, pageCount: 2 }),
      });
      const workspace = createRef<WorkspaceHandle>();
      const props = {
        engine: printing,
        intro: (action: ReactNode) => action,
        eventScope: 'window' as const,
        onOpenRequest: (source: { name: string }) => void requests.push(source.name),
        ref: workspace,
      };
      const { container, findByText, queryByLabelText, rerender } = render(<DocumentWorkspace {...props} />);
      act(() => workspace.current!.open(pdfFile()));
      await findByText('two.pdf — 2 pages');
      rerender(<DocumentWorkspace {...props} active={false} />);
      const root = container.firstElementChild as HTMLElement;
      expect(root.classList.contains('workspace--inactive')).toBe(true);
      expect(root.hasAttribute('inert')).toBe(true);
      expect(queryByLabelText('Open PDF')).toBeNull();

      const key = new KeyboardEvent('keydown', { key: 'p', ctrlKey: true, bubbles: true, cancelable: true });
      act(() => void document.body.dispatchEvent(key));
      expect(key.defaultPrevented).toBe(false);
      for (const type of ['dragenter', 'dragover', 'drop']) {
        const event = new Event(type, { bubbles: true, cancelable: true });
        Object.defineProperty(event, 'dataTransfer', { value: { types: ['Files'], files: [pdfFile('dropped.pdf')], dropEffect: 'none' } });
        fireEvent(document.body, event);
      }
      await act(async () => {});
      expect(requests).toEqual([]);
      expect(opened).toEqual([]);

      // Active again: the document is as it was, and the picker is back.
      rerender(<DocumentWorkspace {...props} active />);
      expect(root.classList.contains('workspace--inactive')).toBe(false);
      expect(root.hasAttribute('inert')).toBe(false);
      expect(queryByLabelText('Open PDF')).toBeTruthy();
      expect(await findByText('two.pdf — 2 pages')).toBeTruthy();
    });
  });

  it('speaks Spanish inside a Spanish locale', async () => {
    const { getByLabelText, getByRole, findByText } = render(
      <LocaleProvider locale="es">
        <DocumentWorkspace engine={engine} intro={(action) => action} />
      </LocaleProvider>,
    );
    fireEvent.change(getByLabelText('Abrir PDF'), {
      target: { files: [new File([new Uint8Array([37, 80, 68, 70])], 'two.pdf', { type: 'application/pdf' })] },
    });
    expect(await findByText('two.pdf — 2 páginas')).toBeTruthy();
    expect(getByRole('button', { name: 'Ver' }).getAttribute('aria-pressed')).toBe('true');
    expect(getByRole('button', { name: 'Organizar' })).toBeTruthy();
    fireEvent.click(getByRole('button', { name: 'Herramientas' }));
    for (const tool of [
      'Comprimir',
      'Exportar imágenes',
      'Imprimir',
      'Proteger',
      'Marca de agua',
      'Propiedades del documento',
      'Dibujar firma',
    ]) {
      expect(getByRole('menuitem', { name: tool })).toBeTruthy();
    }
    expect(getByRole('menuitemcheckbox', { name: 'Editar contenido' })).toBeTruthy();
  });
});
