// Presentational: the Images to PDF page body. A drop box with the picker
// (as the other tools' open action), the picked images in page order with a
// thumbnail, move and remove buttons each, the page options and Create PDF.
// Images dropped on the box are claimed here, so the page's own drop target
// (which opens PDFs) never sees them; while a PDF is being made, a drop is
// claimed and ignored.

import { useEffect, useRef, useState, type DragEvent } from 'react';
import type { ImageMargin, ImagePageSize } from '@vitela/core';
import { FilePicker, Icon, StatusLine } from '@vitela/viewer';
import { useAppT } from '../../i18n/catalog';
import type { PickedImage } from './imageList';

const ACCEPT = 'image/jpeg,image/png,.jpg,.jpeg,.png';

interface ImagesToPdfFormProps {
  readonly images: readonly PickedImage[];
  readonly pageSize: ImagePageSize;
  readonly margin: ImageMargin;
  readonly busy: boolean;
  readonly canCreate: boolean;
  readonly error: string | null;
  readonly onAdd: (files: readonly File[]) => void;
  readonly onMove: (index: number, delta: -1 | 1) => void;
  readonly onRemove: (index: number) => void;
  readonly onPageSize: (size: ImagePageSize) => void;
  readonly onMargin: (margin: ImageMargin) => void;
  readonly onCreate: () => void;
}

const carriesFiles = (event: DragEvent) => [...(event.dataTransfer?.types ?? [])].includes('Files');

export function ImagesToPdfForm({
  images,
  pageSize,
  margin,
  busy,
  canCreate,
  error,
  onAdd,
  onMove,
  onRemove,
  onPageSize,
  onMargin,
  onCreate,
}: ImagesToPdfFormProps) {
  const t = useAppT();
  const depth = useRef(0);
  const [dragging, setDragging] = useState(false);
  const fit = pageSize === 'fit';

  const enter = (event: DragEvent) => {
    if (!carriesFiles(event)) return;
    depth.current++;
    setDragging(true);
  };
  const leave = (event: DragEvent) => {
    if (!carriesFiles(event)) return;
    depth.current = Math.max(0, depth.current - 1);
    if (depth.current === 0) setDragging(false);
  };
  const over = (event: DragEvent) => {
    if (!carriesFiles(event)) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = busy ? 'none' : 'copy';
  };
  const drop = (event: DragEvent) => {
    if (!carriesFiles(event)) return;
    // Claimed: the page's PDF drop target leaves a prevented drop alone.
    event.preventDefault();
    depth.current = 0;
    setDragging(false);
    // The list stays as it is while a PDF is made of it, as the picker does.
    if (busy) return;
    const files = [...(event.dataTransfer?.files ?? [])];
    if (files.length > 0) onAdd(files);
  };

  return (
    <div className="images-to-pdf">
      <div
        className={dragging ? 'drop-zone drop-zone--active images-to-pdf__drop' : 'drop-zone images-to-pdf__drop'}
        onDragEnter={enter}
        onDragLeave={leave}
        onDragOver={over}
        onDrop={drop}
      >
        <span className="drop-zone__icon" aria-hidden="true">
          <Icon name="image" size={28} />
        </span>
        <p className="drop-zone__title">{t(dragging ? 'imagesToPdf.dropActive' : 'imagesToPdf.dropTitle')}</p>
        <p className="drop-zone__hint">{t('imagesToPdf.dropHint')}</p>
        <div className="drop-zone__action">
          <FilePicker label={t('imagesToPdf.choose')} accept={ACCEPT} onPickFiles={onAdd} disabled={busy} />
        </div>
      </div>

      {images.length > 0 && (
        <ol className="images-to-pdf__list" aria-label={t('imagesToPdf.list')}>
          {images.map((image, index) => (
            <li key={image.id} className="images-to-pdf__item">
              <Thumbnail file={image.file} />
              <span className="images-to-pdf__label">
                <span className="images-to-pdf__page">{t('imagesToPdf.page', { number: index + 1 })}</span>
                <span className="images-to-pdf__name">{image.file.name}</span>
              </span>
              <span className="images-to-pdf__actions">
                <button
                  type="button"
                  aria-label={t('imagesToPdf.moveUp', { name: image.file.name })}
                  title={t('imagesToPdf.moveUp', { name: image.file.name })}
                  disabled={busy || index === 0}
                  onClick={() => onMove(index, -1)}
                >
                  <Icon name="move-up" size={16} />
                </button>
                <button
                  type="button"
                  aria-label={t('imagesToPdf.moveDown', { name: image.file.name })}
                  title={t('imagesToPdf.moveDown', { name: image.file.name })}
                  disabled={busy || index === images.length - 1}
                  onClick={() => onMove(index, 1)}
                >
                  <Icon name="move-down" size={16} />
                </button>
                <button
                  type="button"
                  aria-label={t('imagesToPdf.remove', { name: image.file.name })}
                  title={t('imagesToPdf.remove', { name: image.file.name })}
                  disabled={busy}
                  onClick={() => onRemove(index)}
                >
                  <Icon name="delete" size={16} />
                </button>
              </span>
            </li>
          ))}
        </ol>
      )}

      <div className="images-to-pdf__options">
        <label className="images-to-pdf__option">
          {t('imagesToPdf.pageSize')}
          <select value={pageSize} disabled={busy} onChange={(event) => onPageSize(event.target.value as ImagePageSize)}>
            <option value="fit">{t('imagesToPdf.sizeFit')}</option>
            <option value="a4">{t('imagesToPdf.sizeA4')}</option>
            <option value="letter">{t('imagesToPdf.sizeLetter')}</option>
          </select>
        </label>
        <label className="images-to-pdf__option" title={fit ? t('imagesToPdf.marginFitHint') : undefined}>
          {t('imagesToPdf.margin')}
          <select value={fit ? 'none' : margin} disabled={busy || fit} onChange={(event) => onMargin(event.target.value as ImageMargin)}>
            <option value="none">{t('imagesToPdf.marginNone')}</option>
            <option value="small">{t('imagesToPdf.marginSmall')}</option>
          </select>
        </label>
        <button type="button" className="button--primary images-to-pdf__create" disabled={!canCreate} onClick={onCreate}>
          {t('imagesToPdf.create')}
        </button>
      </div>

      {busy && <StatusLine>{t('imagesToPdf.creating')}</StatusLine>}
      {error && (
        <p className="images-to-pdf__error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}

/** A small preview of one image, from its file; nothing where the browser cannot make one. */
function Thumbnail({ file }: { readonly file: File }) {
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    if (typeof URL.createObjectURL !== 'function') return;
    const made = URL.createObjectURL(file);
    setUrl(made);
    return () => URL.revokeObjectURL(made);
  }, [file]);
  return (
    <span className="images-to-pdf__thumb" aria-hidden="true">
      {url && <img src={url} alt="" />}
    </span>
  );
}
