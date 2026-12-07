// Export pages as images: which pages, PNG or JPEG, and at what resolution
// — the native dialogs' three questions. It stays open on a refused choice
// and says why; a document that withholds extraction says so and offers
// only Cancel. Presentational: the draft and the answers are the caller's.

import { useId, useRef } from 'react';
import type { ImageExportFormat } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { ModalShell } from '../annotations/ModalShell';
import { MAX_EXPORT_DPI, MIN_EXPORT_DPI, formatLabel, type ExportDraft, type ExportPages } from './exportText';

const PAGES = [
  { value: 'all', label: 'exportImages.allPages' },
  { value: 'current', label: 'exportImages.currentPage' },
  { value: 'custom', label: 'exportImages.customRange' },
] as const satisfies readonly { readonly value: ExportPages; readonly label: string }[];

interface ExportImagesDialogProps {
  readonly draft: ExportDraft;
  /** The formats the core offers, in its order. */
  readonly formats: readonly ImageExportFormat[];
  readonly allowed: boolean;
  /** Why the last Export was refused, or why none is possible; `null` when nothing was. */
  readonly message: string | null;
  readonly checking: boolean;
  readonly onChange: (draft: ExportDraft) => void;
  readonly onExport: () => void;
  readonly onCancel: () => void;
}

export function ExportImagesDialog({ draft, formats, allowed, message, checking, onChange, onExport, onCancel }: ExportImagesDialogProps) {
  const t = useT();
  const chosen = useRef<HTMLInputElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const pagesName = useId();
  const formatName = useId();
  const dpiId = useId();
  const disabled = !allowed;

  return (
    <ModalShell
      title={t('exportImages.dialogTitle')}
      className="export-dialog"
      busy={checking}
      field={allowed ? chosen : cancel}
      onCancel={onCancel}
    >
      {(heading) => (
        <form
          onSubmit={(event) => {
            event.preventDefault();
            if (allowed && !checking) onExport();
          }}
        >
          {heading}
          {message !== null && (
            <p className="export-dialog__refusal" role="alert">
              {message}
            </p>
          )}
          <fieldset className="export-dialog__group">
            <legend className="export-dialog__legend">{t('exportImages.pages')}</legend>
            {PAGES.map(({ value, label }) => (
              <label key={value} className="export-dialog__choice">
                <input
                  ref={value === draft.pages ? chosen : undefined}
                  type="radio"
                  name={pagesName}
                  value={value}
                  checked={draft.pages === value}
                  disabled={disabled}
                  onChange={() => onChange({ ...draft, pages: value })}
                />
                {t(label)}
              </label>
            ))}
            <input
              type="text"
              className="export-dialog__range"
              aria-label={t('exportImages.pageRange')}
              placeholder={t('exportImages.rangePlaceholder')}
              value={draft.customRange}
              disabled={disabled}
              // Typing a range means a range: no need to pick the choice first.
              onChange={(event) => onChange({ ...draft, pages: 'custom', customRange: event.target.value })}
            />
          </fieldset>
          <fieldset className="export-dialog__group export-dialog__group--row">
            <legend className="export-dialog__legend">{t('exportImages.format')}</legend>
            {formats.map((format) => (
              <label key={format} className="export-dialog__choice">
                <input
                  type="radio"
                  name={formatName}
                  value={format}
                  checked={draft.format === format}
                  disabled={disabled}
                  onChange={() => onChange({ ...draft, format })}
                />
                {formatLabel(format)}
              </label>
            ))}
          </fieldset>
          <label className="export-dialog__legend" htmlFor={dpiId}>
            {t('exportImages.resolution', { min: MIN_EXPORT_DPI, max: MAX_EXPORT_DPI })}
          </label>
          {/*
            Text, not `type="number"`: a number field's own range check would
            stop the form with the browser's bubble before the dialog can say
            why. Digits only, three at most, as the native boxes take them.
          */}
          <input
            id={dpiId}
            type="text"
            className="export-dialog__dpi"
            inputMode="numeric"
            autoComplete="off"
            value={draft.dpi}
            disabled={disabled}
            onChange={(event) => onChange({ ...draft, dpi: event.target.value.replace(/\D/g, '').slice(0, 3) })}
          />
          <div className="dialog__actions">
            <button ref={cancel} type="button" onClick={onCancel} disabled={checking}>
              {t('common.cancel')}
            </button>
            <button type="submit" className="button--primary" disabled={disabled || checking}>
              {t('exportImages.accept')}
            </button>
          </div>
        </form>
      )}
    </ModalShell>
  );
}
