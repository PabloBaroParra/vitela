// The selected annotation's toolbar: what it is and where, Move to, Duplicate, Resize,
// Edit text, the colours and the stroke — only those its kind takes — and Delete. Floats
// over the pages so selecting never moves them under the pointer.
// Presentational.

import { useLayoutEffect, useRef, type ComponentProps, type CSSProperties, type RefObject } from 'react';
import type { Annotation, Rgb, StrokeStyle } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { PALETTE } from './drawing';
import { formatPt } from './editDialogs';
import { isApplePlatform } from '../document/historyKeys';
import { duplicateShortcut } from './editKeys';
import { annotationBounds, canRecolor, canResize, canRetext, kindName } from './editGeometry';
import { focusing } from './focusing';
import { colorCss } from './geometry';
import { StrokeControls } from './StrokeControls';
import type { DialogKind } from './useAnnotationEditing';
import { useKeepFocus } from './useKeepFocus';

interface AnnotationToolbarProps {
  readonly toolbar: RefObject<HTMLDivElement | null>;
  readonly annotation: Annotation;
  /** It is a copy just made: said before where it is. */
  readonly duplicated: boolean;
  readonly onDialog: (kind: DialogKind) => void;
  readonly onDuplicate: () => void;
  readonly onColor: (color: Rgb) => void;
  /** Ends once the change has, made or refused. */
  readonly onStroke: (change: Partial<StrokeStyle>) => void | Promise<unknown>;
  /** Shows the text of a note. */
  readonly onRead: () => void;
  readonly onRemove: () => void;
  /** The focused control went away with the toolbar. */
  readonly onFocusLost: () => void;
}

export function AnnotationToolbar(props: AnnotationToolbarProps) {
  const { toolbar, annotation, duplicated, onDialog, onDuplicate, onColor, onStroke, onRead, onRemove, onFocusLost } = props;
  const t = useT();
  useKeepFocus(toolbar, onFocusLost);
  // The dropdowns are new for each annotation: the focus on one goes to the
  // same one of the next (a copy asked for from it), before the pages can take it.
  const lostChoice = useRef<string | null>(null);
  useLayoutEffect(() => {
    const label = lostChoice.current;
    lostChoice.current = null;
    if (label === null) return;
    const choice = [...toolbar.current!.querySelectorAll('select')].find((select) => select.getAttribute('aria-label') === label);
    if (choice) choice.focus({ preventScroll: true });
    else onFocusLost();
  });
  const { left, top, width, height } = annotationBounds(annotation);
  const color = canRecolor(annotation) && 'color' in annotation ? annotation.color : null;
  return (
    <div ref={toolbar} className="annotation-toolbar" role="toolbar" aria-label={t('annotations.selectedToolbar')}>
      {/* Read out after each keyboard move or resize, and for each copy made. */}
      <span className="annotation-toolbar__place" aria-live="polite">
        {duplicated && (
          <span key={annotation.id} className="visually-hidden">
            {t('annotations.duplicated')}
          </span>
        )}
        {t('annotations.place', {
          kind: kindName(annotation, t),
          left: formatPt(left),
          top: formatPt(top),
          width: formatPt(width),
          height: formatPt(height),
        })}
      </span>
      <button type="button" onClick={focusing(() => onDialog('move'))}>
        {t('annotations.moveTo')}
      </button>
      <button
        type="button"
        className="annotation-toolbar__icon"
        aria-label={t('annotations.duplicate')}
        title={t('annotations.duplicate')}
        aria-keyshortcuts={duplicateShortcut(isApplePlatform())}
        onClick={focusing(onDuplicate)}
      >
        <DuplicateIcon />
      </button>
      {canResize(annotation) && (
        <button type="button" onClick={focusing(() => onDialog('resize'))}>
          {t('annotations.resize')}
        </button>
      )}
      {annotation.kind === 'note' && (
        <button type="button" onClick={focusing(onRead)}>
          {t('annotations.readNote')}
        </button>
      )}
      {canRetext(annotation) && (
        <button type="button" onClick={focusing(() => onDialog('text'))}>
          {t('annotations.editText')}
        </button>
      )}
      {color && (
        <span className="draw-toolbar__colors" role="group" aria-label={t('annotations.selectedColorGroup')}>
          {PALETTE.map(({ name, label, color: swatch }) => (
            <button
              key={name}
              type="button"
              className="draw-color"
              aria-label={t(label)}
              aria-pressed={color.r === swatch.r && color.g === swatch.g && color.b === swatch.b}
              style={{ '--swatch': colorCss(swatch) } as CSSProperties}
              onClick={() => onColor(swatch)}
            />
          ))}
        </span>
      )}
      {'stroke' in annotation && (
        // Keyed: a choice on its way for one annotation is never shown for another.
        <SelectedStroke
          key={annotation.id}
          onChoiceLost={(label) => {
            lostChoice.current = label;
          }}
          label={t('annotations.selectedStrokeGroup')}
          stroke={annotation.stroke}
          onChange={onStroke}
        />
      )}
      <button type="button" aria-keyshortcuts="Delete Backspace" onClick={focusing(onRemove)}>
        {t('annotations.delete')}
      </button>
    </div>
  );
}

/** The stroke dropdowns of one annotation; `onChoiceLost` gets the name of the one that went away with the focus. */
function SelectedStroke({ onChoiceLost, ...controls }: ComponentProps<typeof StrokeControls> & { readonly onChoiceLost: (label: string | null) => void }) {
  const root = useRef<HTMLSpanElement>(null);
  useKeepFocus(root, () => onChoiceLost(root.current?.ownerDocument.activeElement?.getAttribute('aria-label') ?? null));
  return <StrokeControls {...controls} root={root} />;
}

/** Two sheets, one behind the other. The web's own: the shared shell icons have none for it. */
function DuplicateIcon() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="8.5" y="8.5" width="12" height="12" rx="2" />
      <path d="M15.5 5.5v-.2a1.8 1.8 0 0 0-1.8-1.8H5.3a1.8 1.8 0 0 0-1.8 1.8v8.4a1.8 1.8 0 0 0 1.8 1.8h.2" />
    </svg>
  );
}
