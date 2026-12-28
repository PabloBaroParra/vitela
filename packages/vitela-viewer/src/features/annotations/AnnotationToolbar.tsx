// The selected annotation's toolbar: what it is and where, Move to, Duplicate, Resize,
// Edit text, the colours, the stroke and a text box's font and size — only those its kind takes — and Delete. Floats
// over the pages so selecting never moves them under the pointer.
// Presentational.

import { useLayoutEffect, useRef, type FocusEvent, type ReactNode, type Ref, type RefObject } from 'react';
import type { Annotation, FreeTextStyle, Rgb, StrokeStyle } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { DuplicateIcon } from '../../ui/DuplicateIcon';
import { ColorChoice } from './ColorChoice';
import { formatPt } from './editDialogs';
import { isApplePlatform } from '../document/historyKeys';
import { duplicateShortcut } from './editKeys';
import { annotationBounds, canResize, canRetext, colorOf, kindName } from './editGeometry';
import { focusing } from './focusing';
import { StrokeControls } from './StrokeControls';
import { TextBoxControls } from './TextBoxControls';
import type { DialogKind } from './useAnnotationEditing';
import { useKeepFocus } from './useKeepFocus';

interface AnnotationToolbarProps {
  readonly toolbar: RefObject<HTMLDivElement | null>;
  readonly annotation: Annotation;
  /** It is a copy just made: said before where it is. */
  readonly duplicated: boolean;
  readonly onDialog: (kind: DialogKind) => void;
  readonly onDuplicate: () => void;
  /** The colours chosen before, newest first. */
  readonly recentColors: readonly Rgb[];
  /** Ends once the change has, made or refused. */
  readonly onColor: (color: Rgb) => void | Promise<unknown>;
  /** Ends once the change has, made or refused. */
  readonly onStroke: (change: Partial<StrokeStyle>) => void | Promise<unknown>;
  /** Ends once the change has, made or refused. */
  readonly onTextStyle: (change: Partial<FreeTextStyle>) => void | Promise<unknown>;
  readonly onInvalidSize: () => void;
  /** Shows the text of a note. */
  readonly onRead: () => void;
  readonly onRemove: () => void;
  /** The focused control went away with the toolbar. */
  readonly onFocusLost: () => void;
}

/**
 * Scrolls a control the keyboard goes to clear of Delete, which stays over the
 * end of the row: Chromium leaves one that is only partly out of the way. One
 * pressed stays under the pointer.
 */
function showFocused({ target }: FocusEvent<HTMLElement>) {
  if (target.matches(':focus-visible')) target.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
}

export function AnnotationToolbar(props: AnnotationToolbarProps) {
  const { toolbar, annotation, duplicated, recentColors, onDialog, onDuplicate, onColor, onStroke, onTextStyle, onInvalidSize } = props;
  const { onRead, onRemove, onFocusLost } = props;
  const t = useT();
  useKeepFocus(toolbar, onFocusLost);
  // The dropdowns, the size and the colour picker are new for each annotation: the focus on one goes to the
  // same one of the next (a copy asked for from it), before the pages can take it.
  const lostChoice = useRef<((bar: HTMLElement) => HTMLElement | null | undefined) | null>(null);
  useLayoutEffect(() => {
    const find = lostChoice.current;
    lostChoice.current = null;
    if (!find) return;
    const choice = find(toolbar.current!);
    if (choice) choice.focus({ preventScroll: true });
    else onFocusLost();
  });
  const onChoiceLost = (label: string | null) => {
    lostChoice.current = (bar) =>
      [...bar.querySelectorAll<HTMLElement>('select, input, button')].find((choice) => choice.getAttribute('aria-label') === label);
  };
  const { left, top, width, height } = annotationBounds(annotation);
  const color = colorOf(annotation);
  return (
    <div className="annotation-toolbar-room">
      <div ref={toolbar} className="annotation-toolbar" role="toolbar" aria-label={t('annotations.selectedToolbar')} onFocus={showFocused}>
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
          <ColorChoice
            subject={annotation.id}
            label={t('annotations.selectedColorGroup')}
            color={color}
            recent={recentColors}
            onColor={onColor}
            onPickerLost={() => {
              lostChoice.current = (bar) => bar.querySelector<HTMLElement>('.draw-picker');
            }}
          />
        )}
        {'stroke' in annotation && (
          // Keyed: a choice on its way for one annotation is never shown for another.
          <Choices key={annotation.id} onChoiceLost={onChoiceLost}>
            {(root) => <StrokeControls root={root} label={t('annotations.selectedStrokeGroup')} stroke={annotation.stroke} onChange={onStroke} />}
          </Choices>
        )}
        {annotation.kind === 'freeText' && (
          // Keyed too: a size still being typed goes to the box it was typed for.
          <Choices key={annotation.id} onChoiceLost={onChoiceLost}>
            {(root) => (
              <TextBoxControls
                root={root}
                label={t('annotations.textGroup')}
                style={annotation.style}
                onChange={onTextStyle}
                onInvalidSize={onInvalidSize}
              />
            )}
          </Choices>
        )}
        <span className="annotation-toolbar__end">
          <button type="button" aria-keyshortcuts="Delete Backspace" onClick={focusing(onRemove)}>
            {t('annotations.delete')}
          </button>
        </span>
      </div>
    </div>
  );
}

interface ChoicesProps {
  /** The controls of one annotation, whose root gets the ref. */
  readonly children: (root: Ref<HTMLSpanElement>) => ReactNode;
  /** Gets the name of the one that went away with the focus. */
  readonly onChoiceLost: (label: string | null) => void;
}

function Choices({ children, onChoiceLost }: ChoicesProps) {
  const root = useRef<HTMLSpanElement>(null);
  useKeepFocus(root, (lost) => onChoiceLost(lost.ownerDocument.activeElement?.getAttribute('aria-label') ?? null));
  return children(root);
}
