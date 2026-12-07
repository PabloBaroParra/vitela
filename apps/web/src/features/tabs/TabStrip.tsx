// The document tab strip (T-274): one tab per open document, its name, an
// unsaved marker and a close button, and "+" to open another PDF. Its own row
// above the editor's bar: at 1280 px the editor's toolbars have no width to
// spare. Presentational: it reports clicks.
//
// A tab is the WAI-ARIA tab pattern: one tab stop for the strip (the active
// tab), ← → Home End move along it and activate, Delete closes the focused
// tab. The close button is a button of its own beside each tab, out of the
// tab order (Delete is the keyboard's way); a middle click on a tab closes
// it, as in browsers and the native apps. It shows only with two documents
// or more (see tabs.ts); on a phone it scrolls sideways, the active tab kept
// in view.

import { useEffect, useRef, type KeyboardEvent, type MouseEvent } from 'react';
import { useAppT } from '../../i18n/catalog';

export interface StripTab {
  readonly key: number;
  readonly name: string;
  readonly dirty: boolean;
}

interface TabStripProps {
  readonly tabs: readonly StripTab[];
  readonly active: number;
  readonly onActivate: (key: number) => void;
  readonly onClose: (key: number) => void;
  /** "+": open another PDF, in a new tab. */
  readonly onOpen: () => void;
  readonly openDisabled?: boolean;
}

export function TabStrip({ tabs, active, onActivate, onClose, onOpen, openDisabled = false }: TabStripProps) {
  const t = useAppT();
  const list = useRef<HTMLDivElement>(null);
  const tabOf = (key: number) => list.current?.querySelector<HTMLElement>(`[data-tab="${key}"]`) ?? null;

  // The active tab stays in view (a phone's strip scrolls).
  useEffect(() => {
    tabOf(active)?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  }, [active]);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const index = tabs.findIndex((tab) => tab.key === active);
    if (event.key === 'Delete') {
      event.preventDefault();
      onClose(active);
      return;
    }
    const target = (() => {
      switch (event.key) {
        case 'ArrowRight':
          return tabs[(index + 1) % tabs.length];
        case 'ArrowLeft':
          return tabs[(index - 1 + tabs.length) % tabs.length];
        case 'Home':
          return tabs[0];
        case 'End':
          return tabs.at(-1);
        default:
          return undefined;
      }
    })();
    if (!target) return;
    event.preventDefault();
    onActivate(target.key);
    tabOf(target.key)?.focus();
  };
  const onAuxClick = (key: number) => (event: MouseEvent) => {
    if (event.button !== 1) return;
    event.preventDefault();
    onClose(key);
  };
  // Without this a middle press starts the browser's autoscroll.
  const onMouseDown = (event: MouseEvent) => {
    if (event.button === 1) event.preventDefault();
  };

  return (
    <div className="tabs">
      <div ref={list} className="tabs__list" role="tablist" aria-label={t('tabs.strip')} onKeyDown={onKeyDown}>
        {tabs.map((tab) => {
          const selected = tab.key === active;
          return (
            <div key={tab.key} className={selected ? 'tabs__tab tabs__tab--active' : 'tabs__tab'} role="presentation">
              <button
                type="button"
                role="tab"
                data-tab={tab.key}
                aria-selected={selected}
                tabIndex={selected ? 0 : -1}
                className="tabs__name"
                title={tab.name}
                aria-label={tab.dirty ? t('tabs.unsaved', { name: tab.name }) : tab.name}
                onClick={() => onActivate(tab.key)}
                onMouseDown={onMouseDown}
                onAuxClick={onAuxClick(tab.key)}
              >
                {tab.dirty && (
                  <span className="tabs__unsaved" aria-hidden="true">
                    •
                  </span>
                )}
                <span className="tabs__label">{tab.name}</span>
              </button>
              <button
                type="button"
                className="tabs__close"
                tabIndex={-1}
                aria-label={t('tabs.close', { name: tab.name })}
                title={t('tabs.close', { name: tab.name })}
                onClick={() => onClose(tab.key)}
              >
                <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="2.2" aria-hidden="true">
                  <path d="M6 6l12 12M18 6L6 18" strokeLinecap="round" />
                </svg>
              </button>
            </div>
          );
        })}
      </div>
      <button
        type="button"
        className="tabs__open"
        aria-label={t('tabs.open')}
        title={t('tabs.open')}
        disabled={openDisabled}
        onClick={onOpen}
      >
        <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="2.2" aria-hidden="true">
          <path d="M12 5v14M5 12h14" strokeLinecap="round" />
        </svg>
      </button>
    </div>
  );
}
