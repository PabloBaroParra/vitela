// A number of points of the selected text's look: its name, − and +, and the
// field between them. Presentational.
//
// It is read-only or `aria-disabled`, never `disabled`, when it may not be
// used now: it would lose the focus while a change runs.

import { useId } from 'react';
import type { FieldView } from './useTextLook';

interface PointsFieldProps {
  readonly className: string;
  readonly view: FieldView;
  /** What it says beside it, and what it is called in full. */
  readonly caption: string;
  readonly name: string;
  readonly less: string;
  readonly more: string;
  readonly placeholder?: string;
  readonly onType: (text: string) => void;
  /** Takes what is typed; `entered` by Enter, not by leaving the field. */
  readonly onCommit: (entered: boolean) => void;
  readonly onCancel: () => void;
  readonly onStep: (by: number) => void;
}

export function PointsField({ className, view, caption, name, less, more, placeholder, onType, onCommit, onCancel, onStep }: PointsFieldProps) {
  const id = useId();
  const off = view.canStep ? undefined : 'true';
  return (
    <div className={`text-look__points ${className}`}>
      <label htmlFor={id}>{caption}</label>
      <span className="text-look__stepper">
        <button type="button" aria-label={less} title={less} aria-disabled={off} onClick={() => onStep(-1)}>
          −
        </button>
        <input
          id={id}
          type="text"
          inputMode="decimal"
          autoComplete="off"
          aria-label={name}
          placeholder={placeholder}
          value={view.text}
          readOnly={!view.canChange}
          onChange={(event) => onType(event.currentTarget.value)}
          onBlur={() => onCommit(false)}
          onKeyDown={(event) => {
            if (event.key === 'Enter') onCommit(true);
            else if (event.key === 'Escape') onCancel();
            else if (event.key === 'ArrowUp') onStep(1);
            else if (event.key === 'ArrowDown') onStep(-1);
            else return;
            event.preventDefault();
          }}
        />
        <button type="button" aria-label={more} title={more} aria-disabled={off} onClick={() => onStep(1)}>
          +
        </button>
      </span>
    </div>
  );
}
