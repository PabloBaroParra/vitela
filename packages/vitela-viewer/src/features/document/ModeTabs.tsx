// The modes as a row of pill buttons, the current one pressed: the editor's
// own mode switch, for a host that does not put the modes in a bar of its
// own (the embedded <VitelaViewer>; apps/web has its mode bar). Roving
// focus: one Tab stop, the arrow keys (Home, End) move between the modes.
// Presentational.

import { useRef, type KeyboardEvent } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { Icon } from '../../ui/Icon';
import { EDITOR_MODES, MODE_ICONS, MODE_LABELS, type EditorMode } from './modes';

interface ModeTabsProps {
  readonly current: EditorMode;
  readonly onChange: (mode: EditorMode) => void;
}

/** Where an arrow key (Home, End) moves in a row of `count`, from `at`; null for another key. */
export function rovingStep(key: string, at: number, count: number): number | null {
  switch (key) {
    case 'ArrowRight':
    case 'ArrowDown':
      return (at + 1) % count;
    case 'ArrowLeft':
    case 'ArrowUp':
      return (at - 1 + count) % count;
    case 'Home':
      return 0;
    case 'End':
      return count - 1;
    default:
      return null;
  }
}

export function ModeTabs({ current, onChange }: ModeTabsProps) {
  const t = useT();
  const row = useRef<HTMLDivElement>(null);
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const buttons = [...(row.current?.querySelectorAll<HTMLButtonElement>('button') ?? [])];
    const at = buttons.indexOf(event.target as HTMLButtonElement);
    const to = at < 0 ? null : rovingStep(event.key, at, buttons.length);
    if (to === null) return;
    event.preventDefault();
    buttons[to]?.focus();
  };
  return (
    <div ref={row} className="mode-tabs" role="group" aria-label={t('document.modes')} onKeyDown={onKeyDown}>
      {EDITOR_MODES.map((mode) => (
        <button
          key={mode}
          type="button"
          className="mode-pill"
          data-mode={mode}
          aria-pressed={mode === current}
          tabIndex={mode === current ? 0 : -1}
          onClick={() => onChange(mode)}
        >
          <Icon name={MODE_ICONS[mode]} className="mode-pill__icon" size={16} />
          <span className="mode-pill__label">{t(MODE_LABELS[mode])}</span>
        </button>
      ))}
    </div>
  );
}
