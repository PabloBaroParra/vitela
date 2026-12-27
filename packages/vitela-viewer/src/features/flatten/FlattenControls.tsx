// What the last Flatten annotations did, and its dialog. It is opened from
// the Protect tools, after Compress. Presentational: the state lives in
// `useFlatten`, owned by the workspace.

import { useEffect, useRef, type RefObject } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { focusShown } from '../../ui/focusShown';
import { StatusLine } from '../../ui/StatusLine';
import { FlattenDialog } from './FlattenDialog';
import type { FlattenActivity, FlattenSession } from './useFlatten';

interface FlattenControlsProps {
  readonly session: FlattenSession;
  /** The button that opened the dialog: it takes the focus back when the dialog closes. */
  readonly trigger: RefObject<HTMLElement | null>;
}

export function FlattenControls({ session, trigger }: FlattenControlsProps) {
  const { activity, cancel, flatten } = session;

  // The dialog gives the focus back when it goes away, whatever the answer.
  const wasChoosing = useRef(false);
  useEffect(() => {
    const choosing = activity.kind === 'choosing';
    if (wasChoosing.current && !choosing) focusShown(trigger.current);
    wasChoosing.current = choosing;
  }, [activity.kind, trigger]);

  return (
    <>
      <FlattenStatus activity={activity} />
      {activity.kind === 'choosing' && (
        <FlattenDialog refusal={activity.refusal} signed={activity.signed} onFlatten={() => void flatten()} onCancel={cancel} />
      )}
    </>
  );
}

function FlattenStatus({ activity }: { readonly activity: FlattenActivity }) {
  const t = useT();
  switch (activity.kind) {
    case 'flattening':
      return <StatusLine>{t('flatten.flattening')}</StatusLine>;
    case 'failed':
      return <StatusLine tone="error">{t('flatten.failed', { reason: activity.message })}</StatusLine>;
    case 'done':
      return <StatusLine>{activity.message}</StatusLine>;
    default:
      return null;
  }
}
