import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { IMAGES_TO_PDF_INPUT_LIMIT_BYTES } from '@vitela/core';
import type { ImagesToPdfOptions, ImagesToPdfResult } from '@vitela/core';
import { LocaleProvider, type PdfSource } from '@vitela/viewer';
import { ImagesToPdf, type ImagesToPdfEngine } from './ImagesToPdf';

afterEach(cleanup);

const PDF = new Uint8Array([37, 80, 68, 70, 45]);

const image = (name: string, byte: number, type = name.endsWith('.png') ? 'image/png' : 'image/jpeg') =>
  new File([new Uint8Array([byte])], name, { type });

function engineAnswering(answer: (images: readonly Uint8Array[]) => ImagesToPdfResult) {
  const calls: { images: number[]; options: ImagesToPdfOptions }[] = [];
  const engine: ImagesToPdfEngine = {
    imagesToPdf: async (images, options) => {
      calls.push({ images: images.map((bytes) => bytes[0]!), options });
      return answer(images);
    },
  };
  return { engine, calls };
}

function setUp({ ready = true, answer = (): ImagesToPdfResult => ({ kind: 'created', bytes: PDF }) } = {}) {
  const { engine, calls } = engineAnswering(answer);
  const created: PdfSource[] = [];
  render(<ImagesToPdf engine={engine} ready={ready} onCreated={(source) => created.push(source)} />);
  return { calls, created };
}

function pick(...files: File[]) {
  fireEvent.change(screen.getByLabelText('Choose images'), { target: { files } });
}

function listed(): string[] {
  return within(screen.getByRole('list', { name: 'Images, in page order' }))
    .getAllByRole('listitem')
    .map((item) => item.querySelector('.images-to-pdf__name')!.textContent!);
}

/** Drags `files` over the drop box and drops them. */
async function dropOn(...files: File[]) {
  const zone = document.querySelector('.images-to-pdf__drop')!;
  for (const type of ['dragenter', 'dragover', 'drop']) {
    const event = new Event(type, { bubbles: true, cancelable: true });
    Object.defineProperty(event, 'dataTransfer', { value: { types: ['Files'], files, dropEffect: 'none' } });
    await act(async () => {
      zone.dispatchEvent(event);
    });
  }
}

const create = () => screen.getByRole('button', { name: 'Create PDF' }) as HTMLButtonElement;

describe('ImagesToPdf', () => {
  it('offers nothing to create until an image is picked', () => {
    setUp();
    expect(create().disabled).toBe(true);
    expect(screen.queryByRole('list', { name: 'Images, in page order' })).toBeNull();
  });

  it('lists the picked images, which can be reordered and removed, and makes one PDF of them in that order', async () => {
    const { calls, created } = setUp();
    pick(image('a.png', 1), image('b.jpg', 2), image('c.png', 3));
    expect(listed()).toEqual(['a.png', 'b.jpg', 'c.png']);
    fireEvent.click(screen.getByRole('button', { name: 'Move b.jpg up' }));
    fireEvent.click(screen.getByRole('button', { name: 'Remove c.png' }));
    expect(listed()).toEqual(['b.jpg', 'a.png']);
    expect((screen.getByRole('button', { name: 'Move b.jpg up' }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole('button', { name: 'Move a.png down' }) as HTMLButtonElement).disabled).toBe(true);

    fireEvent.click(create());
    await waitFor(() => expect(created).toHaveLength(1));
    expect(calls).toEqual([{ images: [2, 1], options: { pageSize: 'fit', margin: 'none' } }]);
    expect(created[0]!.name).toBe('b.pdf');
    expect(new Uint8Array(await created[0]!.arrayBuffer())).toEqual(PDF);
  });

  it('adds a later pick after the images already listed', () => {
    setUp();
    pick(image('a.png', 1));
    pick(image('b.png', 2));
    expect(listed()).toEqual(['a.png', 'b.png']);
  });

  it('takes a margin only for A4 and Letter pages', async () => {
    const { calls } = setUp();
    pick(image('a.png', 1));
    const margin = screen.getByLabelText('Margin') as HTMLSelectElement;
    expect(margin.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText('Page size'), { target: { value: 'a4' } });
    expect(margin.disabled).toBe(false);
    fireEvent.change(margin, { target: { value: 'small' } });
    fireEvent.click(create());
    await waitFor(() => expect(calls).toHaveLength(1));
    expect(calls[0]!.options).toEqual({ pageSize: 'a4', margin: 'small' });
  });

  it('refuses a file that is not a JPEG or PNG when it is picked, naming it', () => {
    setUp();
    pick(image('a.png', 1), image('anim.gif', 2, 'image/gif'));
    expect(listed()).toEqual(['a.png']);
    expect(screen.getByRole('alert').textContent).toContain('anim.gif');
  });

  it('names the image the core could not read and makes no PDF', async () => {
    const { created } = setUp({ answer: () => ({ kind: 'unreadable', index: 1, reason: 'truncated' }) });
    pick(image('a.png', 1), image('broken.jpg', 2));
    fireEvent.click(create());
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('broken.jpg');
    expect(created).toEqual([]);
    expect(create().disabled).toBe(false);
  });

  it('says to try fewer images when the batch is past the core\'s memory budget', async () => {
    const { created } = setUp({ answer: () => ({ kind: 'tooLarge' }) });
    pick(image('a.png', 1), image('b.png', 2));
    fireEvent.click(create());
    expect((await screen.findByRole('alert')).textContent).toContain('fewer images');
    expect(created).toEqual([]);
    expect(listed()).toEqual(['a.png', 'b.png']);
  });

  it('names a picked file that can no longer be read', async () => {
    const { calls } = setUp();
    const gone = image('gone.png', 2);
    Object.defineProperty(gone, 'arrayBuffer', { value: () => Promise.reject(new DOMException('gone', 'NotFoundError')) });
    pick(image('a.png', 1), gone);
    fireEvent.click(create());
    expect((await screen.findByRole('alert')).textContent).toContain('gone.png');
    expect(calls).toEqual([]);
  });

  it('says why, not that the file is gone, when reading it fails otherwise', async () => {
    const { calls } = setUp();
    const huge = image('huge.png', 2);
    Object.defineProperty(huge, 'arrayBuffer', { value: () => Promise.reject(new RangeError('Array buffer allocation failed')) });
    pick(huge);
    fireEvent.click(create());
    const alert = (await screen.findByRole('alert')).textContent;
    expect(alert).toContain('Array buffer allocation failed');
    expect(alert).not.toContain('could not be read from your device');
    expect(calls).toEqual([]);
  });

  it('refuses images past the core\'s input limit without reading them', async () => {
    const { calls } = setUp();
    const half = image('a.png', 1);
    Object.defineProperty(half, 'size', { value: IMAGES_TO_PDF_INPUT_LIMIT_BYTES / 2 + 1 });
    let reads = 0;
    Object.defineProperty(half, 'arrayBuffer', { value: () => (reads++, Promise.resolve(new ArrayBuffer(1))) });
    pick(half, half);
    fireEvent.click(create());
    expect((await screen.findByRole('alert')).textContent).toContain('fewer images');
    expect([reads, calls.length]).toEqual([0, 0]);
  });

  it('ignores images dropped while a PDF is being created', async () => {
    render(<ImagesToPdf engine={{ imagesToPdf: () => new Promise(() => {}) }} ready onCreated={() => {}} />);
    pick(image('a.png', 1));
    fireEvent.click(create());
    await screen.findByText('Creating the PDF…');
    await dropOn(image('late.png', 2));
    expect(listed()).toEqual(['a.png']);
  });

  it('says why when the engine fails', async () => {
    const { engine } = engineAnswering(() => {
      throw new Error('out of memory');
    });
    render(<ImagesToPdf engine={engine} ready onCreated={() => {}} />);
    pick(image('a.png', 1));
    fireEvent.click(create());
    expect((await screen.findByRole('alert')).textContent).toContain('out of memory');
  });

  it('waits for the engine before it creates', () => {
    setUp({ ready: false });
    pick(image('a.png', 1));
    expect(create().disabled).toBe(true);
  });

  it('takes images dropped on it', async () => {
    setUp();
    await dropOn(image('dropped.png', 1));
    expect(listed()).toEqual(['dropped.png']);
  });

  it('speaks Spanish', () => {
    const { engine } = engineAnswering(() => ({ kind: 'created', bytes: PDF }));
    render(
      <LocaleProvider locale="es">
        <ImagesToPdf engine={engine} ready onCreated={vi.fn()} />
      </LocaleProvider>,
    );
    expect(screen.getByLabelText('Elegir imágenes')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Crear PDF' })).toBeTruthy();
  });
});
