// The viewer's drawing toolbar: what a press on the page does (Select, one
// of the drawing tools, or Image, `aria-pressed`) and the colour of what is
// drawn, plus the stroke of ink and shapes, or the font and size of a text
// box, while one of them is armed. Image opens a PNG/JPEG picker and reports the picked file;
// the viewer arms the stamp tool once the image reads. Presentational.
//
// The tools are `aria-disabled`, not `disabled`, like the markup buttons: a
// button that turns disabled under the keyboard focus (while a step runs)
// would drop the focus to the page. Select is always available.

import { useId, useRef, type ChangeEvent, type ReactNode, type Ref } from 'react';
import type { FreeTextStyle, Rgb, StrokeStyle } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { ColorChoice } from './ColorChoice';
import { DRAW_TOOLS, type DrawTool } from './drawing';
import { STAMP_ACCEPT } from './stamps';
import { StrokeControls } from './StrokeControls';
import { TextBoxControls } from './TextBoxControls';
import { useKeepFocus } from './useKeepFocus';

interface DrawToolbarProps {
  readonly tool: DrawTool;
  readonly onTool: (tool: DrawTool) => void;
  readonly color: Rgb;
  /** The colours chosen before, newest first. */
  readonly recentColors: readonly Rgb[];
  readonly onColor: (color: Rgb) => void;
  /** The line the armed tool draws; `null` when it draws none. */
  readonly stroke: StrokeStyle | null;
  readonly onStroke: (change: Partial<StrokeStyle>) => void;
  /** The look of the text box the armed tool places; `null` when it places none. */
  readonly textStyle: FreeTextStyle | null;
  readonly onTextStyle: (change: Partial<FreeTextStyle>) => void;
  readonly onInvalidSize: () => void;
  /** A PNG or JPEG was picked with Image. */
  readonly onImage: (file: File) => void;
  /** `false` when the document forbids annotations: the tools say why. */
  readonly allowed: boolean;
  /** `false` while an edit, undo or redo is still running. */
  readonly ready: boolean;
}

export function DrawToolbar(props: DrawToolbarProps) {
  const { tool, onTool, color, recentColors, onColor, stroke, onStroke, textStyle, onTextStyle, onInvalidSize, onImage, allowed, ready } = props;
  const t = useT();
  const blockedId = useId();
  const picker = useRef<HTMLInputElement>(null);
  const select = useRef<HTMLButtonElement>(null);
  const canArm = allowed && ready;
  const toSelect = () => select.current?.focus({ preventScroll: true });
  const picked = (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    // Reset so picking the same file again still reports it.
    event.target.value = '';
    if (file) onImage(file);
  };
  return (
    <div className="viewer-toolbar draw-toolbar" role="toolbar" aria-label={t('annotations.drawToolbar')}>
      <span className="draw-toolbar__tools" role="group" aria-label={t('annotations.toolGroup')}>
        {DRAW_TOOLS.map(({ tool: option, label }) => {
          const enabled = option === 'select' || canArm;
          return (
            <button
              key={option}
              ref={option === 'select' ? select : undefined}
              type="button"
              className="draw-tool"
              data-tool={option}
              aria-pressed={tool === option}
              aria-disabled={!enabled}
              aria-describedby={option === 'select' || allowed ? undefined : blockedId}
              onClick={enabled ? () => onTool(option) : undefined}
            >
              {t(label)}
            </button>
          );
        })}
        <button
          type="button"
          className="draw-tool"
          data-tool="stamp"
          aria-pressed={tool === 'stamp'}
          aria-disabled={!canArm}
          aria-describedby={allowed ? undefined : blockedId}
          onClick={canArm ? () => picker.current?.click() : undefined}
        >
          {t('annotations.toolImage')}
        </button>
        <input
          ref={picker}
          type="file"
          hidden
          aria-label={t('annotations.stampImageInput')}
          accept={STAMP_ACCEPT}
          disabled={!canArm}
          onChange={picked}
        />
      </span>
      <ColorChoice label={t('annotations.colorGroup')} color={color} recent={recentColors} onColor={onColor} />
      {stroke && (
        <Armed key="stroke" onFocusLost={toSelect}>
          {(root) => <StrokeControls root={root} label={t('annotations.strokeGroup')} stroke={stroke} onChange={onStroke} />}
        </Armed>
      )}
      {textStyle && (
        <Armed key="text" onFocusLost={toSelect}>
          {(root) => (
            <TextBoxControls root={root} label={t('annotations.textGroup')} style={textStyle} onChange={onTextStyle} onInvalidSize={onInvalidSize} />
          )}
        </Armed>
      )}
      {!allowed && (
        <p id={blockedId} className="text-toolbar__blocked" role="note">
          {t('annotations.drawBlocked')}
        </p>
      )}
    </div>
  );
}

interface ArmedProps {
  /** The controls of the armed tool, whose root gets the ref. */
  readonly children: (root: Ref<HTMLSpanElement>) => ReactNode;
  /** Escape let the tool go, and the focused control with it. */
  readonly onFocusLost: () => void;
}

function Armed({ children, onFocusLost }: ArmedProps) {
  const root = useRef<HTMLSpanElement>(null);
  useKeepFocus(root, onFocusLost);
  return children(root);
}
