// The home page, as the desktop shells' Home: a header, the drop zone with
// the open action, the work a closed window left unsaved (crash recovery),
// the Recent list (where the browser keeps one), the tools as tinted tiles,
// how to install the app (Windows, Linux, Android), the keyboard shortcuts,
// and the footer (privacy, version). The caller
// supplies the action (picker or engine status) and the lists.

import type { ReactNode } from 'react';
import { useAppT } from '../../i18n/catalog';
import { DropZone } from '../../ui/DropZone';
import { InstallCard } from '../../ui/InstallCard';
import { Landing } from '../../ui/Landing';
import { ShortcutsCard } from '../../ui/ShortcutsCard';
import { ToolGrid } from './ToolGrid';

interface HomePageProps {
  readonly action: ReactNode;
  /** The "Recover unsaved work" section, if any; it renders nothing while empty. */
  readonly recovery?: ReactNode;
  /** The Recent list, if any; it renders nothing while empty. */
  readonly recent?: ReactNode;
  /** A plain click on a tool: go to its route in this page. Default: the link's own navigation. */
  readonly onNavigate?: (path: string) => void;
  /** Whether a file is dragged over the page (the drop zone says it takes it). */
  readonly dragging?: boolean;
  /** Documents stay open behind Home: says so. */
  readonly documentsOpen?: boolean;
}

export function HomePage({ action, recovery, recent, onNavigate, dragging = false, documentsOpen = false }: HomePageProps) {
  const t = useAppT();
  return (
    <Landing>
      <div className="home">
        <header className="home__header">
          <h1 className="home__title">{t('home.title')}</h1>
          <p className="home__lead">{t('home.lead')}</p>
          {documentsOpen && <p className="home__note">{t('home.openDocuments')}</p>}
        </header>
        <DropZone action={action} active={dragging} />
        {recovery}
        {recent}
        <section className="home__section" aria-labelledby="tools-title">
          <h2 id="tools-title" className="section-title">
            {t('home.toolsTitle')}
          </h2>
          <ToolGrid onNavigate={onNavigate} />
        </section>
        <InstallCard />
        <ShortcutsCard />
      </div>
    </Landing>
  );
}
