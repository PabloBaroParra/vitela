// The Save button, what the last save did, and the questions a save can ask
// (a signature it would break, a file that changed on disk).
// Presentational: the state lives in `useSave`, owned by the workspace.

import { useEffect, useRef } from 'react';
import type { ViewerT } from '../../i18n/catalog';
import { useT } from '../../i18n/LocaleContext';
import { StatusLine } from '../../ui/StatusLine';
import { ChangedOnDiskDialog } from './ChangedOnDiskDialog';
import type { SaveOutcome } from './outcome';
import { SignatureDialog } from './SignatureDialog';
import type { SaveActivity, SaveSession } from './useSave';
import { Icon } from '../../ui/Icon';

interface SaveControlsProps {
  readonly session: SaveSession;
  readonly documentName: string;
}

export function SaveControls({ session, documentName }: SaveControlsProps) {
  const { activity, dirty, save, confirmSignatures, saveSignedCopy, cancelSignatures } = session;
  const { overwriteChanged, saveChangedCopy, cancelChanged } = session;
  const asking = activity.kind === 'confirmSignatures' || activity.kind === 'confirmChangedOnDisk';
  const busy = activity.kind === 'saving' || asking;
  const button = useRef<HTMLButtonElement>(null);
  const t = useT();

  // The question gives the focus back when it goes away, whatever the answer.
  const wasAsking = useRef(false);
  useEffect(() => {
    if (wasAsking.current && !asking) button.current?.focus();
    wasAsking.current = asking;
  }, [asking]);

  return (
    <>
      {/* Not `disabled`: a disabled button drops the keyboard focus to the page. */}
      <button ref={button} type="button" className="save-button" onClick={busy ? undefined : save} aria-disabled={busy}>
        <Icon name="save" />
        {t('save.button')}
      </button>
      <SaveStatus activity={activity} documentName={documentName} dirty={dirty} />
      {activity.kind === 'confirmSignatures' && (
        <SignatureDialog
          forCopy={activity.forCopy}
          onSaveAnyway={confirmSignatures}
          onSaveCopy={saveSignedCopy}
          onCancel={cancelSignatures}
        />
      )}
      {activity.kind === 'confirmChangedOnDisk' && (
        <ChangedOnDiskDialog onOverwrite={overwriteChanged} onSaveCopy={saveChangedCopy} onCancel={cancelChanged} />
      )}
    </>
  );
}

interface SaveStatusProps {
  readonly activity: SaveActivity;
  readonly documentName: string;
  readonly dirty: boolean;
}

function SaveStatus({ activity, documentName, dirty }: SaveStatusProps) {
  const t = useT();
  switch (activity.kind) {
    case 'saving':
      return <StatusLine>{t('save.saving')}</StatusLine>;
    case 'failed':
      return <StatusLine tone="error">{t('save.failed', { name: documentName, reason: activity.message })}</StatusLine>;
    case 'done':
      return <StatusLine>{outcomeText(t, activity.outcome, dirty)}</StatusLine>;
    default:
      return dirty ? <StatusLine>{t('save.unsaved')}</StatusLine> : null;
  }
}

/**
 * What the save did. `dirty` here means edits the written file does not have:
 * a download or copy never puts the edits in the opened file, and a write
 * can miss an edit made while it ran.
 */
function outcomeText(t: ViewerT, outcome: SaveOutcome, dirty: boolean): string {
  switch (outcome.how) {
    case 'wrote':
      return t(dirty ? 'save.wroteDirty' : 'save.wrote', { name: outcome.name });
    case 'delivered':
      return t(dirty ? 'save.deliveredDirty' : 'save.delivered', { name: outcome.name });
    case 'copied':
      return t(dirty ? 'save.copiedDirty' : 'save.copied', { name: outcome.name });
    case 'cancelled':
      return t('save.cancelled');
    case 'downloaded':
      switch (outcome.fellBack) {
        case 'permission':
          return t(dirty ? 'save.fellBackPermissionDirty' : 'save.fellBackPermission', { name: outcome.name });
        case 'write':
          return t(dirty ? 'save.fellBackWriteDirty' : 'save.fellBackWrite', { name: outcome.name });
        case 'unverified':
          return t(dirty ? 'save.fellBackUnverifiedDirty' : 'save.fellBackUnverified', { name: outcome.name });
        case null:
          return t(dirty ? 'save.downloadedDirty' : 'save.downloaded', { name: outcome.name });
      }
  }
}
