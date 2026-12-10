// One tool tile on Home, tinted as on desktop. The whole tile is a link to
// the tool's route: a plain click goes there in this page (`onNavigate`),
// a middle or modified click opens it in a new tab, as any link.

import type { CSSProperties, MouseEvent } from 'react';
import { useAppT } from '../i18n/catalog';
import type { IconName } from '@vitela/viewer';
import { ToolIcon } from './ToolIcon';

interface ToolCardProps {
  readonly href: string;
  readonly name: string;
  readonly description: string;
  readonly icon: IconName;
  readonly tone: string;
  /** False while the tool is only in the apps. */
  readonly available: boolean;
  /** Position in the grid, for the staggered entrance. */
  readonly index: number;
  readonly onNavigate?: (path: string) => void;
}

export function ToolCard({ href, name, description, icon, tone, available, index, onNavigate }: ToolCardProps) {
  const t = useAppT();
  const onClick = (event: MouseEvent<HTMLAnchorElement>) => {
    if (!onNavigate || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    onNavigate(href);
  };
  return (
    <li className={`tool-card tone-${tone}`} style={{ '--i': index } as CSSProperties}>
      <a className="tool-card__link" href={href} onClick={onClick}>
        <ToolIcon icon={icon} tone={tone} />
        <span className="tool-card__text">
          <span className="tool-card__name">{name}</span>
          <span className="tool-card__description">{description}</span>
        </span>
        {!available && <span className="tool-card__badge">{t('tools.comingSoon')}</span>}
      </a>
    </li>
  );
}
