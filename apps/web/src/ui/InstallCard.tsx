// Home's "Get the app" card: how to install Vitela on Windows (Microsoft
// Store), Linux (the APT one-liner, or the .deb / .AppImage from the
// Releases) and Android (closed beta on Google Play, no public link yet).

import { useRef, useState } from 'react';
import { useAppT } from '../i18n/catalog';
import { SOURCE_URL } from './SiteFooter';

export const STORE_URL = 'https://apps.microsoft.com/detail/9n5cxsh1t5dm';
export const RELEASES_URL = `${SOURCE_URL}/releases/latest`;
export const LINUX_INSTALL = 'curl -fsSL https://pablobaroparra.github.io/vitela/install.sh | sh';

export function InstallCard() {
  const t = useAppT();
  const [copied, setCopied] = useState(false);
  const commandRef = useRef<HTMLElement>(null);

  // Where the clipboard is refused, select the command so Ctrl+C takes it.
  const selectCommand = () => {
    const node = commandRef.current;
    const selection = window.getSelection();
    if (!node || !selection) return;
    selection.selectAllChildren(node);
  };

  const copy = () => {
    if (!navigator.clipboard) {
      selectCommand();
      return;
    }
    void navigator.clipboard.writeText(LINUX_INSTALL).then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    }, selectCommand);
  };

  return (
    <section className="home__section install" aria-labelledby="install-title">
      <header className="install__header">
        <h2 id="install-title" className="section-title">
          {t('home.installTitle')}
        </h2>
        <p className="install__lead">{t('home.installLead')}</p>
      </header>
      <ul className="install__list">
        <li className="install__item install__item--windows">
          <h3 className="install__platform">Windows</h3>
          <p className="install__text">{t('home.installWindows')}</p>
          <a className="install__action" href={STORE_URL} target="_blank" rel="noreferrer">
            {t('home.installWindowsAction')}
          </a>
        </li>
        <li className="install__item install__item--linux">
          <h3 className="install__platform">Linux</h3>
          <p className="install__text">{t('home.installLinux')}</p>
          <div className="install__command">
            <code ref={commandRef}>{LINUX_INSTALL}</code>
            <button type="button" className="install__copy" onClick={copy}>
              {copied ? t('home.installCopied') : t('home.installCopy')}
            </button>
          </div>
          <a className="install__link" href={RELEASES_URL} target="_blank" rel="noreferrer">
            {t('home.installLinuxFiles')}
          </a>
        </li>
        <li className="install__item install__item--android">
          <h3 className="install__platform">Android</h3>
          <p className="install__text">{t('home.installAndroid')}</p>
          <span className="install__badge">{t('home.installAndroidBadge')}</span>
        </li>
      </ul>
    </section>
  );
}
