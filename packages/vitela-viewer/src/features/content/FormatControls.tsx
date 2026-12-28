// Copy format, in the "Edit content" mode's block of the tools panel: pressed
// while the next text pressed on the pages is given the format of the
// selected one. Presentational.

import type { MouseEvent } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { isApplePlatform } from '../document/historyKeys';
import { formatKeyLabel } from './formatKeys';
import type { FormatPainter } from './useFormatPainter';

export function FormatControls({ painter }: { readonly painter: FormatPainter }) {
  const t = useT();
  const { shown, armed, toggle } = painter;
  if (!shown) return null;
  return (
    <button
      type="button"
      className="content-status__format"
      aria-pressed={armed}
      // Its keys do not do what it does (they wait for no press): they are told, not announced as its own.
      title={t('content.copyFormatTip', { copy: formatKeyLabel('copy', isApplePlatform()), give: formatKeyLabel('give', isApplePlatform()) })}
      // An editor open on the page stays open until it is known what to do with it.
      onMouseDown={(event: MouseEvent) => event.preventDefault()}
      onClick={toggle}
      onKeyDown={(event) => {
        if (!armed || event.key !== 'Escape') return;
        // Taken here, before the drawer the panel may be in closes with it.
        event.preventDefault();
        toggle();
      }}
    >
      {t('content.copyFormat')}
    </button>
  );
}
