// The page rail: the left column of the editor, as on desktop (the
// "Pages" list of apps/linux-gtk/src/app/document/rail). One button per page
// with its thumbnail and number; the current page is marked; a click (or
// Enter) goes to the page, and the arrow keys walk the list.
//
// Thumbnails come from the same cache and renders as Organize's cards
// (`useCardThumbnail`), drawn only for the buttons scrolled into the rail:
// a thousand-page document asks for the few the user can see. Where there
// is no IntersectionObserver none is drawn and the rail is a page list.

import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from 'react';
import type { Engine } from '@vitela/core';
import { useT } from '../../i18n/LocaleContext';
import { useCardThumbnail } from '../organize/CardThumbnail';
import { PageCanvas } from '../render/PageCanvas';
import { ThumbnailCache } from '../organize/thumbnailCache';
import type { OpenDocument } from '../document/useDocument';

/** The rail's thumbnails take less than Organize's: a quarter of its budget. */
const RAIL_BUDGET_BYTES = 16 * 1024 * 1024;

interface PageRailProps {
  readonly engine: Engine;
  readonly document: OpenDocument;
  /** The page shown now, 1-based. */
  readonly current: number;
  /** No new renders while an edit is in flight (see `useThumbnail`). */
  readonly paused: boolean;
  readonly onGo: (pageIndex: number) => void;
}

export function PageRail({ engine, document, current, paused, onGo }: PageRailProps) {
  const t = useT();
  const list = useRef<HTMLOListElement>(null);
  const cache = useMemo(() => new ThumbnailCache(RAIL_BUDGET_BYTES), []);
  const visible = useVisibleItems(list, document.info.pages.length);
  const pixelRatio = typeof window === 'undefined' ? 1 : window.devicePixelRatio || 1;

  // The current page's button stays in view as the pages scroll.
  useEffect(() => {
    const item = list.current?.querySelector<HTMLElement>(`[data-rail-page="${current}"]`);
    item?.scrollIntoView?.({ block: 'nearest' });
  }, [current]);

  const onKeyDown = (event: KeyboardEvent<HTMLOListElement>) => {
    const buttons = [...(list.current?.querySelectorAll<HTMLButtonElement>('.page-rail__item') ?? [])];
    const at = buttons.indexOf(event.target as HTMLButtonElement);
    if (at < 0) return;
    const to =
      event.key === 'ArrowDown' ? at + 1 : event.key === 'ArrowUp' ? at - 1 : event.key === 'Home' ? 0 : event.key === 'End' ? buttons.length - 1 : null;
    if (to === null) return;
    event.preventDefault();
    buttons[Math.max(0, Math.min(buttons.length - 1, to))]?.focus();
  };

  return (
    <nav className="page-rail" aria-label={t('viewer.rail')}>
      <ol ref={list} className="page-rail__list" onKeyDown={onKeyDown}>
        {document.info.pages.map((page, index) => {
          const number = index + 1;
          const isCurrent = number === current;
          return (
            <li key={document.info.pageIds[index] ?? index} data-index={index}>
              <button
                type="button"
                className="page-rail__item"
                data-rail-page={number}
                aria-label={t('viewer.railPage', { page: number })}
                aria-current={isCurrent ? 'page' : undefined}
                // One stop in the Tab order: the current page; the arrows walk the rest.
                tabIndex={isCurrent ? 0 : -1}
                onClick={() => onGo(index)}
              >
                {visible.has(index) ? (
                  <RailThumbnail
                    engine={engine}
                    document={document}
                    cache={cache}
                    index={index}
                    pixelRatio={pixelRatio}
                    paused={paused}
                  />
                ) : (
                  <span className="page-rail__placeholder" style={{ aspectRatio: `${page.widthPt} / ${page.heightPt}` }} />
                )}
                <span className="page-rail__number" aria-hidden="true">
                  {number}
                </span>
              </button>
            </li>
          );
        })}
      </ol>
    </nav>
  );
}

interface RailThumbnailProps {
  readonly engine: Engine;
  readonly document: OpenDocument;
  readonly cache: ThumbnailCache;
  readonly index: number;
  readonly pixelRatio: number;
  readonly paused: boolean;
}

function RailThumbnail({ engine, document, cache, index, pixelRatio, paused }: RailThumbnailProps) {
  const t = useT();
  const { size, thumbnail } = useCardThumbnail({
    engine,
    document: document.handle,
    cache,
    pageIndex: index,
    pageId: document.info.pageIds[index] ?? index,
    page: document.info.pages[index]!,
    paintRevision: document.paintRevision ?? 0,
    devicePixelRatio: pixelRatio,
    paused,
  });
  return (
    <span className="page-rail__thumb" data-state={thumbnail.status} style={{ aspectRatio: `${size.width} / ${size.height}` }}>
      {thumbnail.status === 'rendered' && <PageCanvas page={thumbnail.page} label={t('viewer.railPage', { page: index + 1 })} />}
    </span>
  );
}

/** The indexes of the list items within (or near) the rail's view; empty without IntersectionObserver. */
function useVisibleItems(list: RefObject<HTMLOListElement | null>, count: number): ReadonlySet<number> {
  const [visible, setVisible] = useState<ReadonlySet<number>>(() => new Set());
  useEffect(() => {
    const root = list.current;
    if (!root || typeof IntersectionObserver === 'undefined') return;
    const observer = new IntersectionObserver(
      (entries) =>
        setVisible((previous) => {
          const next = new Set(previous);
          for (const entry of entries) {
            const index = Number((entry.target as HTMLElement).dataset.index);
            if (entry.isIntersecting) next.add(index);
            else next.delete(index);
          }
          return next;
        }),
      // A screen of overscan: short scrolls find their thumbnails drawn.
      { root: root.parentElement, rootMargin: '100% 0px' },
    );
    for (const item of root.children) observer.observe(item);
    return () => observer.disconnect();
  }, [list, count]);
  return visible;
}
