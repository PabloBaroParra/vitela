// The selected annotation's toolbar: what it is and where, Move to, Resize,
// Edit text, the colours and the stroke — only those its kind takes — and Delete. Floats
// over the pages so selecting never moves them under the pointer.
// Presentational.

import type { CSSProperties, RefObject } from 'react';
import type { Annotation, Rgb, StrokeStyle } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { PALETTE } from './drawing';
import { formatPt } from './editDialogs';
import { annotationBounds, canRecolor, canResize, canRetext, kindName } from './editGeometry';
import { focusing } from './focusing';
import { colorCss } from './geometry';
import { StrokeControls } from './StrokeControls';
import type { DialogKind } from './useAnnotationEditing';
import { useKeepFocus } from './useKeepFocus';

interface AnnotationToolbarProps {
  readonly toolbar: RefObject<HTMLDivElement | null>;
  readonly annotation: Annotation;
  readonly onDialog: (kind: DialogKind) => void;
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
  const { toolbar, annotation, onDialog, onColor, onStroke, onRead, onRemove, onFocusLost } = props;
  const t = useT();
  useKeepFocus(toolbar, onFocusLost);
  const { left, top, width, height } = annotationBounds(annotation);
  const color = canRecolor(annotation) && 'color' in annotation ? annotation.color : null;
  return (
    <div ref={toolbar} className="annotation-toolbar" role="toolbar" aria-label={t('annotations.selectedToolbar')}>
      {/* Read out after each keyboard move or resize. */}
      <span className="annotation-toolbar__place" aria-live="polite">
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
        <StrokeControls
          key={annotation.id}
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
