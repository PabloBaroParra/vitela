// The viewer's drawing toolbar: what a press on the page does (Select, one
// of the drawing tools, or Image, `aria-pressed`) and the colour ink and
// shapes take, plus their stroke while one of them is armed. Image opens a PNG/JPEG picker and reports the picked file;
// the viewer arms the stamp tool once the image reads. Presentational.
//
// The tools are `aria-disabled`, not `disabled`, like the markup buttons: a
// button that turns disabled under the keyboard focus (while a step runs)
// would drop the focus to the page. Select is always available.

import { useId, useRef, type ChangeEvent, type CSSProperties } from 'react';
import type { Rgb, StrokeStyle } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { DRAW_TOOLS, PALETTE, type DrawTool } from './drawing';
import { STAMP_ACCEPT } from './stamps';
import { colorCss } from './geometry';
import { StrokeControls } from './StrokeControls';
import { useKeepFocus } from './useKeepFocus';

interface DrawToolbarProps {
  readonly tool: DrawTool;
  readonly onTool: (tool: DrawTool) => void;
  readonly color: Rgb;
  readonly onColor: (color: Rgb) => void;
  /** The line the armed tool draws; `null` when it draws none. */
  readonly stroke: StrokeStyle | null;
  readonly onStroke: (change: Partial<StrokeStyle>) => void;
  /** A PNG or JPEG was picked with Image. */
  readonly onImage: (file: File) => void;
  /** `false` when the document forbids annotations: the tools say why. */
  readonly allowed: boolean;
  /** `false` while an edit, undo or redo is still running. */
  readonly ready: boolean;
}

const sameColor = (a: Rgb, b: Rgb) => a.r === b.r && a.g === b.g && a.b === b.b;

export function DrawToolbar({ tool, onTool, color, onColor, stroke, onStroke, onImage, allowed, ready }: DrawToolbarProps) {
  const t = useT();
  const blockedId = useId();
  const picker = useRef<HTMLInputElement>(null);
  const select = useRef<HTMLButtonElement>(null);
  const canArm = allowed && ready;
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
      <span className="draw-toolbar__colors" role="group" aria-label={t('annotations.colorGroup')}>
        {PALETTE.map(({ name, label, color: swatch }) => (
          <button
            key={name}
            type="button"
            className="draw-color"
            aria-label={t(label)}
            aria-pressed={sameColor(color, swatch)}
            style={{ '--swatch': colorCss(swatch) } as CSSProperties}
            onClick={() => onColor(swatch)}
          />
        ))}
      </span>
      {stroke && <ArmedStroke stroke={stroke} onStroke={onStroke} onFocusLost={() => select.current?.focus({ preventScroll: true })} />}
      {!allowed && (
        <p id={blockedId} className="text-toolbar__blocked" role="note">
          {t('annotations.drawBlocked')}
        </p>
      )}
    </div>
  );
}

interface ArmedStrokeProps {
  readonly stroke: StrokeStyle;
  readonly onStroke: (change: Partial<StrokeStyle>) => void;
  /** Escape let the tool go, and the focused choice with it. */
  readonly onFocusLost: () => void;
}

function ArmedStroke({ stroke, onStroke, onFocusLost }: ArmedStrokeProps) {
  const t = useT();
  const root = useRef<HTMLSpanElement>(null);
  useKeepFocus(root, onFocusLost);
  return <StrokeControls root={root} label={t('annotations.strokeGroup')} stroke={stroke} onChange={onStroke} />;
}
