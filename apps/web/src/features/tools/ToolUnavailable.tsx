// A tool that is only in the apps for now. It says so plainly and points to
// what the web can do; there is no picker here, since nothing could be done
// with the file.

import { useAppT } from '../../i18n/catalog';
import { useLocalHref } from '../locale/LocalePathContext';
import { Landing } from '../../ui/Landing';
import { ToolHero } from '../../ui/ToolHero';
import { VIEWER_PATH, type Tool } from './tools';

interface ToolUnavailableProps {
  readonly tool: Tool;
}

export function ToolUnavailable({ tool }: ToolUnavailableProps) {
  const t = useAppT();
  const href = useLocalHref();
  const name = t(tool.name);
  return (
    <Landing>
      <ToolHero
        name={name}
        description={t(tool.description)}
        icon={tool.icon}
        tone={tool.tone}
        badge={<span className="pill">{t('tools.comingToWeb')}</span>}
      >
        <p className="tool-hero__note">{t('tools.unavailableNote', { name })}</p>
        <div className="tool-hero__links">
          <a className="button-link button-link--primary" href={href(VIEWER_PATH)}>
            {t('tools.openViewer')}
          </a>
          <a className="button-link" href={href('/')}>
            {t('tools.seeAll')}
          </a>
        </div>
      </ToolHero>
    </Landing>
  );
}
