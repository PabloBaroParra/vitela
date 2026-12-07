// What signing with a certificate is doing, its dialog, and the Cancel of
// the placement it arms. Opened from the workspace's Tools menu.
// Presentational: the state lives in `useCertificateSigning`, owned by the
// workspace.

import { useEffect, useRef, type RefObject } from 'react';
import { useT } from '../../i18n/LocaleContext';
import { focusShown } from '../../ui/focusShown';
import { StatusLine } from '../../ui/StatusLine';
import { CertificateDialog } from './CertificateDialog';
import { certificateStatus } from './certificateText';
import type { CertificateActivity, CertificateSession } from './useCertificateSigning';

interface CertificateControlsProps {
  readonly session: CertificateSession;
  readonly documentName: string;
  /** The document has unsaved edits: the dialog says they go into the signed file. */
  readonly pendingEdits: boolean;
  /** The Tools menu button that opened the dialog: it takes the focus back when the dialog closes without a placement. */
  readonly trigger: RefObject<HTMLElement | null>;
}

export function CertificateControls({ session, documentName, pendingEdits, trigger }: CertificateControlsProps) {
  const { activity, cancel, unlock, cancelPlacing } = session;
  const t = useT();

  // Cancelled (not unlocked): the focus goes back to Tools.
  const wasUnlocking = useRef(false);
  useEffect(() => {
    const unlocking = activity.kind === 'unlocking';
    if (wasUnlocking.current && activity.kind === 'idle') focusShown(trigger.current);
    wasUnlocking.current = unlocking;
  }, [activity.kind, trigger]);

  return (
    <>
      <CertificateStatus activity={activity} documentName={documentName} />
      {activity.kind === 'placing' && (
        <button type="button" className="certificate-cancel" onClick={cancelPlacing}>
          {t('common.cancel')}
        </button>
      )}
      {activity.kind === 'unlocking' && (
        <CertificateDialog
          refusal={activity.refusal}
          error={activity.error}
          running={activity.running}
          pendingEdits={pendingEdits}
          onUnlock={(request) => void unlock(request)}
          onCancel={cancel}
        />
      )}
    </>
  );
}

function CertificateStatus({ activity, documentName }: { readonly activity: CertificateActivity; readonly documentName: string }) {
  const t = useT();
  switch (activity.kind) {
    case 'placing':
      return <StatusLine>{t('certificate.placing', { name: activity.signerName })}</StatusLine>;
    case 'signing':
      return <StatusLine>{t('certificate.signing')}</StatusLine>;
    case 'failed':
      return <StatusLine tone="error">{t('certificate.failed', { name: documentName, reason: activity.message })}</StatusLine>;
    case 'done':
      return <StatusLine>{certificateStatus(t, activity.outcome)}</StatusLine>;
    default:
      return null;
  }
}
