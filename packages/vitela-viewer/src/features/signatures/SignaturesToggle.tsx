// The button that shows and hides the signatures panel; it sits beside the
// Comments and Forms toggles. An icon (the shared sign shell icon) named by
// `aria-label` and explained by a tooltip, as Undo and Redo are: at 1280 px
// the Spanish annotations row has no width left for another word.
// Presentational.

import type { RefObject } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { focusing } from '../annotations/focusing';

interface SignaturesToggleProps {
  readonly toggle: RefObject<HTMLButtonElement | null>;
  readonly panelId: string;
  readonly shown: boolean;
  readonly onToggle: () => void;
}

export function SignaturesToggle({ toggle, panelId, shown, onToggle }: SignaturesToggleProps) {
  const t = useT();
  return (
    <button
      ref={toggle}
      type="button"
      className="signatures-toggle"
      aria-label={t('signatures.toggle')}
      title={t('signatures.toggle')}
      aria-expanded={shown}
      aria-controls={shown ? panelId : undefined}
      onClick={focusing(onToggle)}
    >
      <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" focusable="false">
        <path d={SIGN} fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
      </svg>
    </button>
  );
}

// assets/icons/sign.svg.
const SIGN = 'M3.5 20.5h17M3.5 16.3c3.6 0 3.3-12.8 6.8-12.8 3.5 0 1.4 10 4.8 10 2.4 0 2.2-3.7 5.4-3.7';
