// A number of points of a text's look (the selected text's, or a text box's):
// its name, − and +, and the field between them. Presentational.
//
// It is read-only or `aria-disabled`, never `disabled`, when it may not be
// used now: it would lose the focus while a change runs.

import { useId } from 'react';
import type { LookField } from './textLook';
import type { FieldView, TextLookEditing } from './useTextLook';

interface PointsFieldProps {
  readonly className: string;
  readonly editing: Pick<TextLookEditing, 'type' | 'commitField' | 'cancelField' | 'step'>;
  /** Which of the numbers it is. */
  readonly field: LookField;
  readonly view: FieldView;
  /** What it says beside it, and what it is called in full. */
  readonly caption: string;
  readonly name: string;
  readonly less: string;
  readonly more: string;
  readonly placeholder?: string;
  /** Whether it may be less than nothing: a phone's keys for numbers may have no minus. */
  readonly signed?: boolean;
}

export function PointsField({ className, editing, field, view, caption, name, less, more, placeholder, signed = false }: PointsFieldProps) {
  const id = useId();
  const off = view.canStep ? undefined : 'true';
  return (
    <div className={`text-look__points ${className}`}>
      <label htmlFor={id}>{caption}</label>
      <span className="text-look__stepper">
        <button type="button" aria-label={less} title={less} aria-disabled={off} onClick={() => editing.step(field, -1)}>
          −
        </button>
        <input
          id={id}
          type="text"
          inputMode={signed ? 'text' : 'decimal'}
          autoComplete="off"
          aria-label={name}
          title={name}
          placeholder={placeholder}
          value={view.text}
          readOnly={!view.canChange}
          onChange={(event) => editing.type(field, event.currentTarget.value)}
          onBlur={() => editing.commitField(field)}
          onKeyDown={(event) => {
            if (event.key === 'Enter') editing.commitField(field, true);
            else if (event.key === 'Escape') editing.cancelField(field);
            else if (event.key === 'ArrowUp') editing.step(field, 1);
            else if (event.key === 'ArrowDown') editing.step(field, -1);
            else return;
            event.preventDefault();
          }}
        />
        <button type="button" aria-label={more} title={more} aria-disabled={off} onClick={() => editing.step(field, 1)}>
          +
        </button>
      </span>
    </div>
  );
}
