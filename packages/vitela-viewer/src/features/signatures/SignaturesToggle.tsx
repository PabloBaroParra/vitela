// The button that shows and hides the signatures panel; it sits beside the
// Comments and Forms toggles. Presentational.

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
      aria-expanded={shown}
      aria-controls={shown ? panelId : undefined}
      onClick={focusing(onToggle)}
    >
      {t('signatures.toggle')}
    </button>
  );
}
