// A tool's route before a document is open, as a desktop tool screen: the
// tool's tinted header, then the drop zone with the open action (or, for a
// tool that makes its document, `body`: Images to PDF), then how
// the tool works and its questions (toolContent.ts). Once a
// document is open the workspace replaces this with the editor, in the
// tool's mode.

import type { ReactNode } from 'react';
import { useAppT } from '../../i18n/catalog';
import { useLocalHref } from '../locale/LocalePathContext';
import { DropZone } from '../../ui/DropZone';
import { Landing } from '../../ui/Landing';
import { ToolAbout } from '../../ui/ToolAbout';
import { ToolHero } from '../../ui/ToolHero';
import { toolContentOf } from './toolContent';
import type { Tool } from './tools';

interface ToolPageProps {
  readonly tool: Tool;
  readonly action: ReactNode;
  /** Shown instead of the drop zone and its open action. */
  readonly body?: ReactNode;
  readonly dragging?: boolean;
  /** A plain click on "See all tools": go home in this page. */
  readonly onNavigate?: (path: string) => void;
}

export function ToolPage({ tool, action, body, dragging = false, onNavigate }: ToolPageProps) {
  const t = useAppT();
  const href = useLocalHref();
  const content = toolContentOf(tool);
  return (
    <Landing>
      <ToolHero name={t(tool.name)} description={t(tool.description)} icon={tool.icon} tone={tool.tone}>
        {body ?? <DropZone action={action} active={dragging} />}
        <a
          className="text-link"
          href={href('/')}
          onClick={(event) => {
            if (!onNavigate || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
            event.preventDefault();
            onNavigate('/');
          }}
        >
          {t('tools.seeAll')}
        </a>
      </ToolHero>
      <ToolAbout
        howTitle={t('toolContent.howTitle')}
        intro={t(content.intro)}
        faqTitle={t('toolContent.faqTitle')}
        faqs={content.faqs.map((faq) => ({ question: t(faq.question), answer: t(faq.answer) }))}
      />
    </Landing>
  );
}
