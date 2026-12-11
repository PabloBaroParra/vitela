// What the last password removal did, and its dialog. It is opened from the
// workspace's Tools menu, next to Protect. Presentational: the state lives
// in `useUnprotect`, owned by the workspace.

import { useEffect, useRef, type RefObject } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { focusShown } from '../../ui/focusShown';
import { StatusLine } from '../../ui/StatusLine';
import { unprotectStatus } from './protectText';
import { UnprotectDialog } from './UnprotectDialog';
import { type UnprotectActivity, type UnprotectSession } from './useUnprotect';

interface UnprotectControlsProps {
  readonly session: UnprotectSession;
  readonly documentName: string;
  /** The Tools menu button that opened the dialog: it takes the focus back when the dialog closes. */
  readonly trigger: RefObject<HTMLElement | null>;
}

export function UnprotectControls({ session, documentName, trigger }: UnprotectControlsProps) {
  const { activity, cancel, unprotect } = session;

  // The dialog gives the focus back when it goes away, whatever the answer.
  const wasChoosing = useRef(false);
  useEffect(() => {
    const choosing = activity.kind === 'choosing';
    if (wasChoosing.current && !choosing) focusShown(trigger.current);
    wasChoosing.current = choosing;
  }, [activity.kind, trigger]);

  return (
    <>
      <UnprotectStatus activity={activity} documentName={documentName} />
      {activity.kind === 'choosing' && (
        <UnprotectDialog
          refusal={activity.refusal}
          needsPassword={activity.needsPassword}
          signaturesWillBreak={activity.signaturesWillBreak}
          error={activity.error}
          running={activity.running}
          onUnprotect={(permissionsPassword) => void unprotect(permissionsPassword)}
          onCancel={cancel}
        />
      )}
    </>
  );
}

function UnprotectStatus({ activity, documentName }: { readonly activity: UnprotectActivity; readonly documentName: string }) {
  const t = useT();
  switch (activity.kind) {
    case 'delivering':
      return <StatusLine>{t('protect.unprotecting')}</StatusLine>;
    case 'failed':
      return <StatusLine tone="error">{t('protect.unprotectFailed', { name: documentName, reason: activity.message })}</StatusLine>;
    case 'done':
      return <StatusLine>{unprotectStatus(t, activity.outcome)}</StatusLine>;
    default:
      return null;
  }
}
