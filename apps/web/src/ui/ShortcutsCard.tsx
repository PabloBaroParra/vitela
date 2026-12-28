// Home's keyboard shortcuts card (the desktop Home's "Shortcuts"). The
// modifier reads ⌘ on Apple platforms, Ctrl elsewhere, as the keys do.

import { useAppT } from '../i18n/catalog';
import type { en as homeMessages } from '../i18n/messages/home';

type ShortcutKey = Extract<keyof typeof homeMessages, `home.shortcut${string}`>;

const isApple = () => typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);

export function ShortcutsCard() {
  const t = useAppT();
  const mod = isApple() ? '⌘' : 'Ctrl';
  const rows: readonly (readonly [readonly string[], ShortcutKey])[] = [
    [[mod, 'O'], 'home.shortcutOpen'],
    [[mod, 'S'], 'home.shortcutSave'],
    [[mod, 'Shift', 'S'], 'home.shortcutSaveAs'],
    [[mod, 'Z'], 'home.shortcutUndo'],
    [[mod, 'P'], 'home.shortcutPrint'],
    [['Alt', 'Shift', '1–6'], 'home.shortcutModes'],
    [['Ctrl', 'Tab'], 'home.shortcutTabs'],
  ];
  return (
    <section className="home__section shortcuts" aria-labelledby="shortcuts-title">
      <h2 id="shortcuts-title" className="section-title">
        {t('home.shortcutsTitle')}
      </h2>
      <dl className="shortcuts__list">
        {rows.map(([keys, label]) => (
          <div key={label} className="shortcuts__row">
            <dt>
              {keys.map((key, index) => (
                <span key={key}>
                  {index > 0 && '+'}
                  <kbd>{key}</kbd>
                </span>
              ))}
            </dt>
            <dd>{t(label)}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}
