// The dashed "drop a PDF here" box of the desktop Home and tool screens,
// holding the open action. Presentational: the whole window takes the drop
// (the workspace's, or the app's while Home is over open documents), so this
// only says where, and shows `active` while a file is dragged over the page.

import { Icon } from '@vitela/viewer';
import type { ReactNode } from 'react';
import { useAppT } from '../i18n/catalog';

interface DropZoneProps {
  /** The open control, or what stands in for it while the engine loads. */
  readonly action: ReactNode;
  readonly active?: boolean;
}

export function DropZone({ action, active = false }: DropZoneProps) {
  const t = useAppT();
  return (
    <div className={active ? 'drop-zone drop-zone--active' : 'drop-zone'}>
      <span className="drop-zone__icon" aria-hidden="true">
        <Icon name="new-file" size={28} />
      </span>
      <p className="drop-zone__title">{t(active ? 'home.dropActive' : 'home.dropTitle')}</p>
      <p className="drop-zone__hint">{t('home.dropHint')}</p>
      <div className="drop-zone__action">{action}</div>
    </div>
  );
}
