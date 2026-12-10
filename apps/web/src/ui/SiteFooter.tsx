// The bottom line of every intro page, as on desktop Home: the one-line
// privacy note, the build's version, and the source link.

import { useAppT } from '../i18n/catalog';
import { BUILD_VERSION } from '../features/version/version';

export const SOURCE_URL = 'https://github.com/PabloBaroParra/vitela';

interface SiteFooterProps {
  /** The build's version; default: this bundle's. */
  readonly version?: string | null;
}

export function SiteFooter({ version = BUILD_VERSION }: SiteFooterProps) {
  const t = useAppT();
  return (
    <footer className="site-footer">
      <p className="site-footer__privacy">{t('home.privacy')}</p>
      <p className="site-footer__meta">
        <a href={SOURCE_URL} target="_blank" rel="noreferrer">
          {t('home.sourceCode')}
        </a>
        <span className="site-footer__version">{t('home.version', { version: version ?? t('home.versionDev') })}</span>
      </p>
    </footer>
  );
}
