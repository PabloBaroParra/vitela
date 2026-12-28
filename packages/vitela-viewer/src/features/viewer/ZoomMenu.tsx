// The current zoom, as the button of the zoom menu (the Linux toolbar's): the
// two fits, which stay on as the viewer changes size, and fixed zooms. The one
// in use is checked. The menu is a popover (`ContextMenu`): on a phone the
// toolbar row scrolls sideways and would clip a list inside it. Presentational.

import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { ContextMenu } from '../../ui/ContextMenu';
import type { MenuTool } from '../../ui/MenuList';
import type { Anchor } from '../../ui/menuPlacement';
import { isApplePlatform } from '../document/historyKeys';
import type { Fit } from './zoom';
import { zoomShortcuts } from './zoomKeys';

/** The fixed zooms, in per cent (editor_toolbar.rs's `ZOOM_PRESETS`). */
const PERCENTS = [50, 75, 100, 125, 150, 200, 400];

export interface ZoomMenuProps {
  readonly zoom: number;
  /** The fit that is on; `null` for a zoom of its own. */
  readonly fit: Fit | null;
  readonly onFit: (fit: Fit) => void;
  readonly onZoom: (zoom: number) => void;
}

export function ZoomMenu({ zoom, fit, onFit, onZoom }: ZoomMenuProps) {
  const t = useT();
  const button = useRef<HTMLButtonElement>(null);
  const [anchor, setAnchor] = useState<Anchor | null>(null);
  const percent = Math.round(zoom * 100);

  // A press on the button while the menu is open closes it as a press outside
  // it does; the click that follows must not open it again. Registered before
  // the menu's own listener, so it still sees it open.
  const open = useRef(false);
  const pressedOpen = useRef(false);
  useEffect(() => {
    open.current = anchor !== null;
  });
  useEffect(() => {
    const note = () => {
      pressedOpen.current = open.current;
    };
    window.addEventListener('pointerdown', note, true);
    return () => window.removeEventListener('pointerdown', note, true);
  }, []);

  const show = () => setAnchor(button.current!.getBoundingClientRect());
  const onKeyDown = (event: KeyboardEvent) => {
    if (!['Enter', ' ', 'ArrowDown'].includes(event.key) || event.ctrlKey || event.metaKey) return;
    event.preventDefault();
    show();
  };

  const tools: MenuTool[] = [
    { label: t('viewer.fitWidth'), radio: true, checked: fit === 'width', onSelect: () => onFit('width') },
    { label: t('viewer.fitPage'), radio: true, checked: fit === 'page', onSelect: () => onFit('page') },
    ...PERCENTS.map((each) => {
      const shortcuts = zoomShortcuts(isApplePlatform());
      const keys = each === 100 ? { aria: shortcuts.reset, shown: shortcuts.resetShown } : undefined;
      return { label: `${each}%`, radio: true, checked: fit === null && percent === each, keys, onSelect: () => onZoom(each / 100) };
    }),
  ];

  return (
    <>
      <button
        ref={button}
        type="button"
        className="viewer-toolbar__zoom"
        aria-label={t('viewer.zoomLevel', { zoom: percent })}
        title={t('viewer.zoomMenu')}
        aria-haspopup="menu"
        aria-expanded={anchor !== null}
        onClick={(event) => {
          if (event.detail === 0 || !pressedOpen.current) show();
        }}
        onKeyDown={onKeyDown}
        // The keyup of a Space that chose an item must not click the button.
        onKeyUp={(event) => event.key === ' ' && event.preventDefault()}
      >
        {`${percent}%`}
      </button>
      <span className="visually-hidden" role="status">
        {t('viewer.statusZoom', { zoom: percent })}
      </span>
      {anchor && (
        <ContextMenu
          label={t('viewer.zoomMenu')}
          tools={tools}
          anchor={anchor}
          over={button}
          onReturnFocus={() => button.current?.focus({ preventScroll: true })}
          onClose={() => setAnchor(null)}
        />
      )}
    </>
  );
}
