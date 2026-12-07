// A tool this web build can do: its hero with the open action. Once a
// document is open the workspace replaces this with the viewer.

import type { ReactNode } from 'react';
import { useAppT } from '../../i18n/catalog';
import { Landing } from '../../ui/Landing';
import { PrivacyBand } from '../../ui/PrivacyBand';
import { ToolHero } from '../../ui/ToolHero';
import type { Tool } from './tools';
import { useReveal } from './useReveal';

interface ToolPageProps {
  readonly tool: Tool;
  readonly action: ReactNode;
}

export function ToolPage({ tool, action }: ToolPageProps) {
  const t = useAppT();
  const privacyReveal = useReveal<HTMLElement>();
  return (
    <Landing>
      <ToolHero name={t(tool.name)} description={t(tool.description)} icon={tool.icon} tone={tool.tone}>
        <div className="tool-hero__action">{action}</div>
        <p className="hero__drop">{t('tools.dropHint')}</p>
        <a className="text-link" href="/">
          {t('tools.seeAll')}
        </a>
      </ToolHero>
      <PrivacyBand revealRef={privacyReveal} />
    </Landing>
  );
}
