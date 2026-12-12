// Container: the Images to PDF tool's page body, in place of the open action
// other tools have (ToolPage). It keeps the picked images in page order and
// the page options, asks the core for the PDF (`Engine.imagesToPdf`) and
// hands it to the app, which opens it in a tab with nothing saved yet.
//
// The images are read from their files only when Create PDF is pressed, and
// transferred to the worker: the list keeps the files, so a refused attempt
// can be fixed and tried again. An image the core cannot read, or a file
// that cannot be read any more, names its file, and no PDF is made; a batch
// past the core's memory budget asks for fewer images.

import { useCallback, useState } from 'react';
import { errorMessage, IMAGES_TO_PDF_INPUT_LIMIT_BYTES, type Engine, type ImageMargin, type ImagePageSize } from '@vitela/core';
import type { PdfSource } from '@vitela/viewer';
import { useAppT } from '../../i18n/catalog';
import { addImages, moveImage, pdfNameFor, removeImage, type PickedImage } from './imageList';
import { ImagesToPdfForm } from './ImagesToPdfForm';

export type ImagesToPdfEngine = Pick<Engine, 'imagesToPdf'>;

interface ImagesToPdfProps {
  readonly engine: ImagesToPdfEngine;
  /** Whether the engine has loaded: until then nothing can be created. */
  readonly ready: boolean;
  /** The new PDF, to open. */
  readonly onCreated: (source: PdfSource) => void;
}

export function ImagesToPdf({ engine, ready, onCreated }: ImagesToPdfProps) {
  const t = useAppT();
  const [images, setImages] = useState<readonly PickedImage[]>([]);
  const [pageSize, setPageSize] = useState<ImagePageSize>('fit');
  const [margin, setMargin] = useState<ImageMargin>('none');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const add = useCallback(
    (files: readonly File[]) => {
      const { list, rejected } = addImages(images, files);
      setError(rejected.length > 0 ? t('imagesToPdf.unsupported', { names: rejected.map((file) => file.name).join(', ') }) : null);
      setImages(list);
    },
    [images, t],
  );
  const move = useCallback((index: number, delta: -1 | 1) => setImages((list) => moveImage(list, index, delta)), []);
  const remove = useCallback((index: number) => {
    setImages((list) => removeImage(list, index));
    setError(null);
  }, []);

  const create = async () => {
    const picked = images;
    setBusy(true);
    setError(null);
    try {
      // Past the core's limit nothing is read: a batch that size could run
      // the page, or the engine every tab shares, out of memory.
      if (picked.reduce((sum, { file }) => sum + file.size, 0) > IMAGES_TO_PDF_INPUT_LIMIT_BYTES) {
        setError(t('imagesToPdf.tooLarge'));
        return;
      }
      // A fresh buffer per image: the engine takes them by transfer. A file
      // gone since it was picked (moved, deleted) is named; any other read
      // failure is reported as it is.
      const bytes: Uint8Array[] = [];
      for (const { file } of picked) {
        try {
          bytes.push(new Uint8Array(await file.arrayBuffer()));
        } catch (failure) {
          if (!(failure instanceof DOMException && ['NotFoundError', 'NotReadableError'].includes(failure.name))) throw failure;
          setError(t('imagesToPdf.notFound', { name: file.name }));
          return;
        }
      }
      const outcome = await engine.imagesToPdf(bytes, { pageSize, margin: pageSize === 'fit' ? 'none' : margin });
      if (outcome.kind === 'unreadable') {
        setError(t('imagesToPdf.unreadable', { name: picked[outcome.index]?.file.name ?? '' }));
        return;
      }
      if (outcome.kind === 'tooLarge') {
        setError(t('imagesToPdf.tooLarge'));
        return;
      }
      const pdf = outcome.bytes;
      // A fresh copy per read: opening takes the bytes by transfer (and a password retry would read again).
      onCreated({ name: pdfNameFor(picked), arrayBuffer: async () => pdf.slice().buffer as ArrayBuffer });
    } catch (failure) {
      setError(t('imagesToPdf.failed', { reason: errorMessage(failure) }));
    } finally {
      setBusy(false);
    }
  };

  return (
    <ImagesToPdfForm
      images={images}
      pageSize={pageSize}
      margin={margin}
      busy={busy}
      canCreate={ready && !busy && images.length > 0}
      error={error}
      onAdd={add}
      onMove={move}
      onRemove={remove}
      onPageSize={setPageSize}
      onMargin={setMargin}
      onCreate={() => void create()}
    />
  );
}
