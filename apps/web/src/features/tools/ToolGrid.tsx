// Container: the tool tiles with category filter chips. Owns which category
// is shown; the tiles themselves are presentational.

import { useState } from 'react';
import { useAppT } from '../../i18n/catalog';
import { useLocalHref } from '../locale/LocalePathContext';
import { ToolCard } from '../../ui/ToolCard';
import { CATEGORIES, TOOLS, type Tool, type ToolCategory, type ToolCategoryKey } from './tools';

type Filter = ToolCategory | 'all';

interface ToolGridProps {
  readonly tools?: readonly Tool[];
  /** A plain click on a tile: go to its route in this page. Default: the link's own navigation. */
  readonly onNavigate?: (path: string) => void;
}

export function ToolGrid({ tools = TOOLS, onNavigate }: ToolGridProps) {
  const t = useAppT();
  const href = useLocalHref();
  const [filter, setFilter] = useState<Filter>('all');
  // Only offer categories that have something in them.
  const chips: readonly { readonly id: Filter; readonly label: ToolCategoryKey }[] = [
    { id: 'all', label: 'tools.categoryAll' },
    ...CATEGORIES.filter((category) => tools.some((tool) => tool.category === category.id)),
  ];
  const shown = filter === 'all' ? tools : tools.filter((tool) => tool.category === filter);

  return (
    <div className="tool-browser">
      <div className="tool-filter" role="group" aria-label={t('tools.filterLabel')}>
        {chips.map((chip) => (
          <button
            key={chip.id}
            type="button"
            className="tool-filter__chip"
            aria-pressed={filter === chip.id}
            onClick={() => setFilter(chip.id)}
          >
            {t(chip.label)}
          </button>
        ))}
      </div>
      {/* Keyed by filter: a new list replays the tiles' entrance. */}
      <ul key={filter} className="tool-grid" aria-label={t('tools.gridLabel')}>
        {shown.map((tool, index) => (
          <ToolCard
            key={tool.id}
            href={href(tool.path)}
            name={t(tool.name)}
            description={t(tool.description)}
            icon={tool.icon}
            tone={tool.tone}
            available={tool.web}
            index={index}
            onNavigate={onNavigate}
          />
        ))}
      </ul>
    </div>
  );
}
