// The Save button, what the last save did, and the questions a save can ask
// (a signature it would break, a file that changed on disk, and Save as's own),
// with Save as in a small menu joined to the button.
// Presentational: the state lives in `useSave`, owned by the workspace.

import { useContext, useEffect, useRef } from 'react';
import type { ViewerT } from '../../i18n/catalog';
import { useT } from '../../i18n/LocaleContext';
import { MenuButton } from '../../ui/MenuButton';
import { StatusLine } from '../../ui/StatusLine';
import { WorkspaceActiveContext } from '../document/workspaceActive';
import { ChangedOnDiskDialog } from './ChangedOnDiskDialog';
import type { SaveOutcome } from './outcome';
import { SaveAsDialog } from './SaveAsDialog';
import { NotWrittenDialog, ReadyDialog } from './SaveAsQuestions';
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
  const { saveAs, saveSignedAs, chooseAgain, writeAgain, saveNamedCopy, rescueCopy, dismissSaveAs } = session;
  // A write can fail after the user went to another tab: its question waits for this one.
  const onScreen = useContext(WorkspaceActiveContext);
  const askingAs =
    ['ready', 'naming', 'notWritten'].includes(activity.kind) || (activity.kind === 'confirmSignatures' && activity.saveAs === true);
  const asking = askingAs || activity.kind === 'confirmSignatures' || activity.kind === 'confirmChangedOnDisk';
  const busy = activity.kind === 'saving' || asking;
  const button = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLButtonElement>(null);
  const t = useT();

  // The question gives the focus back when it goes away, whatever the answer.
  const wasAsking = useRef<HTMLButtonElement | null>(null);
  useEffect(() => {
    if (!asking) wasAsking.current?.focus();
    wasAsking.current = asking ? (askingAs ? menu : button).current : null;
  }, [asking, askingAs]);

  return (
    <>
      {/* Not `disabled`: a disabled button drops the keyboard focus to the page. */}
      <button ref={button} type="button" className="save-button" onClick={busy ? undefined : save} aria-disabled={busy}>
        <Icon name="save" />
        <span className="save-button__label">{t('save.button')}</span>
      </button>
      {saveAs && (
        <MenuButton
          className="save-more"
          label={t('save.more')}
          icon={<MoreIcon />}
          buttonRef={menu}
          disabled={busy}
          tools={[{ label: t('save.as'), onSelect: saveAs }]}
        />
      )}
      <SaveStatus activity={activity} documentName={documentName} dirty={dirty} />
      {activity.kind === 'confirmSignatures' && (
        <SignatureDialog
          forCopy={activity.forCopy}
          onSaveAnyway={confirmSignatures}
          onSaveAs={activity.saveAs ? saveSignedAs : undefined}
          onSaveCopy={saveSignedCopy}
          onCancel={cancelSignatures}
        />
      )}
      {activity.kind === 'naming' && (
        <SaveAsDialog documentName={documentName} onSave={saveNamedCopy} onCancel={dismissSaveAs} />
      )}
      {activity.kind === 'ready' && <ReadyDialog onChoose={chooseAgain} onCancel={dismissSaveAs} />}
      {activity.kind === 'notWritten' && onScreen && (
        <NotWrittenDialog name={activity.name} onRetry={writeAgain} onSaveCopy={rescueCopy} onClose={dismissSaveAs} />
      )}
      {activity.kind === 'confirmChangedOnDisk' && (
        <ChangedOnDiskDialog onOverwrite={overwriteChanged} onSaveCopy={saveChangedCopy} onCancel={cancelChanged} />
      )}
    </>
  );
}

function MoreIcon() {
  return (
    <svg className="icon" viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" strokeWidth="3" aria-hidden="true">
      <path d="m5 9 7 7 7-7" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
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
    case 'savedAs':
      return t(dirty ? 'save.savedAsDirty' : 'save.savedAs', { name: outcome.name });
    case 'rescued':
      return t('save.asRescued', { name: outcome.name });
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
