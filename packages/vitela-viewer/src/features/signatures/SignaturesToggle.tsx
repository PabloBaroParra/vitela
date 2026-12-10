// The button that shows and hides the signatures panel; it sits beside the
// Comments and Forms toggles. An icon (the shared sign shell icon) named by
// `aria-label` and explained by a tooltip, as Undo and Redo are: at 1280 px
// the Spanish annotations row has no width left for another word.
// Presentational.

import type { RefObject } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { focusing } from '../annotations/focusing';
import { Icon } from '../../ui/Icon';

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
      <Icon name="sign" />
    </button>
  );
}
