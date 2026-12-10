// Previous/Next annotation, where that is, and the comments panel's toggle
// (with any other side panel's toggle the viewer puts in, `children`).
// Presentational. `aria-disabled`, not `disabled`: see `HistoryControls`.

import { useId, type ReactNode, type RefObject } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { focusing } from '../annotations/focusing';
import { Icon } from '../../ui/Icon';
import { stopLabel, type Stop } from './stops';

interface NavigationToolbarProps {
  readonly stops: readonly Stop[];
  readonly current: Stop | null;
  readonly onStep: (forward: boolean) => void;
  readonly commentsToggle: RefObject<HTMLButtonElement | null>;
  readonly commentsId: string;
  readonly commentsShown: boolean;
  /** The comments could not be listed: the panel, when it is open, says why. */
  readonly commentsFailed: boolean;
  readonly onComments: () => void;
  /** More toggles after Comments: one row less on a narrow editor than a toolbar of their own. */
  readonly children?: ReactNode;
}

export function NavigationToolbar(props: NavigationToolbarProps) {
  const { stops, current, onStep, commentsToggle, commentsId, commentsShown, commentsFailed, onComments, children } = props;
  const t = useT();
  const failedId = useId();
  const commentsFailedText = t('comments.toggleFailed');
  const tellsFailure = commentsFailed && !commentsShown;
  const none = stops.length === 0;
  const place =
    current && t('comments.place', { label: stopLabel(current, t), index: stops.indexOf(current) + 1, total: stops.length });
  return (
    <div className="viewer-toolbar annotation-nav" role="toolbar" aria-label={t('comments.navigationToolbar')}>
      <button
        type="button"
        aria-disabled={none}
        aria-label={t('comments.previous')}
        title={t('comments.previous')}
        onClick={focusing(() => onStep(false))}
      >
        <Icon name="previous" />
      </button>
      <button
        type="button"
        aria-disabled={none}
        aria-label={t('comments.next')}
        title={t('comments.next')}
        onClick={focusing(() => onStep(true))}
      >
        <Icon name="next" />
      </button>
      <button
        ref={commentsToggle}
        type="button"
        className="annotation-nav__comments"
        aria-expanded={commentsShown}
        aria-controls={commentsShown ? commentsId : undefined}
        aria-describedby={tellsFailure ? failedId : undefined}
        data-failed={tellsFailure || undefined}
        title={tellsFailure ? commentsFailedText : undefined}
        onClick={focusing(onComments)}
      >
        <Icon name="comments" />
        {t('comments.toggle')}
      </button>
      {children}
      <span id={failedId} className="annotation-nav__failed" role="status">
        {tellsFailure && commentsFailedText}
      </span>
      <span className="annotation-nav__status" role="status" title={place ?? undefined}>
        {place}
      </span>
    </div>
  );
}
