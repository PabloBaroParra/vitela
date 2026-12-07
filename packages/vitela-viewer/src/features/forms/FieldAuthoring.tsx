// The forms panel's authoring controls (T-270): the Add field section (a
// name, then a kind to arm; the next click on a page places it), and, under
// each field placed this session, its name, its size, Move (arms a click on
// its page) and Delete. Presentational.

import { useId, useState, type FormEvent, type KeyboardEvent } from 'react';
import type { FormField, PageRect } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { focusing } from '../annotations/focusing';
import { FIELD_KINDS, armedKey, formatPt, parseSize } from './authoring';
import type { FormAuthoring } from './useFormAuthoring';
import { useDraft } from './useDraft';

/** What the panel hands the authoring controls: the container's state and actions. */
export type FieldAuthoringProps = Pick<
  FormAuthoring,
  'refusal' | 'allowed' | 'armed' | 'name' | 'setName' | 'placeError' | 'errors' | 'arm' | 'armMove' | 'disarm' | 'resize' | 'rename' | 'remove'
>;

/** Add field: refused with the core's reason, or a name and the four kinds to arm. */
export function AddFieldSection({ refusal, allowed, armed, name, setName, placeError, arm }: FieldAuthoringProps) {
  const t = useT();
  const nameId = useId();
  const errorId = useId();
  if (refusal === undefined) return null;
  return (
    <section className="field-authoring" aria-label={t('forms.addField')}>
      <h3 className="forms-panel__page">{t('forms.addField')}</h3>
      {!allowed ? (
        <p className="forms-panel__note">{t('forms.authoringRefused', { reason: refusal ?? '' })}</p>
      ) : (
        <>
          <label htmlFor={nameId} className="form-field__label">
            {t('forms.newFieldName')}
          </label>
          <input
            id={nameId}
            className="form-field__input"
            type="text"
            value={name}
            autoComplete="off"
            onChange={(event) => setName(event.target.value)}
            {...(placeError ? { 'aria-invalid': true, 'aria-describedby': errorId } : {})}
          />
          <div className="field-authoring__kinds" role="group" aria-label={t('forms.fieldKind')}>
            {FIELD_KINDS.map(({ kind, label }) => (
              <button
                key={kind}
                type="button"
                aria-pressed={armed?.mode === 'place' && armed.kind === kind}
                onClick={focusing(() => arm(kind))}
              >
                {t(label)}
              </button>
            ))}
          </div>
          {armed?.mode === 'place' && (
            <p className="forms-panel__note" role="status">
              {t(armedKey(armed.kind))}
            </p>
          )}
          {placeError && (
            <p id={errorId} className="form-field__error" role="alert">
              {placeError}
            </p>
          )}
        </>
      )}
    </section>
  );
}

interface FieldControlsProps extends FieldAuthoringProps {
  readonly field: FormField;
  readonly onFocus: (field: FormField, rect: PageRect) => void;
  readonly onBlur: () => void;
}

/** A session field's name, size, Move and Delete. */
export function FieldAuthoringControls(props: FieldControlsProps) {
  const { field, armed, errors, armMove, rename, remove, onFocus, onBlur } = props;
  const t = useT();
  const nameId = useId();
  const errorId = useId();
  const error = errors.get(field.id);
  const name = useDraft(field.name, false, (text) => rename(field, text));
  const focus = () => onFocus(field, field.rect);
  const moving = armed?.mode === 'move' && armed.fieldId === field.id;
  return (
    <div className="field-authoring__controls" role="group" aria-label={t('forms.editField', { name: field.name })}>
      <label htmlFor={nameId} className="form-field__label">
        {t('forms.fieldName')}
      </label>
      <input
        id={nameId}
        className="form-field__input"
        type="text"
        value={name.value}
        autoComplete="off"
        onChange={(event) => name.change(event.target.value)}
        onFocus={focus}
        onBlur={() => {
          onBlur();
          void name.send();
        }}
        onKeyDown={(event: KeyboardEvent<HTMLInputElement>) => {
          if (event.key === 'Enter') {
            event.preventDefault();
            void name.send();
          } else if (event.key === 'Escape' && name.revert()) event.preventDefault();
        }}
        {...(error ? { 'aria-invalid': true, 'aria-describedby': errorId } : {})}
      />
      <SizeForm {...props} onFocusField={focus} />
      <div className="field-authoring__actions">
        <button type="button" aria-pressed={moving} onClick={focusing(() => armMove(field))}>
          {t('forms.move')}
        </button>
        <button type="button" onClick={focusing(() => void remove(field))}>
          {t('forms.delete')}
        </button>
      </div>
      {moving && (
        <p className="forms-panel__note" role="status">
          {t('forms.armedMove', { page: field.pageIndex + 1 })}
        </p>
      )}
      {error && (
        <p id={errorId} className="form-field__error" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}

interface SizeFormProps extends FieldControlsProps {
  readonly onFocusField: () => void;
}

/** Width and height in points, applied together (the top-left corner stays). */
function SizeForm({ field, resize, onFocusField, onBlur }: SizeFormProps) {
  const t = useT();
  const widthId = useId();
  const heightId = useId();
  const badId = useId();
  const shown = { width: formatPt(field.rect.width), height: formatPt(field.rect.height) };
  // Typed values, until applied; a new size from the core shows when nothing is typed.
  const [typed, setTyped] = useState<{ readonly width: string; readonly height: string } | null>(null);
  const [bad, setBad] = useState(false);
  const value = typed ?? shown;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    const size = parseSize(value.width, value.height);
    setBad(!size);
    if (!size) return;
    void resize(field, size).then((resized) => resized && setTyped(null));
  };
  const invalid = bad ? { 'aria-invalid': true, 'aria-describedby': badId } : {};
  return (
    <form className="field-authoring__size" noValidate onSubmit={submit}>
      <span className="field-authoring__dimension">
        <label htmlFor={widthId} className="form-field__label">
          {t('forms.width')}
        </label>
        <input
          id={widthId}
          className="form-field__input"
          type="number"
          min="1"
          step="any"
          value={value.width}
          onChange={(event) => setTyped({ ...value, width: event.target.value })}
          onFocus={onFocusField}
          onBlur={onBlur}
          {...invalid}
        />
      </span>
      <span className="field-authoring__dimension">
        <label htmlFor={heightId} className="form-field__label">
          {t('forms.height')}
        </label>
        <input
          id={heightId}
          className="form-field__input"
          type="number"
          min="1"
          step="any"
          value={value.height}
          onChange={(event) => setTyped({ ...value, height: event.target.value })}
          onFocus={onFocusField}
          onBlur={onBlur}
          {...invalid}
        />
      </span>
      <button type="submit">{t('forms.resize')}</button>
      {bad && (
        <p id={badId} className="form-field__error" role="alert">
          {t('forms.badSize')}
        </p>
      )}
    </form>
  );
}
