// The top bar: the Vitela mark and name (a link home), plus the source link.

import markLight from '../../../../assets/brand/vitela-app-mark.svg';
import markDark from '../../../../assets/brand/vitela-app-mark-dark.svg';
import { useAppT } from '../i18n/catalog';

export const SOURCE_URL = 'https://github.com/PabloBaroParra/vitela';

export function SiteHeader() {
  const t = useAppT();
  return (
    <header className="site-header">
      <h1 className="site-header__brand">
        <a href="/">
          <picture>
            <source srcSet={markDark} media="(prefers-color-scheme: dark)" />
            <img src={markLight} alt="" width={28} height={28} />
          </picture>
          Vitela
        </a>
      </h1>
      <nav className="site-header__nav" aria-label={t('shell.projectNav')}>
        <a href={SOURCE_URL} target="_blank" rel="noreferrer">
          {t('shell.sourceCode')}
        </a>
      </nav>
    </header>
  );
}
