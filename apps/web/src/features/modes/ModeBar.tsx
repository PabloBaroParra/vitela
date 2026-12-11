// The app's top bar, as on desktop (mode_bar.rs): the Vitela lockup, then
// the modes as pill links. Each mode is a link to its path, so it can be
// opened in a new tab or copied; a plain click goes there in this page
// (`onNavigate`), as a new history entry. One Tab stop: the arrows move
// between the modes (roving tabindex), Enter follows the focused one.

import markLight from '../../../../../assets/brand/vitela-app-mark.svg';
import markDark from '../../../../../assets/brand/vitela-app-mark-dark.svg';
import { Icon } from '@vitela/viewer';
import { useEffect, useRef, useState, type KeyboardEvent, type MouseEvent } from 'react';
import { useAppT } from '../../i18n/catalog';
import { useLocalHref } from '../locale/LocalePathContext';
import { SOURCE_URL } from '../../ui/SiteFooter';
import { MODES, type AppMode } from './modes';

interface ModeBarProps {
  readonly current: AppMode;
  /** A plain click on a mode (or the brand): go to `path` in this page. */
  readonly onNavigate: (path: string) => void;
}

/** The index the arrows (and Home, End) move to in a row of `count`; null for any other key. */
export function rovingIndex(key: string, at: number, count: number): number | null {
  switch (key) {
    case 'ArrowRight':
      return (at + 1) % count;
    case 'ArrowLeft':
      return (at - 1 + count) % count;
    case 'Home':
      return 0;
    case 'End':
      return count - 1;
    default:
      return null;
  }
}

/** A click the browser should keep: a new tab or window, a download, another button. */
function browsersOwn(event: MouseEvent): boolean {
  return event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey;
}

export function ModeBar({ current, onNavigate }: ModeBarProps) {
  const t = useAppT();
  const href = useLocalHref();
  const links = useRef<(HTMLAnchorElement | null)[]>([]);
  const currentIndex = Math.max(0, MODES.findIndex((mode) => mode.id === current));
  // The Tab stop follows the arrows until a mode is chosen, then sits on the current one.
  const [focusIndex, setFocusIndex] = useState<number | null>(null);
  const stop = focusIndex ?? currentIndex;

  // A phone bar overflows: keep the current pill, the only one with a label there, in view.
  useEffect(() => {
    links.current[currentIndex]?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  }, [currentIndex]);

  const go = (event: MouseEvent<HTMLAnchorElement>, path: string) => {
    if (browsersOwn(event)) return;
    event.preventDefault();
    setFocusIndex(null);
    onNavigate(path);
  };
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const next = rovingIndex(event.key, stop, MODES.length);
    if (next === null) return;
    event.preventDefault();
    setFocusIndex(next);
    links.current[next]?.focus();
  };

  return (
    <header className="mode-bar">
      <a className="mode-bar__brand" href={href('/')} aria-label={t('home.brand')} onClick={(event) => go(event, '/')}>
        <picture>
          <source srcSet={markDark} media="(prefers-color-scheme: dark)" />
          <img src={markLight} alt="" width={24} height={24} />
        </picture>
        <span aria-hidden="true">Vitela</span>
      </a>
      <nav
        className="mode-bar__nav"
        aria-label={t('home.modes')}
        onKeyDown={onKeyDown}
        onBlur={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setFocusIndex(null);
        }}
      >
        <ul className="mode-bar__list">
          {MODES.map((mode, index) => (
            <li key={mode.id}>
              <a
                ref={(element) => void (links.current[index] = element)}
                className={`mode-pill mode-pill--${mode.id}`}
                href={href(mode.path)}
                aria-current={mode.id === current ? 'page' : undefined}
                // The name stays when a phone shows the icon alone.
                aria-label={t(mode.label)}
                tabIndex={index === stop ? 0 : -1}
                onClick={(event) => go(event, mode.path)}
              >
                <Icon name={mode.icon} size={16} className="mode-pill__icon" />
                <span className="mode-pill__label">{t(mode.label)}</span>
              </a>
            </li>
          ))}
        </ul>
      </nav>
      <a className="mode-bar__source" href={SOURCE_URL} target="_blank" rel="noreferrer">
        {t('home.sourceCode')}
      </a>
    </header>
  );
}
