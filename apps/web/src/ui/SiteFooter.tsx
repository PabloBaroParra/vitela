// The bottom line of every intro page: licence and source link.

import { useAppT } from '../i18n/catalog';
import { SOURCE_URL } from './SiteHeader';

export function SiteFooter() {
  const t = useAppT();
  return (
    <footer className="site-footer">
      <span>{t('shell.footerLicence')}</span>
      <a href={SOURCE_URL} target="_blank" rel="noreferrer">
        {t('shell.viewOnGitHub')}
      </a>
    </footer>
  );
}
