// The controls of "Show annotations" (`visibilityStore`): the toggle among
// the Annotate tools, and the status bar's notice while they are hidden,
// which every mode shows and which brings them back. Presentational.

import { useRef } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { Icon } from '../../ui/Icon';
import { focusing } from './focusing';
import { useKeepFocus } from './useKeepFocus';

interface AnnotationsToggleProps {
  readonly shown: boolean;
  readonly onShown: (shown: boolean) => void;
}

export function AnnotationsToggle({ shown, onShown }: AnnotationsToggleProps) {
  const t = useT();
  return (
    <button
      type="button"
      className="viewer-toolbar__toggle"
      aria-label={t('viewer.showAnnotations')}
      title={t('viewer.showAnnotations')}
      aria-pressed={shown}
      onClick={focusing(() => onShown(!shown))}
    >
      <Icon name="annotate" />
    </button>
  );
}

interface AnnotationsHiddenNoticeProps {
  readonly onShow: () => void;
  /** The notice went away with the focus on its button. */
  readonly onFocusLost: () => void;
}

/** Said for as long as annotations are hidden, so nobody takes the markup for lost. */
export function AnnotationsHiddenNotice({ onShow, onFocusLost }: AnnotationsHiddenNoticeProps) {
  const t = useT();
  const button = useRef<HTMLButtonElement>(null);
  useKeepFocus(button, onFocusLost);
  return (
    <>
      <strong className="status-bar__notice">{t('viewer.annotationsHidden')}</strong>
      <button
        ref={button}
        type="button"
        className="status-bar__show"
        aria-label={t('viewer.showHiddenAnnotations')}
        title={t('viewer.showAnnotations')}
        onClick={focusing(onShow)}
      >
        {t('viewer.show')}
      </button>
    </>
  );
}
