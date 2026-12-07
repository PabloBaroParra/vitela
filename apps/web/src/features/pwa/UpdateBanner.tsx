// Presentational: a new version of the app is installed and waiting. The
// reload is the user's, and is held while there are unsaved changes, here or
// in another tab of the app.

import { useAppT, type AppT } from '../../i18n/catalog';

interface UpdateBannerProps {
  /** The open document has unsaved changes: a reload would lose them. */
  readonly held: boolean;
  /** The last reload was refused: another tab of the app has unsaved changes. */
  readonly blocked?: boolean;
  readonly onReload: () => void;
}

/** One whole sentence per case, so each reads naturally once translated. */
function message(t: AppT, held: boolean, blocked: boolean): string {
  if (held) return t('pwa.updateHeld');
  if (blocked) return t('pwa.updateBlocked');
  return t('pwa.updateReady');
}

export function UpdateBanner({ held, blocked = false, onReload }: UpdateBannerProps) {
  const t = useAppT();
  return (
    <div className="update-banner" role="status">
      <span>{message(t, held, blocked)}</span>
      <button type="button" className="button--primary update-banner__reload" onClick={onReload} disabled={held}>
        {t('pwa.reload')}
      </button>
    </div>
  );
}
